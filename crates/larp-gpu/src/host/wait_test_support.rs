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
