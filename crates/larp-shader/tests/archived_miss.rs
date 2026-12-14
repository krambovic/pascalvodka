//! Offline reproduction of the Pascal miss set with a trusted Windows SDK.
//! No title, GPU, downloads, runtime registration or edits to archived files.
//! Run alone in a fresh process. DXC is the absolute pinned x64 dxc.exe;
//! LARP_SHADER_REPLACE points to one of the previously compared folders.
#![cfg(windows)]

use larp_shader::emit::{container_digest, validator::Validator};
use larp_shader::{Container, DxilProgram, FourCC, ShaderKind};
use std::fs;
use std::path::PathBuf;

const MISSES: [&str; 11] = [
    "002e93a6cc2aa355", "07c93bfb77fecebb", "0e64f14fae060d04", "17829ac71aab4e8d",
    "559d9f0184e15fe3", "6d7fe7745ab9c6d8", "96ccb14ef981fd85", "a1b20bc47e3c9597",
    "afeea48bbb9913ad", "dbdbf36298727135", "e8c962358d862e3f",
];

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("fresh.dxil.part"));
        let _ = fs::remove_dir(&self.0);
    }
}

fn trusted_path(name: &str) -> PathBuf {
    let path = PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("set {name}")));
    assert!(path.is_absolute(), "{name} must be absolute");
    path
}

// A heap-indexed ray query need not leave a fixed structure binding in PSV0.
// Check the feature declaration independently, using each full shader as
// the positive control. This test only reads files: no DXC, DLL or device.
#[test]
#[ignore = "requires the paired full and miss shader-replace folder"]
fn archived_miss_drops_inline_raytracing_requirement() {
    // SFI0 feature bit, not the DXIL metadata ShaderFlags bit (25).
    const RAYTRACING_TIER_1_1: u64 = 1 << 20;
    let archive = trusted_path("LARP_SHADER_REPLACE");
    for id in MISSES {
        for (suffix, requires_rt) in [(".dxil", true), (".miss.dxil", false)] {
            let name = format!("{id}.compute{suffix}");
            let bytes = fs::read(archive.join(&name)).unwrap_or_else(|e| panic!("{name}: {e}"));
            let c = Container::parse(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(c.size, bytes.len(), "{name}: trailing data");
            let mut parts = c.parts.iter().filter(|p| p.fourcc == FourCC::SFI0);
            let sfi = parts.next().unwrap_or_else(|| panic!("{name}: missing SFI0"));
            assert!(parts.next().is_none(), "{name}: duplicate SFI0");
            let flags = u64::from_le_bytes(
                sfi.data.try_into().unwrap_or_else(|_| panic!("{name}: invalid SFI0 size")),
            );
            assert_eq!(flags & RAYTRACING_TIER_1_1 != 0, requires_rt, "{name}: SFI0={flags:#x}");
        }
    }
}

#[test]
#[ignore = "requires a trusted local DXC SDK and a previously compared replacement folder"]
fn archived_miss_matches_sdk() {
    let dxc = trusted_path("DXC");
    let archive = trusted_path("LARP_SHADER_REPLACE");
    let dll = dxc.with_file_name("dxil.dll");
    assert!(dxc.file_name().unwrap().to_str().unwrap().eq_ignore_ascii_case("dxc.exe"));
    assert!(dxc.is_file() && dxc.with_file_name("dxcompiler.dll").is_file() && dll.is_file());
    if std::env::var_os("LARP_DXIL").is_some() {
        assert_eq!(
            trusted_path("LARP_DXIL").canonicalize().unwrap(),
            dll.canonicalize().unwrap(),
            "validator differs from the selected compiler's sibling"
        );
    }
    // Resolve at runtime: isolated checkouts can reuse a test executable.
    let cwd = std::env::current_dir().unwrap();
    let repo = if cwd.ends_with("crates/larp-shader") {
        cwd.ancestors().nth(2).unwrap()
    } else {
        &cwd // standalone rustc from the repo root
    };
    let sources = repo.join("shaders/replace");
    assert!(sources.is_dir() && archive.is_dir());
    let mut validator = Validator::load(Some(&dll)).expect("load the SDK's own dxil.dll");
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    let dir = std::env::temp_dir().join(format!("miss-{}-{}", std::process::id(), nonce.as_nanos()));
    fs::create_dir(&dir).unwrap();
    let scratch = Scratch(dir);
    let output = scratch.0.join("fresh.dxil.part");
    let mut elapsed = std::time::Duration::ZERO;
    for id in MISSES {
        let name = format!("{id}.compute.miss.dxil");
        let source = sources.join(format!("{id}.compute.hlsl"));
        let archived = fs::read(archive.join(&name)).unwrap();
        let start = std::time::Instant::now();
        let run = std::process::Command::new(&dxc)
            .current_dir(&scratch.0)
            .args(["-nologo", "-T", "cs_6_6", "-E", "main", "-HV", "2021", "-O3",
                "-Qstrip_reflect", "-D", "LARP_RT_MISS=1"])
            .arg(source)
            .arg("-Fo")
            .arg(&output)
            .output()
            .unwrap();
        elapsed += start.elapsed();
        assert!(run.status.success(), "{name}: {}", String::from_utf8_lossy(&run.stderr));
        let fresh = fs::read(&output).unwrap();
        fs::remove_file(&output).unwrap();
        // Compare before parsing, digest repair or validation. A mismatch
        // does not imply corruption; it rejects a claim of byte equivalence.
        assert!(archived == fresh, "{name}: not reproduced by this SDK/source pair");
        let c = Container::parse(&archived).unwrap();
        assert_eq!(c.size, archived.len());
        assert_ne!(c.digest, [0; 16]);
        assert_eq!(c.digest, container_digest(&archived), "{name}: bad outer digest");
        assert!(c.part(FourCC::RTS0).is_none());
        assert!(c.part(FourCC::PSV0).is_some());
        let p = DxilProgram::parse(c.part(FourCC::DXIL).unwrap().data).unwrap();
        assert_eq!(p.kind, ShaderKind::Compute);
        assert_eq!(p.shader_model, (6, 6));
        let mut copy = archived.clone(); // IN_PLACE_EDIT must not touch the archived file
        validator.validate(&mut copy).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(copy == archived, "{name}: validator changed the container");
        eprintln!("{name}: {} bytes, exact and validated", archived.len());
    }
    eprintln!("{} sequential DXC processes (compiler + I/O only): {elapsed:?}", MISSES.len());
}
