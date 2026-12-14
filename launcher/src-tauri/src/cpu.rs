//! Check the runtime's CPU baseline before executing it, including PC Setup's
//! automatic profile query. Custom builds may target a different baseline.
use std::io::{self, Read};
use std::path::Path;

const V3_MARKER: &[u8] = b"VODKA-CPU:x86-64-v3;";

#[cfg(target_arch = "x86_64")]
fn unavailable() -> Vec<&'static str> {
    // Matches rustc --print cfg -C target-cpu=x86-64-v3 over the x64 baseline.
    // Rust checks usable AVX state, including operating system support.
    macro_rules! detect {
        ($($feature:tt),+) => {
            [$(($feature, std::is_x86_feature_detected!($feature))),+]
        };
    }
    detect!(
        "avx2",
        "avx",
        "bmi1",
        "bmi2",
        "f16c",
        "fma",
        "lzcnt",
        "movbe",
        "xsave",
        "sse3",
        "ssse3",
        "sse4.1",
        "sse4.2",
        "popcnt",
        "cmpxchg16b"
    )
    .into_iter()
    .filter_map(|(name, present)| (!present).then_some(name))
    .collect()
}

#[cfg(not(target_arch = "x86_64"))]
fn unavailable() -> Vec<&'static str> {
    // A translated Windows x64 process may expose different capabilities.
    Vec::new()
}

fn marked_v3(mut reader: impl Read) -> io::Result<bool> {
    // Keep the tail of every read so even a split marker can be recognized.
    let mut buf = vec![0; 64 * 1024];
    let mut carry = 0;
    loop {
        let n = reader.read(&mut buf[carry..])?;
        if n == 0 {
            return Ok(false);
        }
        let end = carry + n;
        if buf[..end]
            .windows(V3_MARKER.len())
            .any(|bytes| bytes == V3_MARKER)
        {
            return Ok(true);
        }
        carry = end.min(V3_MARKER.len() - 1);
        buf.copy_within(end - carry..end, 0);
    }
}

fn check(missing: &[&str], inspect: impl FnOnce() -> io::Result<bool>) -> Option<String> {
    // Skip disk access on supported CPUs. A missing or unreadable executable
    // should surface the existing path error, never a speculated CPU failure.
    if missing.is_empty() || !inspect().unwrap_or(false) {
        return None;
    }
    Some(format!(
        "This build needs an x86-64-v3 CPU. Unavailable features: {}.",
        missing.join(", ").to_ascii_uppercase()
    ))
}

pub fn incompatibility(exe: &Path) -> Option<String> {
    check(&unavailable(), || marked_v3(std::fs::File::open(exe)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_cpu_only_blocks_identified_v3_runners() {
        assert_eq!(
            check(&["avx2", "bmi1"], || marked_v3(V3_MARKER)).as_deref(),
            Some("This build needs an x86-64-v3 CPU. Unavailable features: AVX2, BMI1.")
        );
        assert!(check(&["bmi2"], || marked_v3(&b"VODKA-CPU:x86-64-v2;"[..])).is_none());
        assert!(check(&["avx2"], || Err(io::ErrorKind::PermissionDenied.into())).is_none());
        assert!(check(&[], || panic!("checked a supported CPU")).is_none());
    }

    #[test]
    fn recognizes_markers_crossing_a_read_boundary() {
        let mut bytes = vec![0; 64 * 1024 - 4];
        bytes.extend_from_slice(V3_MARKER);
        assert!(marked_v3(bytes.as_slice()).unwrap());
        bytes.pop();
        assert!(!marked_v3(bytes.as_slice()).unwrap());
    }

    #[test]
    fn short_reads_only_admit_the_exact_marker_as_evidence() {
        // An older CPU is not a reason to block a custom runtime. Exercise
        // every split at a read boundary, including the final semicolon.
        let tag = b"VODKA-CPU:x86-64-v3;";
        for split in 1..tag.len() {
            let (left, right) = tag.split_at(split);
            assert!(check(&["avx2"], || marked_v3(left.chain(right))).is_some());
            assert!(check(&["avx2"], || marked_v3(left)).is_none());
        }
        for i in 0..tag.len() {
            let mut other = *tag;
            other[i] ^= 1;
            assert!(check(&["avx2"], || marked_v3(other.as_slice())).is_none());
        }
        let unmarked = &b"VODKA-BUILD-ID:0123456789ab-20261214010000;"[..];
        assert!(check(&["avx2"], || marked_v3(unmarked)).is_none());
        assert!(check(&["avx2"], || Err(io::ErrorKind::NotFound.into())).is_none());
    }

    // These optional probes never run the files or call the launcher.
    // Compile cpu.rs with rustc --edition 2024 --test -O -C target-cpu=x86-64.
    #[cfg(target_arch = "x86_64")]
    #[test]
    #[ignore = "requires a known x86-64-v3 host and a baseline test binary"]
    fn known_v3_host_exposes_the_required_features() {
        assert!(!cfg!(target_feature = "avx2"), "use a baseline CPU target");
        let missing = unavailable();
        assert!(missing.is_empty(), "unavailable on this host: {missing:?}");
    }

    fn inspect_runner(variable: &str, expected: bool) {
        let path = std::env::var_os(variable).unwrap_or_else(|| panic!("set {variable}"));
        let path = Path::new(&path);
        // An I/O error or an empty file cannot pass as a negative control.
        let mut file = std::fs::File::open(path).unwrap();
        let mut mz = [0; 2];
        file.read_exact(&mut mz).unwrap();
        assert_eq!(&mz, b"MZ", "{variable}: expected a Windows executable");
        let found = marked_v3(file).unwrap();
        assert_eq!(found, expected, "{variable}: unexpected marker state");
        assert_eq!(
            incompatibility(path).is_some(),
            expected && !unavailable().is_empty()
        );
    }

    #[test]
    #[ignore = "set VODKA_TEST_V3_EXE to the packaged x86-64-v3 runtime"]
    fn packaged_v3_runner_is_marked() {
        inspect_runner("VODKA_TEST_V3_EXE", true);
    }

    #[test]
    #[ignore = "set VODKA_TEST_BASELINE_EXE to a known lower-target runtime, not merely a debug build"]
    fn lower_target_runner_is_not_marked() {
        inspect_runner("VODKA_TEST_BASELINE_EXE", false);
    }
}
