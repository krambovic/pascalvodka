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
fn interrupted_publication_requires_exact_ownership_evidence() {
    let f = Fixture::new("interrupted");
    let source = format!("{DIRECT}.hlsl");
    let name = format!("{DIRECT}.miss.dxil");
    f.source(&source, "#ifdef LARP_RT_MISS\n#endif", 1);
    let profiles = ["before/debug", "after/debug", "unknown/debug", "edited/debug"];
    for profile in profiles {
        f.run(profile, 2);
        let dir = f.0.join(profile).join("shader-replace");
        let saved = dir.join(".vodka-build").join(format!("{name}.saved"));
        let pending = saved.with_extension("pending");
        let dest = dir.join(&name);
        if profile == "unknown/debug" {
            // Even a byte-identical file without a receipt must remain unowned.
            fs::remove_file(saved).unwrap();
        } else {
            fs::write(&pending, b"next").unwrap();
            match profile {
                "after/debug" => fs::write(dest, b"next").unwrap(),
                "edited/debug" => fs::write(dest, b"user").unwrap(),
                _ => {}
            }
        }
    }
    let old = fs::read(f.0.join("target/shader-replace").join(&name)).unwrap();
    f.source(&source, "#ifdef LARP_RT_MISS\n// updated\n#endif", 3);
    for profile in profiles {
        f.run(profile, 4);
        let dir = f.0.join(profile).join("shader-replace");
        let actual = fs::read(dir.join(&name)).unwrap();
        match profile {
            "unknown/debug" => assert_eq!(actual, old),
            "edited/debug" => assert_eq!(actual, b"user"),
            _ => {
                let current = fs::read(f.0.join("target/shader-replace").join(&name)).unwrap();
                assert_ne!(current, old);
                assert_eq!(actual, current);
                let saved = dir.join(".vodka-build").join(format!("{name}.saved"));
                assert_eq!(fs::read(&saved).unwrap(), current);
                assert!(!saved.with_extension("pending").exists());
            }
        }
    }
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

#[test]
fn parallel_profiles_share_one_cold_compile_and_repair_their_own_files() {
    let f = Fixture::new("parallel");
    f.source(&format!("{DIRECT}.hlsl"), "#if LARP_RT_MISS\n#endif", 1);
    let profiles = ["target/debug", "external/debug", "external/release", "target/debug"];
    let gate = std::sync::Barrier::new(profiles.len());
    let mut calls = std::thread::scope(|scope| {
        let (f, gate) = (&f, &gate);
        let workers = profiles.map(|profile| scope.spawn(move || {
            gate.wait();
            f.run(profile, 2)
        }));
        workers.map(|worker| worker.join().unwrap())
    });
    calls.sort_unstable();
    assert_eq!(calls, [0, 0, 0, 2]);
    let name = format!("{DIRECT}.miss.dxil");
    let canonical = fs::read(f.0.join("target/shader-replace").join(&name)).unwrap();
    for profile in profiles {
        let dir = f.0.join(profile).join("shader-replace");
        let saved = dir.join(".vodka-build").join(format!("{name}.saved"));
        assert_eq!(fs::read(dir.join(&name)).unwrap(), canonical);
        assert_eq!(fs::read(saved).unwrap(), canonical);
    }
}

#[test]
fn missing_include_cannot_prune_a_warm_miss() {
    let f = Fixture::new("missing-include");
    f.source(&format!("{SHARED}.hlsl"), "#include \"common.hlsli\"", 1);
    f.source("common.hlsli", "#ifdef LARP_RT_MISS\n#endif", 1);
    let profile = "target/debug";
    assert_eq!(f.run(profile, 2), 2);
    let dir = f.0.join(profile).join("shader-replace");
    let name = format!("{SHARED}.miss.dxil");
    let original = fs::read(dir.join(&name)).unwrap();
    fs::remove_file(f.0.join("shaders/replace/common.hlsli")).unwrap();
    assert!(std::panic::catch_unwind(|| f.run(profile, 3)).is_err());
    assert_eq!(fs::read(dir.join(&name)).unwrap(), original);
    assert_eq!(fs::read(dir.join(".vodka-build").join(format!("{name}.saved"))).unwrap(), original);
    f.source("common.hlsli", "#ifdef LARP_RT_MISS\n// updated\n#endif", 4);
    assert_eq!(f.run(profile, 5), 2);
    assert_ne!(fs::read(dir.join(name)).unwrap(), original);
}
