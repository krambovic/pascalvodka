//! Exercise the real replacement planner and Cargo staging without DXC or the title.
//! Also runnable standalone: rustc --edition 2024 --test apps/larp/tests/shader_staging.rs
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[allow(dead_code)]
#[path = "../build.rs"]
mod build;

const DIRECT: &str = "0000000000000001.compute";
const SHARED: &str = "0000000000000002.compute";
const SHADOW: &str = "191ecaed66eea3b1.compute";

struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("vodka-stage-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        fs::create_dir_all(path.join("shaders/replace")).unwrap();
        Self(path)
    }

    fn source(&self, name: &str, data: &str, tick: u64) {
        write(&self.0.join("shaders/replace").join(name), data.as_bytes(), tick);
    }

    fn run(&self, profile: &str, tick: u64) -> usize {
        let out = self.0.join(profile).join("build/larp-fixture/out");
        fs::create_dir_all(&out).unwrap();
        let mut calls = 0;
        build::build_replacements(&self.0, &out, |jobs, _| {
            calls = jobs.len();
            for (from, to, target, opt, miss) in jobs {
                let content = fs::read_to_string(from).unwrap();
                let bytes = format!("{tick}:{content}:{target}:{opt}:{miss}");
                write(&to, bytes.as_bytes(), tick);
            }
        });
        calls
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn write(path: &Path, data: &[u8], tick: u64) {
    fs::write(path, data).unwrap();
    let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000 + 10 * tick);
    fs::File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
}

#[test]
fn cold_and_warm_cargo_layouts_get_both_miss_sources_and_the_od_sidecar() {
    let f = Fixture::new("layouts");
    f.source(&format!("{DIRECT}.hlsl"), "#if LARP_RT_MISS\n#endif", 1);
    f.source(&format!("{SHARED}.hlsl"), "#include \"common.hlsli\"", 1);
    f.source("common.hlsli", "#ifdef LARP_RT_MISS\n#endif", 1);
    f.source(&format!("{SHADOW}.hlsl"), "// two optimization levels", 1);
    f.source(&format!("{DIRECT}.views"), "views", 1);
    let canonical = f.0.join("target/shader-replace");
    let direct = format!("{DIRECT}.miss.dxil");
    let shared = format!("{SHARED}.miss.dxil");
    let profiles = ["target/debug", "external/target/release"];
    assert_eq!(f.run(profiles[0], 2), 6);
    for profile in profiles {
        assert_eq!(f.run(profile, 3), 0);
        let stage = f.0.join(profile).join("shader-replace");
        for name in [
            format!("{DIRECT}.dxil"),
            format!("{DIRECT}.views"),
            format!("{SHARED}.dxil"),
            format!("{SHADOW}.dxil"),
            format!("nvidia-od/{SHADOW}.dxil"),
            direct.clone(),
            shared.clone(),
        ] {
            assert_eq!(fs::read(stage.join(&name)).unwrap(), fs::read(canonical.join(&name)).unwrap());
        }
        // An accidentally deleted staged file needs a copy, not another DXC invocation.
        fs::remove_file(stage.join(&direct)).unwrap();
        assert_eq!(f.run(profile, 3), 0);
        assert!(stage.join(&direct).is_file());
    }
    assert_eq!(f.run("target/x86_64-pc-windows-msvc/release", 3), 0);
    assert!(!f.0.join("target/x86_64-pc-windows-msvc/release/shader-replace").exists());

    // Refresh on an include edit, then drop only its miss. Even if the
    // canonical folder still has stale bytes they no longer belong in built.
    let before = fs::read(canonical.join(&shared)).unwrap();
    f.source("common.hlsli", "#ifdef LARP_RT_MISS\n// changed\n#endif", 4);
    assert_eq!(f.run(profiles[0], 5), 6);
    let stage = f.0.join(profiles[0]).join("shader-replace");
    let after = fs::read(stage.join(&shared)).unwrap();
    assert_ne!(before, after);
    assert_eq!(after, fs::read(canonical.join(&shared)).unwrap());
    f.source("common.hlsli", "// no miss needed", 6);
    assert_eq!(f.run(profiles[0], 7), 5);
    for profile in profiles {
        assert_eq!(f.run(profile, 8), 0);
        let stage = f.0.join(profile).join("shader-replace");
        assert!(!stage.join(&shared).exists());
        assert!(stage.join(&direct).is_file());
    }
    assert_eq!(fs::read(canonical.join(&shared)).unwrap(), after);
}

#[test]
fn never_claim_or_prune_user_files() {
    let f = Fixture::new("custom");
    let source = format!("{DIRECT}.hlsl");
    let name = format!("{DIRECT}.miss.dxil");
    f.source(&source, "#ifdef LARP_RT_MISS\n#endif", 1);
    assert_eq!(f.run("target/debug", 2), 2);
    let edited = f.0.join("target/debug/shader-replace").join(&name);
    let custom = f.0.join("outside/debug/shader-replace");
    fs::create_dir_all(&custom).unwrap();
    let managed = f.0.join("another/debug/shader-replace");
    fs::create_dir_all(managed.join(".vodka-build")).unwrap();
    let paths = [edited, custom.join(&name), managed.join(&name)];
    for path in &paths {
        fs::write(path, b"user copy").unwrap();
    }
    assert_eq!(f.run("untouched/debug", 3), 0);
    for profile in ["target/debug", "outside/debug", "another/debug"] {
        assert_eq!(f.run(profile, 3), 0);
    }
    fs::remove_file(f.0.join("shaders/replace").join(source)).unwrap();
    for profile in ["target/debug", "outside/debug", "another/debug", "untouched/debug"] {
        assert_eq!(f.run(profile, 4), 0);
    }
    assert!(!f.0.join("untouched/debug/shader-replace").join(name).exists());
    for path in paths {
        assert_eq!(fs::read(path).unwrap(), b"user copy");
    }
    assert_eq!(fs::read_dir(custom).unwrap().count(), 1);
}
