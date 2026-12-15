//! Private DirectStorage worker buffers. Adapted from ExzoTikStyle's
//! larpcity/larp#6756 for fallible reads and delayed zlib replay.
use std::cell::Cell;
use std::collections::TryReserveError;
use std::ops::Deref;
use std::thread::LocalKey;

// Two retained buffers per worker. The compressed bytes must stay intact
// while zlib writes the intermediate stream for a BCPack request.
pub(super) const RETAIN: usize = 1 << 20;
thread_local! {
    static READ: Cell<Vec<u8>> = const { Cell::new(Vec::new()) };
    static PACKED: Cell<Vec<u8>> = const { Cell::new(Vec::new()) };
}

#[derive(Debug)]
pub(super) enum Source {
    Memory(&'static [u8]),
    Owned(Buffer),
}

impl Deref for Source {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Self::Memory(slice) => slice,
            Self::Owned(buf) => buf,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Slot {
    Read,
    Packed,
}

impl Slot {
    fn cache(self) -> &'static LocalKey<Cell<Vec<u8>>> {
        match self {
            Self::Read => &READ,
            Self::Packed => &PACKED,
        }
    }

    pub(super) fn take(self, len: usize) -> Result<Buffer, TryReserveError> {
        let buf = if (1..=RETAIN).contains(&len) {
            self.cache().take()
        } else {
            Vec::new()
        };
        let mut result = Buffer { buf, len, slot: self };
        let used = result.buf.len();
        if len > used {
            result.buf.try_reserve_exact(len - used)?;
            result.buf.resize(len, 0);
        }
        Ok(result)
    }
}

#[derive(Debug)]
pub(super) struct Buffer {
    buf: Vec<u8>,
    len: usize,
    slot: Slot,
}

impl Buffer {
    /// Callers overwrite the entire prefix or return an error. A short
    /// successful inflate exposes only the bytes the decoder produced.
    pub(super) fn output(&mut self) -> &mut [u8] {
        &mut self.buf[..self.len]
    }

    pub(super) fn truncate(&mut self, len: usize) {
        self.len = self.len.min(len);
    }
}

impl Deref for Buffer {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        if !(1..=RETAIN).contains(&self.buf.capacity()) {
            return;
        }
        // No TLS borrow across I/O, callbacks or replay. A nested request
        // can return first, in which case retain the larger allocation.
        let _ = self.slot.cache().try_with(|cache| {
            let prev = cache.take();
            cache.set(if prev.capacity() > self.buf.capacity() {
                prev
            } else {
                std::mem::take(&mut self.buf)
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_and_intermediate_can_overlap_and_replay_only_the_written_prefix() {
        let mut read = Slot::Read.take(16384).unwrap();
        read.output().fill(0x29);
        let mut packed = Slot::Packed.take(32768).unwrap();
        packed.output().fill(0x38);
        packed.truncate(19);
        assert_eq!(&*packed, &[0x38; 19]);
        let read = Source::Owned(read);
        let mut nested = Slot::Read.take(4096).unwrap();
        nested.output().fill(0x47);
        assert!(read.iter().all(|&b| b == 0x29));
        let (a, b) = (read.as_ptr(), packed.as_ptr());
        drop(nested);
        drop(packed);
        drop(read);
        assert_eq!(Slot::Read.take(8192).unwrap().as_ptr(), a);
        assert_eq!(Slot::Packed.take(16384).unwrap().as_ptr(), b);
    }

    #[test]
    fn outliers_and_rejected_allocations_preserve_a_warm_slot() {
        let warm = Slot::Read.take(RETAIN).unwrap();
        let ptr = warm.as_ptr();
        drop(warm);
        assert!(Slot::Read.take(0).unwrap().is_empty());
        drop(Slot::Read.take(RETAIN + 1).unwrap());
        assert!(Slot::Read.take(usize::MAX).is_err());
        let reused = Slot::Read.take(4).unwrap();
        assert_eq!(reused.len(), 4);
        assert_eq!(reused.as_ptr(), ptr);
        assert!(reused.buf.capacity() <= RETAIN);
    }
}
