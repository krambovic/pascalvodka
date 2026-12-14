//! Per-recording reservations in a per-list indirect argument buffer.

use super::{HostList, host, name};
use crate::hostmem::Pool;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COMMON, ID3D12Resource,
};

pub(super) struct Scratch<T> {
    buffer: Option<(T, u64)>,
    recording: u64,
    used: u64,
}

impl<T> Default for Scratch<T> {
    fn default() -> Self {
        Self { buffer: None, recording: 0, used: 0 }
    }
}

impl<T: Clone> Scratch<T> {
    /// None only ensures capacity (test prewarm). Return any displaced
    /// buffer so the caller can retain it *after* dropping the slot lock.
    fn reserve(
        &mut self,
        recording: Option<u64>,
        size: u64,
        make: impl FnOnce(u64) -> Option<T>,
    ) -> Option<(T, u64, Option<T>)> {
        let at = if recording == Some(self.recording) { self.used } else { 0 };
        let end = at.checked_add(size)?;
        let needed = end.max(64 << 10);
        let (buffer, old) = match &self.buffer {
            Some((buffer, cap)) if *cap >= needed => (buffer.clone(), None),
            _ => {
                let prev = self.buffer.as_ref().map_or(0, |(_, cap)| *cap);
                let alloc = prev.saturating_mul(2).max(needed).checked_next_multiple_of(64 << 10)?;
                let buffer = make(alloc)?;
                let old = self.buffer.replace((buffer.clone(), alloc));
                (buffer, old.map(|(b, _)| b))
            }
        };
        // Commit only after success. Even when the buffer grows, retain
        // the same absolute offsets as the original recording.
        if let Some(id) = recording {
            self.recording = id;
            self.used = end;
        }
        Some((buffer, at, old))
    }
}

impl HostList {
    /// A clamp writes without waiting for earlier fetches, so its bytes
    /// must never overlap a preceding reservation in this recording.
    pub(crate) fn indirect_slot(&self, size: u64) -> Option<(ID3D12Resource, u64)> {
        self.indirect_space(Some(self.id()), size)
    }

    /// Ensure capacity without consuming any slots.
    #[cfg(test)]
    pub(crate) fn indirect_scratch(&self, size: u64) -> Option<ID3D12Resource> {
        self.indirect_space(None, size).map(|(buffer, _)| buffer)
    }

    fn indirect_space(&self, recording: Option<u64>, size: u64) -> Option<(ID3D12Resource, u64)> {
        // As for draw state, one thread records a list. reset/release
        // assign a fresh id only after its submissions finish. No cursor
        // reset on submission or replay, and no extra lock in clear().
        let mut slot = self.indirect_args.lock().unwrap_or_else(|e| e.into_inner());
        let (buffer, at, old) = slot.reserve(recording, size, |alloc| {
            let host = host()?;
            let buffer = crate::heaps::buffer(
                &host.device,
                crate::heaps::Kind::Card,
                Pool::Bind,
                alloc,
                D3D12_RESOURCE_STATE_COMMON,
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            )
            .or_else(|| host.uav_buffer(Pool::Bind, alloc))?;
            name(&buffer, || format!("indirect arguments {alloc:#x}"));
            Some(buffer)
        })?;
        drop(slot);
        if let Some(old) = old {
            self.keep(&old);
        }
        Some((buffer, at))
    }
}

#[cfg(test)]
mod tests {
    use super::{HostList, ID3D12Resource, Scratch};
    use crate::host::offline_host;
    use std::time::Instant;
    use windows::core::{IUnknown, Interface};

    const BATCH: u64 = 256 * 16;

    #[test]
    fn indirect_slot_failure_does_not_consume_or_retire() {
        let mut s = Scratch::<u64>::default();
        let first = (65536, 0, None);
        assert_eq!(s.reserve(None, 1, Some), Some(first));
        assert_eq!(s.reserve(Some(1), 65536, |_| panic!("prewarm lost")), Some(first));
        assert_eq!(s.reserve(Some(1), 1, |_| None), None);
        assert_eq!(s.reserve(Some(1), u64::MAX, |_| panic!("end overflow")), None);
        assert_eq!(s.reserve(Some(2), u64::MAX, |_| panic!("rounding overflow")), None);
        let grown = (131072, 65536, Some(65536));
        assert_eq!(s.reserve(Some(1), BATCH, Some), Some(grown));
        assert_eq!(s.reserve(None, 1, Some), Some((131072, 0, None)));
        assert_eq!(s.reserve(Some(1), 12, Some), Some((131072, 69632, None)));
        assert_eq!(s.reserve(Some(1), 16, Some), Some((131072, 69644, None)));
        assert_eq!(s.reserve(Some(2), BATCH, Some), Some((131072, 0, None)));
    }

    #[test]
    #[ignore = "isolated D3D12 lists and buffers; no GPU submission"]
    fn indirect_slot_growth_keeps_old_buffer_until_reset() {
        let host = offline_host().unwrap();
        for compute in [false, true] {
            let list = host.new_list_for(compute).unwrap();
            let id = list.id();
            let first = list.indirect_scratch(16 * BATCH).unwrap();
            for i in 0..16 {
                let (current, at) = list.indirect_slot(BATCH).unwrap();
                assert_eq!((current.as_raw(), at), (first.as_raw(), i * BATCH));
            }
            let (next, at) = list.indirect_slot(BATCH).unwrap();
            assert_eq!(at, 16 * BATCH);
            assert_ne!(first.as_raw(), next.as_raw());
            // Check the actual COM hold, not only its deduplication key.
            let id_first = first.cast::<IUnknown>().unwrap().as_raw();
            assert!(list.kept_for_test(&first));
            drop(first);
            assert!(list.deferred().kept.iter().any(|obj| obj.as_raw() == id_first));
            list.close();
            list.reset();
            assert_ne!(id, list.id());
            assert!(!list.deferred().kept.iter().any(|obj| obj.as_raw() == id_first));
            let (current, at) = list.indirect_slot(BATCH).unwrap();
            assert_eq!((current.as_raw(), at), (next.as_raw(), 0));
            let id = list.id();
            list.close();
            list.release();
            list.open();
            assert_ne!(id, list.id());
            let (current, at) = list.indirect_slot(BATCH).unwrap();
            assert_eq!((current.as_raw(), at), (next.as_raw(), 0));
            list.close();
            list.release();
        }
    }

    #[test]
    #[ignore = "isolated D3D12 DIRECT conversion and readback, LARP_CARD_TIMES=0"]
    fn indirect_growth_reads_both_generations_after_fence_direct() {
        read_growth(crate::queues::GRAPHICS);
    }

    #[test]
    #[ignore = "isolated D3D12 COMPUTE conversion and readback, LARP_ASYNC_COMPUTE=1, LARP_CARD_TIMES=0"]
    fn indirect_growth_reads_both_generations_after_fence_compute() {
        read_growth(crate::queues::COMPUTE);
    }

    // Two compute dispatches and copies on one queue, never a graphics draw.
    // The marker is private to this test. No queue waits or simulated stalls.
    fn read_growth(q: usize) {
        use crate::askwhy::{Ask, Who};
        use crate::barriers::{Wait, wait};
        use crate::host::wait_test_support::wait_for_marker;
        use crate::hostmem::Pool;
        use crate::meshemu::{Batch, compact_run};
        use crate::shadow::Shadow;
        use std::mem::ManuallyDrop;
        use std::sync::Arc;
        use windows::Win32::Graphics::Direct3D12::{
            D3D12_COMMAND_LIST_TYPE_COMPUTE, D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_FENCE_FLAG_NONE,
            D3D12_RANGE, ID3D12Fence,
        };

        assert!(!crate::cardzones::times() && !larp_tracy::connected());
        let host = offline_host().unwrap();
        let compute = q == crate::queues::COMPUTE;
        let kind = if compute { D3D12_COMMAND_LIST_TYPE_COMPUTE } else { D3D12_COMMAND_LIST_TYPE_DIRECT };
        let queue = &host.queues[q];
        let list = host.new_list_for(compute).unwrap();
        // SAFETY: query live objects and create an initially unsignalled fence.
        let marker: ID3D12Fence = unsafe {
            assert_eq!(queue.GetDesc().Type, kind, "do not substitute a second DIRECT queue");
            assert_eq!(list.list.GetType(), kind);
            host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap()
        };
        let back = host.read_back_buffer(Pool::ReadBack, 3 * 16 + 4).unwrap();
        let mut work = (list, back, marker);
        let mut grown = None;
        for (value, x, y, z) in [(1u64, 7u32, 23u32, 0u32), (2, 41, 5, 11)] {
            let (list, back, _) = &work;
            let id = list.id();
            let (upload, data) = host.upload_buffer(Pool::Upload, 40).unwrap();
            // SAFETY: one record at byte 0, padding, then two at byte 16.
            unsafe { data.cast::<[u32; 10]>().write_unaligned([x, 1, 1, 0, y, 1, 1, z, 1, 1]) };
            let source = Arc::new(Shadow::pieces(upload, 0x10000, 40));
            let weak = Arc::downgrade(&source);
            source.refresh(list, 0x10000, 40, Ask::sized(Who::Indirect, 40));
            if value == 1 {
                // Reserve the gap without issuing 15 unrelated dispatches.
                assert_eq!(list.indirect_slot(15 * BATCH).unwrap().1, 0);
            }
            let mut first = Batch::open(list, &source).unwrap();
            let at = first.place(source.id(), 0, 96).unwrap();
            let second = compact_run(list, source.gpu(0x10010), 103, 2).unwrap();
            let old = first.scratch.cast::<IUnknown>().unwrap().as_raw();
            if let Some(buffer) = grown {
                assert_eq!((at, second.base), (0, BATCH));
                assert_eq!(first.scratch.as_raw(), buffer);
                assert_eq!(second.buffer.as_raw(), buffer);
            } else {
                assert_eq!((at, second.base), (15 * BATCH, 16 * BATCH));
                assert_ne!(first.scratch.as_raw(), second.buffer.as_raw());
                grown = Some(second.buffer.as_raw());
            }
            assert_eq!(second.count_at, second.base + 32);
            // Both the records and the count must change after reset.
            let expected = if z == 0 {
                vec![96, x, 0, 0, 103, y, 0, 0, 1]
            } else {
                vec![96, x, 0, 0, 103, y, 0, 0, 103, z, 0, 0, 2]
            };
            let compact_bytes = if z == 0 { 16 } else { 32 };
            wait(list, Wait::CopyBefore);
            // SAFETY: copy only the live records and the compact count.
            unsafe {
                list.list.CopyBufferRegion(back, 0, &first.scratch, at, 16);
                list.list.CopyBufferRegion(back, 16, &second.buffer, second.base, compact_bytes);
                list.list.CopyBufferRegion(back, 16 + compact_bytes, &second.buffer, second.count_at, 4);
            }
            list.note_gpu_work();
            list.close();
            drop((first, second, source));
            assert_eq!(weak.strong_count(), 1, "the recording must own the source");
            if value == 1 {
                assert!(list.deferred().kept.iter().any(|obj| obj.as_raw() == old));
            }

            // On a failed signal or timeout, leave the in-flight resources
            // alive until the isolated process exits, not freed on unwind.
            let native = list.list.cast().unwrap();
            let flight = ManuallyDrop::new(work);
            // SAFETY: closed list of the verified type, retained through the marker.
            unsafe {
                crate::residency::execute(queue, &[Some(native)]);
                queue.Signal(&flight.2, value).unwrap();
            }
            wait_for_marker(&flight.2, value);
            work = ManuallyDrop::into_inner(flight);
            let (list, back, _) = &work;
            let mut got = vec![0u32; expected.len()];
            assert_eq!(got.len() as u64 * 4, 20 + compact_bytes);
            // SAFETY: this queue completed all three copies before the marker.
            unsafe {
                let mut mapped = std::ptr::null_mut();
                back.Map(0, None, Some(&mut mapped)).unwrap();
                assert!(!mapped.is_null());
                for (i, word) in got.iter_mut().enumerate() {
                    *word = mapped.cast::<u32>().add(i).read_unaligned();
                }
                back.Unmap(0, Some(&D3D12_RANGE::default()));
            }
            assert_eq!(got, expected, "queue={q}, marker={value}");
            assert_eq!(weak.strong_count(), 1);
            if value == 1 {
                list.reset();
            } else {
                list.release();
            }
            assert_ne!(list.id(), id);
            assert!(weak.upgrade().is_none());
            assert!(!list.deferred().kept.iter().any(|obj| obj.as_raw() == old));
        }
    }

    // Previous implementation, kept out of production. Each timed arm
    // starts with an empty recording and the same preallocated resource.
    fn reference(list: &HostList, size: u64) -> Option<(ID3D12Resource, u64)> {
        let at = list.deferred().indirect_used;
        let buffer = list.indirect_scratch(at.checked_add(size)?)?;
        list.deferred().indirect_used = at + size;
        Some((buffer, at))
    }

    const N: usize = 32;

    #[inline(never)]
    fn sample<const OLD: bool>(list: &HostList, expected: &ID3D12Resource) -> u128 {
        list.close();
        list.reset();
        let mut slots = [(0usize, 0u64); N];
        let start = Instant::now();
        for result in &mut slots {
            let slot = if OLD { reference(list, BATCH) } else { list.indirect_slot(BATCH) };
            let (buffer, at) = slot.unwrap();
            *result = (buffer.as_raw() as usize, at);
        }
        let ns = start.elapsed().as_nanos();
        for (i, slot) in slots.into_iter().enumerate() {
            assert_eq!(slot, (expected.as_raw() as usize, i as u64 * BATCH));
        }
        ns
    }

    #[test]
    #[ignore = "CPU timing with a preallocated D3D12 buffer; no GPU submission"]
    fn indirect_slot_cpu_pairs() {
        let host = offline_host().unwrap();
        assert!(host.pascal_1070());
        let list = host.new_list().unwrap();
        let buffer = list.indirect_scratch(N as u64 * BATCH).unwrap();
        let mut pairs = Vec::new();
        for round in 0usize..28 {
            let mut ns = [0u128; 2];
            for arm in [0, 1, 1, 0] {
                let arm = arm ^ (round % 2);
                ns[arm] += if arm == 0 {
                    sample::<true>(&list, &buffer)
                } else {
                    sample::<false>(&list, &buffer)
                };
            }
            if round >= 4 {
                pairs.push(ns);
            }
        }
        list.close();
        list.release();
        let wins = pairs.iter().filter(|[old, new]| new < old).count();
        let median = |arm: usize| {
            let mut times: Vec<_> = pairs.iter().map(|pair| pair[arm]).collect();
            times.sort_unstable();
            (times[11] + times[12]) as f64 / (4 * N) as f64
        };
        eprintln!(
            "indirect_slot CPU ns/slot ABBA/BAAB: old={:.2} new={:.2} wins={wins}/24 debug_assertions={}",
            median(0), median(1), cfg!(debug_assertions)
        );
    }
}
