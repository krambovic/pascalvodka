use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use super::*;

pub(crate) struct QueueGate(ID3D12Fence, Sender<()>);

impl QueueGate {
    pub(crate) fn new(host: &Host, queue: usize, timeout: Duration) -> Self {
        Self::on_queue(host, &host.queues[queue], timeout)
    }

    fn on_queue(host: &Host, queue: &ID3D12CommandQueue, timeout: Duration) -> Self {
        let fence: ID3D12Fence =
            unsafe { host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.unwrap();
        unsafe { queue.Wait(&fence, 1) }.unwrap();
        let (cancel, stopped) = channel();
        let watchdog_fence = fence.clone();
        // Keep a synchronous submission from hanging the suite if it
        // incorrectly waits for this queue before the test can resume it.
        std::thread::spawn(move || {
            if stopped.recv_timeout(timeout).is_err() {
                let _ = unsafe { watchdog_fence.Signal(1) };
            }
        });
        Self(fence, cancel)
    }

    pub(crate) fn is_closed(&self) -> bool {
        unsafe { self.0.GetCompletedValue() == 0 }
    }
}

impl Drop for QueueGate {
    fn drop(&mut self) {
        let result = unsafe { self.0.Signal(1) };
        let _ = self.1.send(());
        if !std::thread::panicking() {
            result.expect("release the host queue gate");
        }
    }
}

#[derive(Debug)]
pub(crate) struct QueueState {
    pub signalled: u64,
    pub completed: u64,
    pub waited_for_other: u64,
}

pub(crate) fn queue_state(host: &Host, queue: usize) -> QueueState {
    QueueState {
        signalled: host.signalled[queue].load(Ordering::Acquire),
        completed: unsafe { host.fences[queue].GetCompletedValue() },
        waited_for_other: host.waited.lock().unwrap_or_else(|e| e.into_inner())[queue],
    }
}

/// Exercise the late, non-owned graphics path without creating a swap chain.
/// The caller owns the list and keeps it alive until the relay has landed it.
pub(crate) fn submit_mip_batch(host: &Host, list: &HostList) {
    assert!(late());
    late_threads();
    let before = host.sends_at.load(Ordering::Acquire);
    let (submitted, sent) = host.submit(&[list], true, false, crate::queues::GRAPHICS, [0; 2], true, None).unwrap();
    let mark = host.sends_at.load(Ordering::Acquire);
    assert!(mark > before && mark <= sent.fence);
    line().push_submission(sent, Vec::new(), Vec::new());
    RELAY_MOVED.notify_one();
    LINE_MOVED.notify_one();
    drop(submitted);
    settle_now(WHY_SYNC);
    assert!(queue_state(host, crate::queues::GRAPHICS).completed >= mark);
}

pub(crate) fn adapter_name(host: &Host) -> String {
    let adapter = host
        .adapter
        .as_ref()
        .expect("identify the test's D3D12 adapter");
    let description = unsafe { adapter.GetDesc1() }.expect("describe the test's D3D12 adapter");
    String::from_utf16_lossy(&description.Description)
        .trim_end_matches('\0')
        .to_owned()
}

#[test]
#[ignore = "requires D3D12 graphics and compute queues"]
fn compare_fallback_lists_match_their_queue() {
    let host = host().unwrap();
    for q in [crate::queues::COMPUTE, crate::queues::GRAPHICS] {
        let (allocator, list) = host.pair_for(q).unwrap();
        let queue = &host.queues[q];
        // SAFETY: fresh pair retained until the queue signals completion.
        unsafe {
            assert_eq!(list.GetType(), queue.GetDesc().Type);
            let fence: ID3D12Fence = host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            for n in 1..=3 {
                allocator.Reset().unwrap();
                list.Reset(&allocator, None).unwrap();
                list.Close().unwrap();
                queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
                queue.Signal(&fence, n).unwrap();
                wait_for_marker(&fence, n);
                assert_eq!(fence.GetCompletedValue(), n);
            }
        }
    }
}

#[test]
#[ignore = "requires a GTX 1070 with async compute and in-flight fetch"]
fn compare_lanes_keep_separate_tickets_and_payloads() {
    let host = host().unwrap();
    let work = host.make_card_work().unwrap();
    assert!(work.compute.is_some());
    let gate = QueueGate::new(host, crate::queues::GRAPHICS, Duration::from_secs(5));
    let mut pending = Vec::new();
    // SAFETY: retain both submissions and their buffers until completion.
    // The test owns this CardWork and uses a single ticket on each lane.
    unsafe {
        for q in [crate::queues::GRAPHICS, crate::queues::COMPUTE] {
            let lane = work.lane(q);
            let f = lane.inflight.as_ref().unwrap();
            let (src, data) = host.upload_buffer(Pool::Upload, 65536).unwrap();
            data.write_bytes(0x31 + q as u8, 65536);
            (lane.differs.1 as *mut u32).write_volatile(1);
            let (a, l) = host.pair_for(q).unwrap();
            a.Reset().unwrap();
            l.Reset(&a, &f.pso).unwrap();
            l.SetComputeRootSignature(&f.root);
            let constants = [0u32, 0, 65536, 1, 0, 0, f.fetched.2, 1];
            l.SetComputeRoot32BitConstants(0, 8, constants.as_ptr().cast(), 0);
            l.SetComputeRootShaderResourceView(1, src.GetGPUVirtualAddress());
            l.SetComputeRootUnorderedAccessView(2, lane.differs.0.GetGPUVirtualAddress());
            l.SetComputeRootUnorderedAccessView(3, f.table.0.GetGPUVirtualAddress());
            l.SetComputeRootUnorderedAccessView(4, f.fetched.0.GetGPUVirtualAddress());
            l.Dispatch(1, 1, 1);
            l.Close().unwrap();
            let fence: ID3D12Fence = host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            host.queues[q].ExecuteCommandLists(&[Some(l.cast().unwrap())]);
            host.queues[q].Signal(&fence, 1).unwrap();
            pending.push((fence, a, l, src, q));
        }
        wait_for_marker(&pending[1].0, 1);
        let independent = gate.is_closed();
        drop(gate);
        wait_for_marker(&pending[0].0, 1);
        assert!(independent);
        for (fence, _, _, _, q) in &pending {
            assert_eq!(fence.GetCompletedValue(), 1);
            let f = work.lane(*q).inflight.as_ref().unwrap();
            assert_eq!((f.table.1 as *const [u32; 2]).read_volatile(), [1, 0]);
            let data = std::slice::from_raw_parts(f.fetched.1 as *const u8, 65536);
            assert!(data.iter().all(|&b| b == 0x31 + *q as u8));
        }
    }
}

#[test]
#[ignore = "requires isolated D3D12 graphics and compute queues"]
fn delayed_queues_wait_for_their_own_event_or_poll_target() {
    let host = host().expect("a D3D12 device");
    println!("D3D12 adapter: {}", adapter_name(host));
    std::thread::scope(|scope| {
        for queue in [crate::queues::GRAPHICS, crate::queues::COMPUTE] {
            scope.spawn(move || {
                // SAFETY: this test owns a separate monotonically increasing fence per queue.
                let fence: ID3D12Fence = unsafe { host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.unwrap();
                for target in 1..=6 {
                    let gate = QueueGate::new(host, queue, Duration::from_secs(5));
                    unsafe { host.queues[queue].Signal(&fence, target) }.unwrap();
                    assert_eq!(unsafe { fence.GetCompletedValue() }, target - 1);
                    let release = std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(15));
                        assert!(gate.is_closed());
                        drop(gate);
                    });
                    if target % 3 == 0 {
                        wait_fence(&fence, target, None, "test fallback");
                    } else {
                        wait_residency(&fence, target);
                    }
                    assert_eq!(unsafe { fence.GetCompletedValue() }, target);
                    release.join().unwrap();
                }
            });
        }
    });
}

#[test]
fn failed_mip_close_replaces_only_the_unsubmitted_pair_on_the_next_read() {
    use std::cell::RefCell;

    struct Part<'a>(&'static str, &'a RefCell<Vec<&'static str>>);
    impl Drop for Part<'_> {
        fn drop(&mut self) {
            self.1.borrow_mut().push(self.0);
        }
    }

    let drops = RefCell::new(Vec::new());
    let make = |a, l| Some((Part(a, &drops), Part(l, &drops)));
    let mut pair = make("allocator A", "list A");
    let reset = record_mip_pair(&mut pair, || panic!(), |_, _| Err("reset"), |_| panic!());
    assert_eq!(reset.unwrap().err(), Some("reset"));
    let cast = record_mip_pair(&mut pair, || panic!(), |_, _| Ok(()), |_| Ok(()))
        .unwrap()
        .and_then(|_| Err::<(), _>("cast"));
    assert_eq!(cast, Err("cast"));
    assert!(drops.borrow().is_empty());

    let closed = record_mip_pair(&mut pair, || panic!(), |_, list| {
        assert_eq!(list.0, "list A");
        Ok(())
    }, |_| Err("close"));
    assert_eq!(closed.unwrap().err(), Some("close"));
    assert_eq!(drops.borrow().as_slice(), ["list A", "allocator A"]);
    assert!(pair.is_none());
    assert!(record_mip_pair::<_, _, ()>(&mut pair, || None, |_, _| panic!(), |_| panic!()).is_none());

    let mut made = 0;
    for _ in 0..2 {
        let next = record_mip_pair(&mut pair, || {
            made += 1;
            make("allocator B", "list B")
        }, |_, _| Ok(()), |_| Ok::<_, ()>(()));
        assert_eq!(next.unwrap().unwrap().0, "list B");
    }
    assert_eq!(made, 1);
    assert_eq!(drops.borrow().as_slice(), ["list A", "allocator A"]);
}

#[test]
fn readback_faults_stop_before_wait_or_publication() {
    let injected = || Err(windows::core::Error::new(windows::Win32::Foundation::E_FAIL, "injected"));
    let result = finish_mip_readback(7, injected(), || panic!("registered after signal failure"), || panic!());
    assert_eq!(result.unwrap_err().0, "fence signal");
    let result = finish_mip_readback(7, Ok(()), injected, || panic!("waited on an unregistered event"));
    assert_eq!(result.unwrap_err().0, "event registration");
    for completed in [0, 6, 7, 8, u64::MAX] {
        let result = finish_mip_readback(7, Ok(()), || Ok(()), || completed);
        match completed {
            u64::MAX => assert_eq!(result.unwrap_err().1.code(), DXGI_ERROR_DEVICE_REMOVED),
            0..=6 => assert_eq!(result.unwrap_err().0, "completion"),
            _ => result.unwrap(),
        }
    }
}

#[test]
#[ignore = "requires a D3D12 device and synthetic texture readback"]
fn mip_readback_matches_upload_across_reused_lists() {
    let host = host().expect("a D3D12 device");
    println!("D3D12 adapter: {}", adapter_name(host));
    for (width, height, slices) in [(63u32, 7u32, 3u16), (64, 5, 2), (1, 1, 1), (257, 17, 2)] {
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: width.into(),
            Height: height,
            DepthOrArraySize: slices,
            MipLevels: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        let texture = crate::dlssfg::texture(&desc, D3D12_RESOURCE_STATE_COPY_DEST).unwrap();
        let mut parts = Vec::new();
        let mut total = 0u64;
        let mut expected = Vec::new();
        let row_bytes = width * 4;
        for sub in 0..u32::from(slices) {
            let mut fp = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
            let mut size = 0;
            total = total.next_multiple_of(512);
            // SAFETY: a single valid subresource with one output footprint.
            unsafe {
                host.device.GetCopyableFootprints(&desc, sub, 1, total, Some(&mut fp), None, None, Some(&mut size));
            }
            assert_ne!(size, u64::MAX);
            total += size;
            parts.push((sub, fp));
        }
        let (upload, ptr) = host.upload_buffer(Pool::Upload, total).unwrap();
        let (allocator, list) = host.own_pair().unwrap();
        // SAFETY: all footprints come from the device. Both resources and
        // the list stay alive until the upload fence signals.
        unsafe {
            list.Reset(&allocator, None).unwrap();
            for &(sub, fp) in &parts {
                for y in 0..height {
                    let offset = fp.Offset as usize + (y * fp.Footprint.RowPitch) as usize;
                    for x in 0..row_bytes {
                        let byte = ((sub * 37 + y * 13 + x) % 251) as u8;
                        ptr.add(offset + x as usize).write(byte);
                        expected.push(byte);
                    }
                }
                let src = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&upload),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: fp },
                };
                let dst = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&texture),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: sub },
                };
                list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            }
            list.ResourceBarrier(&[transition(&texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            list.Close().unwrap();
            let fence: ID3D12Fence = host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            host.run_own(&list, &fence, 1).unwrap();
            wait_for_marker(&fence, 1);
        }
        for _ in 0..3 {
            let got = host.read_now(&texture, &parts, total, height, row_bytes).unwrap();
            assert_eq!(got.len(), expected.len());
            assert!(got.as_ref() == expected, "mismatch for {width} x {height} x {slices}");
        }
        println!("{width} x {height} x {slices}: {total} mapped, {} packed", expected.len());
    }
}

#[test]
#[ignore = "requires a D3D12 adapter with graphics and copy queues"]
fn sparse_unmap_waits_for_pending_copies() {
    let host = host().expect("a D3D12 device with enhanced barriers");
    println!("D3D12 adapter: {}", adapter_name(host));
    let _submission = host.submitted.lock().unwrap();
    let gate = QueueGate::on_queue(host, &host.copy_queue, Duration::from_secs(5));
    let progress: ID3D12Fence =
        unsafe { host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.unwrap();

    // Publish the queued gate through the same fence as an outstanding upload.
    COPIES_UNSIGNALLED.store(true, Ordering::Relaxed);
    host.signal_copies();
    let pending = host.copy_sent.load(Ordering::Acquire);

    let ordered = host.tiles_after_copies();
    host.tiles_send(false, |graphics| {
        let waited = host.copy_waited.lock().unwrap()[crate::queues::GRAPHICS];
        assert_eq!(waited == pending, ordered, "new mapping copy policy");
        unsafe { graphics.Signal(&progress, 1) }.unwrap()
    });
    if !ordered {
        wait_for_marker(&progress, 1);
    }
    assert!(gate.is_closed(), "the copy gate timed out before the unmap");

    host.tiles_send(true, |graphics| {
        assert_eq!(
            host.copy_waited.lock().unwrap()[crate::queues::GRAPHICS],
            pending,
            "the unmap reached the graphics queue before the copy wait"
        );
        unsafe { graphics.Signal(&progress, 2) }.unwrap();
    });
    assert!(unsafe { host.copy_fence.GetCompletedValue() } < pending);
    assert_eq!(unsafe { progress.GetCompletedValue() }, if ordered { 0 } else { 1 });

    drop(gate);
    wait_for_marker(&progress, 2);
    assert!(unsafe { host.copy_fence.GetCompletedValue() } >= pending);
}

pub(crate) fn wait_for_marker(fence: &ID3D12Fence, value: u64) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let completed = unsafe { fence.GetCompletedValue() };
        assert_ne!(
            completed,
            u64::MAX,
            "device removed waiting for marker {value}"
        );
        if completed >= value {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for marker {value}"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Run in an isolated process twice (LARP_SPLIT_COMPARE=0 and 1). The
/// synthetic writes replace title commands, not the compare or the relay.
#[test]
#[ignore = "requires an isolated GTX 1070 with async compute and in-flight fetch"]
fn compare_mixed_queue_landing() {
    run_compare_landing(false);
}

#[test]
#[ignore = "requires an isolated GTX 1070 with async compute"]
fn compare_without_readback_rings_releases_copies() {
    run_compare_landing(true);
}

fn run_compare_landing(without_rings: bool) {
    use crate::queues::{COMPUTE, GRAPHICS};
    use crate::shadow::{self, Shadow};
    use std::sync::Arc;

    const PIECE: usize = 64 << 10;
    const PRESSURE: usize = 257;

    struct Guest {
        storage: Vec<u8>,
        offset: usize,
        copy: Arc<Shadow>,
        lists: Vec<HostList>,
    }

    impl Guest {
        fn new(pieces: usize) -> Self {
            let size = pieces * PIECE;
            // Cut exactly at the compare's piece boundaries. Keep the allocation
            // stable and never inspect its bytes until the relay has settled.
            let mut storage = vec![0u8; size + PIECE - 1];
            let base = storage.as_mut_ptr() as usize;
            let at = base.next_multiple_of(PIECE);
            shadow::register(at, at as u64, size as u64);
            let copy = shadow::find(at as u64, size as u64).expect("a synthetic mirror");
            let guest = Self { storage, offset: at - base, copy, lists: Vec::new() };
            assert!(guest.copy.carded(), "requires room for the card mirror");
            assert_eq!(guest.copy.span(), (at as u64, size as u64));
            assert_eq!(guest.copy.update(at, size), size);
            guest
        }

        fn send(&mut self, host: &Host, queue: usize, pieces: usize, tag: u32) -> u64 {
            let (start, size) = self.copy.span();
            assert!(pieces > 0 && pieces * PIECE <= size as usize);
            let list = host.new_list_for(queue == COMPUTE).unwrap();
            let (upload, data) = list.upload(host, (pieces * 4) as u64).unwrap();
            list.note_gpu_work();
            // SAFETY: the aligned upload has one word per piece. The destination
            // and upload are retained with the fixture until landing, and the
            // compare reads the buffer only after the copy-to-SRV transition.
            unsafe {
                for i in 0..pieces {
                    data.cast::<u32>().add(i).write(tag + i as u32);
                    list.list.CopyBufferRegion(
                        &self.copy.buffer, (i * PIECE) as u64, &upload, (i * 4) as u64, 4,
                    );
                }
                list.list.ResourceBarrier(&[transition(
                    &self.copy.buffer,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                )]);
            }
            self.copy.gpu_writes(&list, start, (pieces * PIECE) as u64);
            list.close();
            self.lists.push(list);
            // Use the host-owned list path (as in execute_own), but on either
            // queue. The real submitter computes cross-queue waits, allocates
            // the compare plan and signals the queue's production fence.
            let (submitted, sent) = host
                .submit(&[self.lists.last().unwrap()], true, true, queue, [0; 2], false, None)
                .unwrap();
            let fence = sent.fence;
            line().push_submission(sent, Vec::new(), Vec::new());
            RELAY_MOVED.notify_one();
            drop(submitted);
            fence
        }

        fn check(&self, pieces: usize, tag: u32) {
            assert!(!self.copy.writes_pending(), "landed range still held");
            let bytes = &self.storage[self.offset..][..pieces * PIECE];
            for (i, chunk) in bytes.chunks_exact(PIECE).enumerate() {
                assert_eq!(&chunk[..4], &(tag + i as u32).to_le_bytes(), "piece {i}");
                assert!(chunk[4..].iter().all(|&b| b == 0), "unexpected store in piece {i}");
            }
        }
    }

    impl Drop for Guest {
        fn drop(&mut self) {
            // Also drain on assertion failure before freeing any GPU resources
            // or memory the landing thread can still write.
            settle_now(WHY_SYNC);
            let at = self.storage.as_ptr() as usize + self.offset;
            shadow::unregister(at, at as u64);
        }
    }

    fn stats() -> [u64; 4] {
        INFLIGHT_STATS.each_ref().map(|n| n.load(Ordering::Relaxed))
    }

    fn check_landing(before: [u64; 4], expected: [u64; 4], next: u32) {
        settle_now(WHY_SYNC);
        let after = stats();
        let delta: [u64; 4] = std::array::from_fn(|i| after[i] - before[i]);
        assert_eq!(delta, expected);
        let work = CARD_WORK.lock().unwrap();
        let work = work.as_ref().unwrap();
        assert_eq!((work.out, work.taken), (0, 0));
        let lane = work.lane(COMPUTE).inflight.as_ref().unwrap();
        // SAFETY: no flight can still be writing this mapped counter.
        assert_eq!(unsafe { (lane.table.1 as *const u32).read_volatile() }, next);
        assert_eq!(lane.landed, next);
    }

    let _guard = crate::queue::QUEUE_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let host = host().unwrap();
    assert!(late() && crate::queues::async_compute() && host.pascal_1070());
    let split = std::env::var("LARP_SPLIT_COMPARE").as_deref() != Ok("0");
    println!("D3D12 adapter: {}, split={split}", adapter_name(host));
    late_threads();
    if without_rings {
        // Model the state after the optional base allocation has failed,
        // without applying memory pressure. No plan is live during the swap.
        struct Rings(Option<CardInflight>, Option<CompareLane>);
        impl Drop for Rings {
            fn drop(&mut self) {
                settle_now(WHY_SYNC);
                let mut work = CARD_WORK.lock().unwrap_or_else(|e| e.into_inner());
                let work = work.as_mut().unwrap();
                work.graphics.inflight = self.0.take();
                work.compute = self.1.take();
            }
        }

        assert!(host.card_ready());
        let _rings = {
            let mut work = CARD_WORK.lock().unwrap();
            let work = work.as_mut().unwrap();
            assert_eq!(work.out, 0);
            assert!(work.graphics.inflight.is_some());
            assert_eq!(work.compute.is_some(), split);
            Rings(work.graphics.inflight.take(), work.compute.take())
        };
        let mut guest = Guest::new(16);
        let weak = Arc::downgrade(&guest.copy);
        let at = guest.copy.span().0 as usize;
        let before = stats();
        guest.send(host, GRAPHICS, 1, 0x71);
        settle_now(WHY_SYNC);
        guest.check(1, 0x71);

        // Let compute finish, but delay the relay's graphics readback. A
        // completed submit fence alone must not release the flight's range.
        let gate = QueueGate::new(host, GRAPHICS, Duration::from_secs(8));
        let first = guest.send(host, COMPUTE, 1, 0x72);
        wait_for_marker(&host.fences[COMPUTE], first);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let mark = RELAY_FETCH.lock().unwrap();
            if mark.as_ref().is_some_and(|m| m.value == 2) {
                break;
            }
            drop(mark);
            assert!(std::time::Instant::now() < deadline, "fallback fetch not published");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(line().settling);
        assert!(guest.copy.writes_pending());
        assert!(flights_write(at, at + PIECE));

        // This later write must queue behind that exact fetch, not race it.
        let second = guest.send(host, COMPUTE, 1, 0x73);
        assert!(queue_state(host, COMPUTE).completed < second);
        assert_eq!(RELAY_FETCH.lock().unwrap().as_ref().unwrap().told, 2);
        assert!(gate.is_closed(), "watchdog released the fallback fetch");
        drop(gate);
        settle_now(WHY_SYNC);
        guest.check(1, 0x73);
        assert!(!flights_write(at, at + PIECE));
        let after = stats();
        let delta: [u64; 4] = std::array::from_fn(|i| after[i] - before[i]);
        assert_eq!(delta, [0, 0, 0, 3]);
        {
            let work = CARD_WORK.lock().unwrap();
            let work = work.as_ref().unwrap();
            assert_eq!((work.out, work.taken), (0, 0));
            assert!(work.brought.is_empty(), "a fetch with no ring must not pin old copies");
        }
        drop(guest);
        assert!(weak.upgrade().is_none(), "fallback retained a retired shadow");
        println!("no rings: 3 fetches, delayed publication, subsequent compute wait, shadow released");
        return;
    }

    let mut graphics = Guest::new(16);
    let mut compute = Guest::new(PRESSURE);
    // Warm up both hash buffers before gating graphics. A first-use upload
    // has to go through graphics even when the compares are independent.
    graphics.send(host, GRAPHICS, 1, 0x11);
    settle_now(WHY_SYNC);
    compute.send(host, COMPUTE, 1, 0x22);
    settle_now(WHY_SYNC);
    graphics.check(1, 0x11);
    compute.check(1, 0x22);
    {
        let work = CARD_WORK.lock().unwrap();
        let work = work.as_ref().unwrap();
        assert_eq!(work.compute.is_some(), split);
        let lane = work.lane(COMPUTE).inflight.as_ref().unwrap();
        assert_eq!(lane.fetched.2, if split { 256 } else { 1024 });
    }

    let before = stats();
    let gate = QueueGate::new(host, GRAPHICS, Duration::from_secs(8));
    let g = graphics.send(host, GRAPHICS, 1, 0x33);
    let c = compute.send(host, COMPUTE, 1, 0x44);
    if split {
        wait_for_marker(&host.fences[COMPUTE], c);
        assert!(queue_state(host, COMPUTE).waited_for_other < g);
    } else {
        let state = queue_state(host, COMPUTE);
        assert!(state.waited_for_other >= g && state.completed < c, "{state:?}");
    }
    // A second compute submission writes the graphics copy itself. It must
    // wait even with split lanes. Neither earlier range may be released yet.
    let shared = graphics.send(host, COMPUTE, 1, 0x55);
    let state = queue_state(host, COMPUTE);
    assert!(state.waited_for_other >= g && state.completed < shared, "{state:?}");
    assert!(graphics.copy.writes_pending() && compute.copy.writes_pending());
    assert_eq!(line().lists, 3);
    assert!(gate.is_closed(), "watchdog released graphics early");
    drop(gate);
    check_landing(before, [3, 3 * PIECE as u64, 0, 0], if split { 3 } else { 5 });
    graphics.check(1, 0x55);
    compute.check(1, 0x44);

    // Land only the first of two writers to one range. The second keeps
    // both the range and its compare result reserved. A third, unrelated
    // submission reuses a list, but must not reuse the pending result word.
    let before = stats();
    let graphics_gate = QueueGate::new(host, GRAPHICS, Duration::from_secs(8));
    let compute_gate = QueueGate::new(host, COMPUTE, Duration::from_secs(8));
    let g = graphics.send(host, GRAPHICS, 1, 0x61);
    let c = graphics.send(host, COMPUTE, 1, 0x62);
    assert!(queue_state(host, COMPUTE).waited_for_other >= g);
    assert!(graphics_gate.is_closed());
    drop(graphics_gate);
    relay_wait(WHY_SYNC, |l| l.lists <= 1 && !l.settling);
    assert!(compute_gate.is_closed());
    assert_eq!(line().lists, 1);
    let at = graphics.copy.span().0 as usize;
    assert!(graphics.copy.writes_pending() && flights_write(at, at + PIECE));
    assert!(flights_write_only(&graphics.copy, at, at + PIECE));
    {
        let work = CARD_WORK.lock().unwrap();
        let work = work.as_ref().unwrap();
        assert_eq!((work.out, work.taken), (1, 2));
    }
    let next = compute.send(host, GRAPHICS, 1, 0x63);
    if split {
        wait_for_marker(&host.fences[GRAPHICS], next);
        assert!(queue_state(host, GRAPHICS).waited_for_other < c);
    } else {
        let state = queue_state(host, GRAPHICS);
        assert!(state.waited_for_other >= c && state.completed < next, "{state:?}");
    }
    {
        let work = CARD_WORK.lock().unwrap();
        let work = work.as_ref().unwrap();
        assert_eq!((work.out, work.taken), (2, 3));
    }
    assert!(compute_gate.is_closed());
    drop(compute_gate);
    check_landing(before, [3, 3 * PIECE as u64, 0, 0], if split { 4 } else { 8 });
    graphics.check(1, 0x62);
    compute.check(1, 0x63);
    assert!(!flights_write(at, at + PIECE));
    println!("partial landing: pending result and shared range held through list reuse");

    {
        let mut work = CARD_WORK.lock().unwrap();
        let work = work.as_mut().unwrap();
        assert_eq!(work.out, 0);
        assert_eq!(work.graphics.inflight.as_ref().unwrap().landed, if split { 4 } else { 8 });
        let lane = work.lane_mut(COMPUTE).inflight.as_mut().unwrap();
        // SAFETY: isolated, idle queue. Seed the real GPU counter and matching
        // CPU floor together. The middle ticket aliases INFLIGHT_NONE.
        lane.landed = u32::MAX - 1;
        unsafe { (lane.table.1 as *mut u32).write_volatile(lane.landed) };
    }
    let before = stats();
    compute.send(host, COMPUTE, 3, 0x100);
    check_landing(before, [0, 0, 0, 1], 1);
    compute.check(3, 0x100);

    let before = stats();
    compute.send(host, COMPUTE, PRESSURE, 0x200);
    let pressure = if split { [0, 0, 1, 1] } else { [PRESSURE as u64, (PRESSURE * PIECE) as u64, 0, 0] };
    check_landing(before, pressure, 1 + PRESSURE as u32);
    compute.check(PRESSURE, 0x200);

    // Reuse a slot after the fallback. The compute submitter must have
    // observed the graphics fetch's publication before reusing the copy.
    let before = stats();
    compute.send(host, COMPUTE, 1, 0x400);
    check_landing(before, [1, PIECE as u64, 0, 0], 2 + PRESSURE as u32);
    compute.check(1, 0x400);
    let fetch = RELAY_FETCH.lock().unwrap();
    let mark = fetch.as_ref().unwrap();
    assert_eq!(mark.value, if split { 2 } else { 1 });
    assert_eq!(mark.told, mark.value);
    println!("mixed landing: wrap, {PRESSURE} pieces, {} fallback fetches, slot reuse verified", mark.value);
}
