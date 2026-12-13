//! End-of-run context, adapted from nogueiraaaabb/aura e0a28e2's
//! header.rs and runinfo.rs. Capture only facts known before execution;
//! the crash path must not query the driver, allocate a new summary or
//! wait on a lock held by a faulting thread.

use std::io::{self, Write};
use std::sync::OnceLock;

static RUN: OnceLock<String> = OnceLock::new();

/// Remember the first run's build and console for exit and crash reports.
pub fn record_run(build: &str, series_s: bool) {
    RUN.get_or_init(|| summary(build, series_s, cfg!(feature = "diagnostics")));
}

pub(crate) fn context() -> &'static str {
    RUN.get().map_or("unknown", String::as_str)
}

fn summary(build: &str, series_s: bool, diagnostics: bool) -> String {
    // Match the packager's commit12-UTC marker. Don't copy arbitrary build
    // environment text (paths, account names, line breaks) into the crash log.
    let release = build.split_once('-').is_some_and(|(commit, stamp)| {
        commit.len() == 12
            && commit.bytes().all(|b| b.is_ascii_hexdigit())
            && stamp.len() == 14 && stamp.bytes().all(|b| b.is_ascii_digit())
    });
    let build = if release || build == "dev" { build } else { "unknown" };
    let console = if series_s { "series-s" } else { "series-x" };
    format!("build={build} console={console} diagnostics={diagnostics}")
}

/// Keep the historical PID header and blank record terminator. The launcher
/// accepts older records without the indented context line as well.
pub(crate) fn write_report(
    out: &mut impl Write,
    now: u64,
    pid: u32,
    context: &str,
    text: &str,
) -> io::Result<()> {
    // A panic may have no trailing title lines, including when their lock
    // is busy. Make the record boundary explicit in every case.
    let text = text.trim_end_matches(['\r', '\n']);
    write!(out, "unix time {now}, process {pid}\n  run: {context}\n{text}\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_preserves_header_reason_and_boundary() {
        let run = summary("71ceec3839fc-20261214010502", true, false);
        let mut bytes = Vec::new();
        write_report(&mut bytes, 123, 42, &run, "larp: fault\n  title said: reason\n").unwrap();
        assert_eq!(
            bytes,
            b"unix time 123, process 42\n  run: build=71ceec3839fc-20261214010502 console=series-s diagnostics=false\nlarp: fault\n  title said: reason\n\n"
        );
    }

    #[test]
    fn report_finishes_even_when_its_payload_has_no_newline() {
        let mut bytes = Vec::new();
        write_report(&mut bytes, 123, 42, "unknown", "failure").unwrap();
        assert!(bytes.ends_with(b"\nfailure\n\n"));
    }

    #[test]
    fn only_a_packaged_id_or_dev_is_repeated() {
        assert_eq!(summary("dev", false, true), "build=dev console=series-x diagnostics=true");
        for bad in ["", "C:\\private", "dev\nunix time 1, process 42", "71ceec3839fc-2026121401050x"] {
            assert_eq!(summary(bad, false, false), "build=unknown console=series-x diagnostics=false");
        }
    }
}
