use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::Converter;

/// Identifies one conversion result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CacheKey(blake3::Hash);

impl CacheKey {
    pub fn new(converter: &dyn Converter, input: &[u8]) -> Self {
        let mut h = blake3::Hasher::new();
        h.update(converter.id().as_bytes());
        h.update(&[0]);
        h.update(&converter.version().to_le_bytes());
        h.update(input);
        CacheKey(h.finalize())
    }

    pub fn to_hex(&self) -> String {
        self.0.to_hex().to_string()
    }
}

/// Content-addressed store under the user's cache directory.
#[derive(Debug, Clone)]
pub struct Cache {
    root: PathBuf,
}

impl Cache {
    /// Opens (creating) a cache at `root`. Refuses locations inside the repo.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        larp_core::ensure_outside_repo(&root)?;
        std::fs::create_dir_all(&root).with_context(|| format!("creating {}", root.display()))?;
        Ok(Cache { root })
    }

    pub fn path_for(&self, key: &CacheKey) -> PathBuf {
        let hex = key.0.to_hex();
        self.root.join(&hex[..2]).join(&hex[2..])
    }

    /// Returns the cached output for `input`, converting it first if needed.
    pub fn get_or_convert(&self, converter: &dyn Converter, input: &[u8]) -> Result<PathBuf> {
        let looking = larp_tracy::zone!("cache: look up");
        let key = CacheKey::new(converter, input);
        let path = self.path_for(&key);
        let found = path.is_file();
        drop(looking);
        if found {
            tracing::trace!(converter = converter.id(), key = %key.to_hex(), "cache: hit");
            return Ok(path);
        }
        let output = converter
            .convert(input)
            .with_context(|| format!("converter {} v{}", converter.id(), converter.version()))?;
        let _zone = larp_tracy::zone!("cache: write");
        let dir = path.parent().expect("hashed path has a parent");
        std::fs::create_dir_all(dir)?;
        // Write-then-rename so readers never see partial output.
        let tmp = tempfile_in(dir);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        let written = file.write_all(&output);
        drop(file);
        let published = written.and_then(|()| std::fs::rename(&tmp, &path));
        if published.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        published?;
        Ok(path)
    }
}

fn tempfile_in(dir: &Path) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(".tmp-{}-{n}", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::{Cache, CacheKey};
    use crate::Converter;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Reverses its input, counting the runs; fails on an empty input.
    struct Reverse {
        id: &'static str,
        version: u32,
        runs: AtomicUsize,
    }

    impl Reverse {
        fn new(id: &'static str, version: u32) -> Self {
            Reverse {
                id,
                version,
                runs: AtomicUsize::new(0),
            }
        }

        fn runs(&self) -> usize {
            self.runs.load(Ordering::Relaxed)
        }
    }

    impl Converter for Reverse {
        fn id(&self) -> &'static str {
            self.id
        }

        fn version(&self) -> u32 {
            self.version
        }

        fn convert(&self, input: &[u8]) -> anyhow::Result<Vec<u8>> {
            self.runs.fetch_add(1, Ordering::Relaxed);
            anyhow::ensure!(!input.is_empty(), "nothing to reverse");
            Ok(input.iter().rev().copied().collect())
        }
    }

    /// A fresh cache root outside the source tree, removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("larp-cache-{name}-{}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            Scratch(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Every file below `dir`, relative to it.
    fn files(dir: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut pending = vec![dir.to_path_buf()];
        while let Some(next) = pending.pop() {
            for entry in std::fs::read_dir(&next).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    found.push(path.strip_prefix(dir).unwrap().to_path_buf());
                }
            }
        }
        found
    }

    #[test]
    fn the_key_depends_on_the_converter_its_version_and_the_input() {
        let key = CacheKey::new(&Reverse::new("a", 1), b"input");
        assert_eq!(key, CacheKey::new(&Reverse::new("a", 1), b"input"));
        assert_ne!(key, CacheKey::new(&Reverse::new("b", 1), b"input"));
        assert_ne!(key, CacheKey::new(&Reverse::new("a", 2), b"input"));
        assert_ne!(key, CacheKey::new(&Reverse::new("a", 1), b"inpu"));
        // The id ends where the input begins.
        assert_ne!(
            CacheKey::new(&Reverse::new("ab", 1), b""),
            CacheKey::new(&Reverse::new("a", 1), b"b")
        );
        assert_eq!(key.to_hex().len(), 64);
    }

    #[test]
    fn cache_paths_keep_every_lowercase_prefix_and_the_public_hex_suffix() {
        let cache = Cache { root: PathBuf::from("cache [é]") };
        for first in 0..=u8::MAX {
            let bytes = std::array::from_fn(|i| first.wrapping_add(i as u8));
            let key = CacheKey(blake3::Hash::from_bytes(bytes));
            let hex = key.to_hex();
            assert_eq!(hex.len(), 64);
            assert!(hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
            let expected = cache.root.join(format!("{first:02x}")).join(&hex[2..]);
            assert_eq!(cache.path_for(&key).as_os_str(), expected.as_os_str());
        }
    }

    #[test]
    fn cache_paths_reuse_old_entries_until_the_reader_rejects_them() {
        let scratch = Scratch::new("shader-paths");
        let cache = Cache::open(&scratch.0).unwrap();
        let normal = Reverse::new("shader.dxil", 2);
        let masked = Reverse::new("shader-quad-mask.dxil", 2);
        let input = b"\xff\0abc";
        let legacy = |converter: &Reverse| {
            let hex = CacheKey::new(converter, input).to_hex();
            scratch.0.join(&hex[..2]).join(&hex[2..])
        };
        let old = legacy(&normal);
        let other = legacy(&masked);
        assert_ne!(old, other);
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, b"truncated").unwrap();

        // The store returns an existing file as-is. The caller validates its contents.
        assert_eq!(cache.get_or_convert(&normal, input).unwrap(), old);
        assert_eq!(normal.runs(), 0);
        assert_eq!(std::fs::read(&old).unwrap(), b"truncated");
        assert_eq!(cache.get_or_convert(&masked, input).unwrap(), other);
        assert_eq!(cache.get_or_convert(&masked, input).unwrap(), other);
        assert_eq!(masked.runs(), 1);
        assert_eq!(std::fs::read(&other).unwrap(), b"cba\0\xff");

        // Model the shader reader deleting a bad entry before retrying the same key.
        std::fs::remove_file(&old).unwrap();
        assert_eq!(cache.get_or_convert(&normal, input).unwrap(), old);
        assert_eq!(normal.runs(), 1);
        assert_eq!(std::fs::read(&old).unwrap(), b"cba\0\xff");
        assert_eq!(files(&scratch.0).len(), 2);
    }

    #[test]
    fn an_output_is_stored_under_its_key_and_converted_once() {
        let scratch = Scratch::new("once");
        let cache = Cache::open(&scratch.0).unwrap();
        let reverse = Reverse::new("reverse", 1);

        let path = cache.get_or_convert(&reverse, b"abc").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"cba");
        let hex = CacheKey::new(&reverse, b"abc").to_hex();
        assert_eq!(path, scratch.0.join(&hex[..2]).join(&hex[2..]));
        assert_eq!(path, cache.path_for(&CacheKey::new(&reverse, b"abc")));

        assert_eq!(cache.get_or_convert(&reverse, b"abc").unwrap(), path);
        assert_eq!(reverse.runs(), 1, "the second call is a hit");

        let other = cache.get_or_convert(&reverse, b"abd").unwrap();
        assert_ne!(other, path);
        assert_eq!(std::fs::read(&other).unwrap(), b"dba");
        // A new version converts again and leaves the old output alone.
        let newer = Reverse::new("reverse", 2);
        assert_ne!(cache.get_or_convert(&newer, b"abc").unwrap(), path);
        assert_eq!(newer.runs(), 1);
        assert_eq!(
            files(&scratch.0).len(),
            3,
            "outputs only, no temporary files"
        );
    }

    #[test]
    fn a_failed_conversion_stores_nothing_and_is_tried_again() {
        let scratch = Scratch::new("failed");
        let cache = Cache::open(&scratch.0).unwrap();
        let reverse = Reverse::new("reverse", 7);

        let error = cache.get_or_convert(&reverse, b"").unwrap_err();
        assert_eq!(
            format!("{error:#}"),
            "converter reverse v7: nothing to reverse"
        );
        assert!(cache.get_or_convert(&reverse, b"").is_err());
        assert_eq!(reverse.runs(), 2);
        assert_eq!(files(&scratch.0), Vec::<PathBuf>::new());
    }

    #[test]
    fn an_empty_output_is_a_hit_too() {
        struct Nothing(AtomicUsize);
        impl Converter for Nothing {
            fn id(&self) -> &'static str {
                "nothing"
            }
            fn version(&self) -> u32 {
                0
            }
            fn convert(&self, _: &[u8]) -> anyhow::Result<Vec<u8>> {
                self.0.fetch_add(1, Ordering::Relaxed);
                Ok(Vec::new())
            }
        }
        let scratch = Scratch::new("empty");
        let cache = Cache::open(&scratch.0).unwrap();
        let nothing = Nothing(AtomicUsize::new(0));
        let path = cache.get_or_convert(&nothing, b"x").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"");
        assert_eq!(cache.get_or_convert(&nothing, b"x").unwrap(), path);
        assert_eq!(nothing.0.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn threads_converting_the_same_input_all_get_the_whole_output() {
        let scratch = Scratch::new("threads");
        let cache = Cache::open(&scratch.0).unwrap();
        let reverse = Reverse::new("reverse", 1);
        let input: Vec<_> = (0..=255u8).cycle().take(1 << 16).collect();
        let expected: Vec<_> = input.iter().rev().copied().collect();
        let start = std::sync::Barrier::new(8);

        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    start.wait();
                    let path = cache.get_or_convert(&reverse, &input).unwrap();
                    assert_eq!(std::fs::read(path).unwrap(), expected);
                });
            }
        });
        assert_eq!(files(&scratch.0).len(), 1);
    }

    #[test]
    fn a_cache_inside_the_source_tree_is_refused_and_not_created() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("larp-cache-test-refused");
        assert!(Cache::open(&root).is_err());
        assert!(!root.exists());
    }
}
