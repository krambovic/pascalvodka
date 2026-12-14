use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// Only update a folder created by this build. The loader scans regular
/// files, so keep temporary files inside the marker directory.
pub fn stage(dir: &Path, built: &[PathBuf]) -> io::Result<bool> {
    let marker = dir.join(".vodka-build");
    match fs::create_dir(dir) {
        Ok(()) => fs::create_dir(&marker)?,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            if !marker.is_dir() || dir.is_symlink() || marker.is_symlink() {
                return Ok(false);
            }
        }
        Err(e) => return Err(e),
    }
    // If the previous build stopped between publishing a miss and its
    // ownership record, finish it only when the exact new bytes are present.
    // Unknown files are not ours even if they equal today's canonical output.
    for entry in fs::read_dir(&marker)? {
        let entry = entry?;
        let file = entry.file_name();
        let Some(name) = file.to_str().and_then(|n| n.strip_suffix(".pending")) else {
            continue;
        };
        if !miss_name(name) || !entry.file_type()?.is_file() {
            continue;
        }
        let dest = dir.join(name);
        let saved = marker.join(format!("{name}.saved"));
        if matches!(snapshot(&dest, &entry.path())?, Snapshot::Matches) {
            fs::rename(entry.path(), saved)?;
        } else if !matches!(snapshot(&dest, &saved)?, Snapshot::Unknown) {
            // Stopped before publication. Keep the prior saved copy.
            fs::remove_file(entry.path())?;
        }
    }
    for source in built {
        let name = source.file_name().unwrap();
        let dest = dir.join(name);
        let bytes = fs::read(source)?;
        if let Some(name) = name.to_str().filter(|n| n.ends_with(".miss.dxil")) {
            let saved = marker.join(format!("{name}.saved"));
            if matches!(snapshot(&dest, &saved)?, Snapshot::Unknown) {
                println!("cargo:warning=Leaving custom miss shader intact: {}", dest.display());
                continue;
            }
            if fs::read(&dest).is_ok_and(|current| current == bytes) {
                continue;
            }
            // Keep the last published bytes outside the loader's file scan.
            // Never infer ownership from a name, timestamp or size alone.
            let pending = marker.join(format!("{name}.pending"));
            publish(&marker, &pending, &bytes)?;
            publish(&marker, &dest, &bytes)?;
            fs::rename(pending, saved)?;
        } else if !fs::read(&dest).is_ok_and(|current| current == bytes) {
            let part = marker.join(name);
            fs::write(&part, bytes)?;
            fs::rename(part, dest)?;
        }
    }

    // A source or its include can stop requesting a miss form. Never copy
    // stale files from the canonical folder or remove user-edited copies.
    for entry in fs::read_dir(&marker)? {
        let entry = entry?;
        let file = entry.file_name();
        let Some(name) = file.to_str().and_then(|n| n.strip_suffix(".saved")) else {
            continue;
        };
        if !miss_name(name) || !entry.file_type()?.is_file()
            || built.iter().any(|path| path.file_name().is_some_and(|n| n == name))
        {
            continue;
        }
        let dest = dir.join(name);
        match snapshot(&dest, &entry.path())? {
            Snapshot::Unknown => continue,
            Snapshot::Matches => fs::remove_file(dest)?,
            Snapshot::Absent => {} // Do not unlink a file we didn't observe.
        }
        fs::remove_file(entry.path())?;
    }
    Ok(true)
}

fn miss_name(name: &str) -> bool {
    let Some((hash, stage)) = name.strip_suffix(".miss.dxil").and_then(|n| n.split_once('.')) else {
        return false;
    };
    hash.len() == 16 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        && matches!(stage, "compute" | "mesh" | "vertex" | "pixel")
}

enum Snapshot {
    Absent,
    Matches,
    Unknown,
}

fn snapshot(dest: &Path, saved: &Path) -> io::Result<Snapshot> {
    match dest.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Snapshot::Absent),
        Err(e) => Err(e),
        Ok(m) if m.is_file() && saved.symlink_metadata().is_ok_and(|m| m.is_file())
            && fs::read(dest)? == fs::read(saved)? => Ok(Snapshot::Matches),
        Ok(_) => Ok(Snapshot::Unknown),
    }
}

fn publish(marker: &Path, dest: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let part = marker.join(format!("miss-{}.part", std::process::id()));
    let mut file = fs::File::create_new(&part)?;
    file.write_all(bytes)?;
    drop(file);
    fs::rename(part, dest)
}
