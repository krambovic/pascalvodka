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
    for source in built {
        let name = source.file_name().unwrap();
        let dest = dir.join(name);
        let bytes = fs::read(source)?;
        if let Some(name) = name.to_str().filter(|n| n.ends_with(".miss.dxil")) {
            let saved = marker.join(format!("{name}.saved"));
            if !ours_or_absent(&dest, &saved)? {
                println!("cargo:warning=Leaving custom miss shader intact: {}", dest.display());
                continue;
            }
            if fs::read(&dest).is_ok_and(|current| current == bytes) {
                continue;
            }
            // Keep the last published bytes outside the loader's file scan.
            // Never infer ownership from a name, timestamp or size alone.
            publish(&marker, &dest, &bytes)?;
            publish(&marker, &saved, &bytes)?;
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
        if !name.ends_with(".miss.dxil") || !entry.file_type()?.is_file()
            || built.iter().any(|path| path.file_name().is_some_and(|n| n == name))
        {
            continue;
        }
        let dest = dir.join(name);
        if ours_or_absent(&dest, &entry.path())? {
            match fs::remove_file(dest) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
                _ => {}
            }
            fs::remove_file(entry.path())?;
        }
    }
    Ok(true)
}

fn ours_or_absent(dest: &Path, saved: &Path) -> io::Result<bool> {
    match dest.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e),
        Ok(m) if m.is_file() && saved.symlink_metadata().is_ok_and(|m| m.is_file()) => {
            Ok(fs::read(dest)? == fs::read(saved)?)
        }
        Ok(_) => Ok(false),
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
