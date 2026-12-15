//! One isolated offline process. Use only the system D3D12 runtime or the
//! reviewed Agility SDK, without a proxy in the test executable's directory.
use super::{Recording, copy_memory, held, list_close, submitted};
use crate::host::wait_test_support::{adapter_name, queue_state};
use crate::host::{StepFrom, offline_host};
use crate::hostmem::Pool;
use crate::list::{self, Made};
use crate::object::{S_OK, This};
use crate::queues::GRAPHICS;
use std::ptr::null;
use std::sync::{Arc, atomic::Ordering::Acquire};
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct3D12::D3D12_RANGE;

// The producer reserves the recording locally. Register under the same
// mutex before the scoped translator can acquire it. Never gate a GPU queue.
fn drain(rec: &Arc<Recording>, target: Option<u64>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    std::thread::scope(|scope| {
        let mut inner = held(&rec.inner);
        assert!(inner.scheduled && inner.has_pending());
        scope.spawn(|| assert!(rec.run(false).is_none()));
        while target.map_or_else(|| !rec.done(), |n| rec.translated.load(Acquire) < n) {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(!remaining.is_zero() && rec.wait_for_change(inner, target, remaining));
            inner = held(&rec.inner);
        }
        assert!(!inner.scheduled && !inner.has_pending());
    });
    assert_eq!(rec.waiters.load(Acquire), 0);
    assert_eq!(rec.handed.load(Acquire), rec.translated.load(Acquire));
    assert_eq!(rec.done(), target.is_none());
}

#[test]
#[ignore = "isolated native GTX 1070, offline device, no proxy or capture, five-second card watchdog"]
fn copy_snapshot_precedes_the_close_tail() {
    let _guard = crate::queue::QUEUE_TEST.lock().unwrap_or_else(|e| e.into_inner());
    assert!(!crate::host::on_wine());
    for (key, value) in [("LARP_XESS_FG", "0"), ("LARP_CARD_WAIT", "1"), ("LARP_CARD_WAIT_BOUND_S", "5")] {
        assert_eq!(std::env::var(key).as_deref(), Ok(value), "{key}");
    }
    for key in [
        "LARP_PIX", "LARP_CAPTURE", "LARP_RECORD", "LARP_GPU_TIMING", "LARP_D3D12_DEBUG",
        "LARP_D3D12_GBV", "LARP_D3D12_DRED", "LARP_SHADER_SAVE",
    ] {
        assert!(std::env::var_os(key).is_none(), "unset {key}");
    }
    // Initialize the shared host before any list code can request a gameplay device.
    let host = offline_host().expect("offline D3D12 device");
    assert_eq!(host.adapter_ids(), Some((0x10de, 0x1b81)));
    println!("D3D12 adapter: {}", adapter_name(host));

    // 77 five-word calls per natural chunk, with RESET in the first one.
    const LIVE: usize = 3 * 77;
    const N: usize = LIVE + 2;
    const BYTES: usize = size_of::<[u32; N]>();
    let mut expected: [u32; N] = std::array::from_fn(|i| 0x7100_0000 | i as u32);
    let source = expected.to_vec();
    let mut stage = vec![0xdead_beef_u32; N];
    for (i, guard) in [(0, 0xa5a5_a5a5), (N - 1, 0x5a5a_5a5a)] {
        expected[i] = guard;
        stage[i] = guard;
    }
    // No reallocation or CPU access to the stage until submission has completed.
    let src = source.as_ptr() as u64;
    let dst = stage.as_mut_ptr() as u64;
    let (upload, data) = host.upload_buffer(Pool::Upload, BYTES as u64).unwrap();
    assert!(!data.is_null());
    // SAFETY: the fixture owns the whole mapped upload. A skipped fill must
    // not accidentally reproduce the marker data of a reused allocation.
    unsafe { data.write_bytes(0xcc, BYTES) };
    let readback = host.read_back_buffer(Pool::ReadBack, BYTES as u64).unwrap();
    let mut front = list::boxed(0, null(), Made::Front);
    front.thin.begin(0, null());
    let rec = front.thin.recording.clone().unwrap();
    let this: This = (&raw mut *front).cast_const().cast();
    held(&rec.inner).scheduled = true;
    for i in 1..=LIVE as u64 {
        copy_memory(this, dst + i * 4, src + i * 4, 4, 0);
    }
    assert_eq!(rec.handed.load(Acquire), 3);
    assert!(super::front(this).words.is_empty());
    drain(&rec, Some(3));
    {
        let list = list::host_list(this).expect("translated back list");
        // FillFootprint runs at submission in order with the deferred copies.
        list.defer_fill(data, dst as *const u8, BYTES, StepFrom::FillFootprint);
        list.note_gpu_work();
        // SAFETY: distinct upload and readback allocations, both exactly BYTES,
        // retained through completion. Only this thread records between drains.
        unsafe { list.list.CopyBufferRegion(&readback, 0, &upload, 0, BYTES as u64) };
    }

    // Skipping, repeating or reversing this shift changes the CPU result.
    // Executing it before the fill also changes the independent GPU snapshot.
    held(&rec.inner).scheduled = true;
    for (to, from) in [(1u64, 77u64), (77, 154), (154, 231)] {
        copy_memory(this, dst + to * 4, dst + from * 4, 4, 0);
    }
    assert_eq!(list_close(this), S_OK);
    assert_eq!(list_close(this), S_OK);
    assert_eq!(rec.handed.load(Acquire), 4);
    drain(&rec, None);
    let backs = submitted(&[this]);
    assert!(!rec.back().is_null());
    assert_eq!(&backs[..], &[rec.back()]);
    assert_eq!(rec.handed.load(Acquire), 4);
    let (taken, order) = list::detach(&backs);
    assert_eq!(order, [0]);
    assert_eq!(taken.len(), 1);

    // Once sent, keep all backing storage alive even if a completion check
    // fails. In that case only the isolated test process may reclaim it.
    let before = queue_state(host, GRAPHICS);
    let flight = std::mem::ManuallyDrop::new((taken, upload, readback, source, stage));
    host.execute(&[flight.0[0].host()]);
    let after = queue_state(host, GRAPHICS);
    assert!(after.signalled > before.signalled && after.completed >= after.signalled);
    assert_ne!(after.completed, u64::MAX);
    // SAFETY: query the same live device before accessing any mapped output.
    unsafe { host.device.GetDeviceRemovedReason() }.unwrap();
    let (taken, upload, readback, _source, stage) = std::mem::ManuallyDrop::into_inner(flight);
    taken[0].host().release();
    // SAFETY: the whole range has completed. Copy it out and unmap before
    // comparing so that a mismatching byte cannot leave the mapping open.
    let snapshot = unsafe {
        upload.Unmap(0, None);
        let mut mapped = std::ptr::null_mut();
        readback.Map(0, None, Some(&mut mapped)).unwrap();
        let words = (!mapped.is_null()).then(|| mapped.cast::<[u32; N]>().read_unaligned());
        readback.Unmap(0, Some(&D3D12_RANGE::default()));
        words.expect("mapped readback address")
    };
    assert_eq!(snapshot, expected);
    expected[1] = expected[77];
    expected[77] = expected[154];
    expected[154] = expected[231];
    assert_eq!(stage.as_slice(), &expected[..]);
    println!("GTX 1070 thin: 3 chunks + CLOSE, {BYTES} bytes including guards, CPU tail applied once");
}
