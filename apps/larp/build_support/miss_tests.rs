//! CPU-only checks of the real miss scanner. No staging, DXC or game files.
use super::{has_miss_form, newest_include};
use std::fs;
use std::path::{Path, PathBuf};

struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("vodka-miss-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn source(&self, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join("main.hlsl");
        fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn assert_include_error(source: &Path, path: &Path) {
    let expected = fs::read_to_string(path).unwrap_err();
    let actual = has_miss_form(source).unwrap_err();
    assert_eq!(actual.kind(), expected.kind());
    assert_eq!(actual.to_string(), format!("{}: {expected}", path.display()));
}

#[test]
fn no_hash_still_checks_the_token_and_utf8() {
    let f = Fixture::new("plain");
    assert!(!has_miss_form(&f.source("float value;\r\n")).unwrap());
    assert!(has_miss_form(&f.source("// LARP_RT_MISS\r\n")).unwrap());
    for bytes in [b"LARP_RT_MISS\xff".as_slice(), b"#include \"absent.h\"\r\n\xff"] {
        assert_eq!(has_miss_form(&f.source(bytes)).unwrap_err().kind(), std::io::ErrorKind::InvalidData);
    }
}

#[test]
fn quoted_crlf_include_is_refreshed_but_its_own_includes_are_not_followed() {
    let f = Fixture::new("crlf");
    let source = f.source("\u{2003}\t#include  \t\"sub/header.hlsli\"  \r\n");
    let sub = f.0.join("sub");
    fs::create_dir(&sub).unwrap();
    let header = sub.join("header.hlsli");
    fs::write(&header, "#include \"absent.h\"\r\n").unwrap();
    assert!(!has_miss_form(&source).unwrap());
    fs::write(&header, "#ifdef LARP_RT_MISS\r\n#endif\r\n").unwrap();
    assert!(has_miss_form(&source).unwrap());
    let mut newest = None;
    newest_include(&f.0, &mut newest);
    assert_eq!(newest, Some(fs::metadata(header).unwrap().modified().unwrap()));
}

#[test]
fn a_positive_match_never_hides_a_later_missing_include() {
    let f = Fixture::new("positive");
    let missing = f.0.join("absent.h");
    let direct = f.source("LARP_RT_MISS\r\n #include\"absent.h\"\r\n");
    assert_include_error(&direct, &missing);
    fs::write(f.0.join("hit.h"), "LARP_RT_MISS").unwrap();
    let indirect = f.source("#include \"hit.h\"\n#include \"absent.h\"\n");
    assert_include_error(&indirect, &missing);
}

#[test]
fn include_errors_keep_the_first_path_and_original_error_kind() {
    let f = Fixture::new("unreadable");
    let source = f.source("#include \"first.h\"\n#include \"absent.h\"\n");
    let first = f.0.join("first.h");
    fs::write(&first, [0xff]).unwrap();
    assert_include_error(&source, &first);
    fs::remove_file(&first).unwrap();
    fs::create_dir(&first).unwrap();
    assert_include_error(&source, &first);
}
