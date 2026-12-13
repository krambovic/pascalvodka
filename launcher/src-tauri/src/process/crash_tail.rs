//! Only the final complete crash report appended by this Play child.
//! No fallback to a different installation, earlier PID, or stale run.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::process::Command;

const LIMIT: u64 = 256 * 1024;

pub(crate) struct PlayLog {
    path: PathBuf,
    offset: u64,
}

impl PlayLog {
    /// Remember the append position before spawn, including when a previous
    /// run had the same PID. Do not read the file or create any directory.
    pub(crate) fn before_spawn(command: &Command) -> Option<Self> {
        let dir = command.get_envs().find_map(|(key, value)| {
            if key == "LARP_DATA_DIR" { value } else { None }
        })?;
        let path = PathBuf::from(dir).join("7952987A").join("crashes.log");
        if !path.is_absolute() {
            return None;
        }
        let offset = match path.metadata() {
            Ok(meta) if meta.is_file() => meta.len(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => 0,
            _ => return None,
        };
        Some(Self { path, offset })
    }

    pub(crate) fn read(&self, pid: u32) -> Option<String> {
        let file = File::open(&self.path).ok()?;
        appended(file, self.offset, pid)
    }
}

fn appended(mut file: impl Read + Seek, offset: u64, pid: u32) -> Option<String> {
    let end = file.seek(SeekFrom::End(0)).ok()?;
    let size = end.checked_sub(offset)?;
    if size == 0 || size > LIMIT {
        return None;
    }
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut bytes = vec![0; size as usize];
    file.read_exact(&mut bytes).ok()?;
    if file.seek(SeekFrom::End(0)).ok()? != end {
        return None; // still being appended
    }
    let text = std::str::from_utf8(&bytes).ok()?;
    if !text.ends_with("\n\n") && !text.ends_with("\r\n\r\n") {
        return None;
    }
    let mut tail = Vec::new();
    let mut reason = None;
    for line in text.lines().rev() {
        if let Some(header) = line.strip_prefix("unix time ") {
            let (time, process) = header.split_once(", process ")?;
            if !time.bytes().all(|b| b.is_ascii_digit())
                || time.parse::<u64>().is_err()
                || process != pid.to_string()
            {
                return None;
            }
            // Keep the exception itself even when a long stack separates
            // it from the final title messages. Never include the run ID.
            if let Some(first) = reason.filter(|_| tail.len() == 24) {
                tail[23] = first;
            }
            tail.reverse();
            return (!tail.is_empty()).then(|| tail.join("\n"));
        }
        if !line.is_empty() && !line.starts_with("  run: ") {
            reason = Some(line);
            if tail.len() < 24 {
                tail.push(line);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn read(text: &str, start: usize) -> Option<String> {
        appended(Cursor::new(text.as_bytes()), start as u64, 42)
    }

    #[test]
    fn only_this_launch_and_the_latest_report_count() {
        let old = "unix time 1, process 42\nos error 1455\n\n";
        let new = "unix time 2, process 42\n  run: build=dev console=series-x diagnostics=true\nlarp: fault\n\n";
        assert_eq!(read(old, old.len()), None);
        let both = format!("{old}{new}");
        assert_eq!(read(&both, old.len()).as_deref(), Some("larp: fault"));
        assert_eq!(read(&both, 0).as_deref(), Some("larp: fault"));
        assert_eq!(read(&old.replace('\n', "\r\n"), 0).as_deref(), Some("os error 1455"));
    }

    #[test]
    fn reject_other_processes_malformed_headers_and_incomplete_writes() {
        for bad in [
            "unix time 1, process 420\nos error 1455\n\n",
            "unix time 1, process 42 \nos error 1455\n\n",
            "unix time ?, process 42\nos error 1455\n\n",
            "unix time 1, process 42\nos error 1455\n",
            "os error 1455\n\n",
            "unix time 1, process 42\nold\n\nunix time 2, process 99\nother\n\n",
        ] {
            assert_eq!(read(bad, 0), None, "{bad}");
        }
        assert_eq!(read("shorter", 80), None);
        assert_eq!(read(&"X".repeat(LIMIT as usize + 1), 0), None);
    }

    #[test]
    fn missing_or_relative_data_dir_never_falls_back_to_the_current_directory() {
        let mut command = Command::new("not-started.exe");
        assert!(PlayLog::before_spawn(&command).is_none());
        command.env("LARP_DATA_DIR", "relative");
        assert!(PlayLog::before_spawn(&command).is_none());
    }

    #[test]
    fn long_stacks_preserve_the_exception_and_final_reason() {
        let input = format!("unix time 1, process 42\nexception\n{}  title said: stop\n\n", "frame\n".repeat(40));
        let tail = read(&input, 0).unwrap();
        assert_eq!(tail.lines().count(), 24);
        assert_eq!(tail.lines().next(), Some("exception"));
        assert_eq!(tail.lines().last(), Some("  title said: stop"));
    }
}
