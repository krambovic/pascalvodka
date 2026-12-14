use super::*;
use crate::{barriers, copyback, hostmem::Pool, regions, shadow, wcheap};
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_CREATE_FACTORY_FLAGS, IDXGIAdapter1,
    IDXGIFactory4,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::Interface;

const SIZE: usize = 64 * 1024;
const TAIL: usize = SIZE - 4;
const HEADWORD: [u8; 4] = 0x1122_3344u32.to_le_bytes();
const TAILWORD: [u8; 4] = 0x5566_7788u32.to_le_bytes();

#[test]
fn incomplete_landings_publish_actual_bytes_and_allow_a_later_full_copy() {
    let mut guest = [0x11u8; 16];
    let start = guest.as_mut_ptr() as usize;
    created(start, guest.len(), true);
    let rb = at(start).unwrap();
    let alive = rb.lock_alive();
    let before = EVER[NOT_WRITTEN].load(Relaxed);
    let unmapped = std::cell::Cell::new(0);
    let unmap = || {
        assert_eq!(rb.seq.load(Relaxed) % 2, 1);
        unmapped.set(unmapped.get() + 1);
    };
    let full = [(0, guest.len())];
    let check = |guest: &[u8], seq, landed| {
        assert_eq!(rb.seq.load(Relaxed), seq);
        assert_eq!(rb.landed_sent.load(Relaxed), landed);
        let actual = *blake3::hash(guest).as_bytes();
        assert_eq!(rb.compare_seqlocked(|| Some(actual)), Compared::Equal(actual, seq));
    };

    // A successful subrange is a landing, but its gap is not in the mapping.
    land_mapped(
        &rb, 3, &[(2, 6)],
        |from, to| {
            guest[from..to].fill(0x22);
            true
        },
        || panic!("not the whole object"),
        unmap,
    );
    check(&guest, 2, 4);

    // A full-size request can still leave part of the old contents behind.
    land_mapped(
        &rb, 4, &full,
        |_, _| {
            guest[..4].fill(0x33);
            false
        },
        || panic!("a failed full-size write must not hash the mapping"),
        unmap,
    );
    check(&guest, 4, 4);

    // A failed range must not suppress a later, independently writable one.
    land_mapped(
        &rb, 5, &[(0, 4), (12, 16)],
        |from, to| {
            if from == 0 {
                return false;
            }
            guest[from..to].fill(0x44);
            true
        },
        || panic!("disjoint writes"),
        unmap,
    );
    assert_eq!(&guest[12..], &[0x44; 4]);
    check(&guest, 6, 4);
    assert!(EVER[NOT_WRITTEN].load(Relaxed) >= before + 2);

    let source = [0x55; 16];
    let mut direct = false;
    land_mapped(
        &rb, 6, &full,
        |_, _| {
            guest.copy_from_slice(&source);
            true
        },
        || {
            assert_eq!(unmapped.get(), 3);
            direct = true;
            *blake3::hash(&source).as_bytes()
        },
        unmap,
    );
    assert!(direct);
    assert_eq!(unmapped.get(), 4);
    check(&guest, 8, 7);
    #[cfg(feature = "diagnostics")]
    assert_eq!(rb.landings.load(Relaxed), 2);
    drop(alive);
    assert!(released(start));
}

/// The test holds the old landing open. Do not block on a regression
/// that waits for that landing while holding the global map's write lock.
fn wait_for_detach(old: &Arc<Readback>) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        if let Ok(map) = OBJECTS.try_read()
            && let Some(entry) = map.get(&old.start)
            && Arc::ptr_eq(&entry.object, old)
            && entry.retiring
        {
            return;
        }
        assert!(std::time::Instant::now() < deadline, "readback map stayed locked or lost its reservation");
        std::thread::yield_now();
    }
}

#[test]
fn release_waits_for_a_landing_without_holding_the_map() {
    let bytes = [0x55u8; 64];
    let start = bytes.as_ptr() as usize;
    let other = start + 32;
    created(start, 32, true);
    created(other, 32, true);
    let old = at(start).unwrap();
    std::thread::scope(|scope| {
        let landing = old.lock_alive();
        let releasing = scope.spawn(move || released(start));
        wait_for_detach(&old);
        assert!(at(start).is_none());
        assert!(at(other).is_some());
        assert!(released(other), "unrelated writers must also make progress");
        assert!(*landing);
        drop(landing);
        assert!(releasing.join().unwrap());
    });
    assert!(!*old.lock_alive());
    assert!(!released(start));
}

#[test]
fn replacement_waits_for_overlapping_writers_before_hashing_and_preserves_a_new_generation() {
    let mut bytes = [0x55u8; 64];
    let start = bytes.as_mut_ptr() as usize;
    created(start, 16, true);
    created(start + 16, 32, true);
    created(start + 48, 16, true);
    let first = at(start).unwrap();
    let second = at(start + 16).unwrap();
    let adjacent = at(start + 48).unwrap();
    std::thread::scope(|scope| {
        let landing = second.lock_alive();
        let replacing = scope.spawn(move || created(start, 48, true));
        wait_for_detach(&second);
        assert!(at(start + 16).is_none());
        assert!(of(start, 48).is_none(), "must not expose the new generation yet");
        // The outstanding landing's final bytes must be in the new baseline.
        bytes[16..48].fill(0x66);
        drop(landing);
        replacing.join().unwrap();
    });
    assert!(!*first.lock_alive());
    assert!(!*second.lock_alive());
    let new = of(start, 48).unwrap();
    let baseline = *blake3::hash(&bytes[..48]).as_bytes();
    assert_eq!(new.compare_seqlocked(|| Some(baseline)), Compared::Equal(baseline, 0));
    // A tardy participant finishing an old retirement cannot erase the new name.
    retire(&first);
    assert!(Arc::ptr_eq(&at(start).unwrap(), &new));
    assert!(Arc::ptr_eq(&at(start + 48).unwrap(), &adjacent));
    assert!(released(start));
    assert!(released(start + 48));
}

#[test]
fn replacement_rescans_for_a_writer_inserted_during_the_first_drain() {
    use std::sync::mpsc::{TryRecvError, sync_channel};
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

    // Keep this test's bytes alive even if the bounded wait fails. Each
    // simulated write is made under that generation's own landing lock.
    let bytes = Arc::new(Mutex::new([0x55u8; 80]));
    let start = bytes.lock().unwrap().as_mut_ptr() as usize;
    created(start + 16, 16, true);
    created(start + 64, 16, true);
    let first = at(start + 16).unwrap();
    let adjacent = at(start + 64).unwrap();
    let first_landing = first.lock_alive();
    let keep = bytes.clone();
    let (done, completion) = sync_channel(1);
    let worker = std::thread::spawn(move || {
        created(start, 64, true);
        drop(keep);
        let _ = done.send(());
    });

    // The first drain holds [16, 32), not the registry. Introduce a new
    // writer in the replacement's free suffix after its initial scan.
    wait_for_detach(&first);
    assert!(at(start).is_none());
    assert_eq!(completion.try_recv(), Err(TryRecvError::Empty));
    // Bound insertion too: a regression reserving the entire replacement
    // before waiting could otherwise block on the first landing forever.
    let keep = bytes.clone();
    let (inserted, insertion) = sync_channel(1);
    let inserting = std::thread::spawn(move || {
        created(start + 40, 16, true);
        drop(keep);
        let _ = inserted.send(());
    });
    insertion.recv_timeout(LIMIT).expect("free suffix stayed blocked");
    inserting.join().unwrap();
    let second = at(start + 40).unwrap();
    let second_landing = second.lock_alive();
    bytes.lock().unwrap()[16..32].fill(0x66);
    drop(first_landing);

    // A one-time snapshot of overlaps would miss this second drain.
    wait_for_detach(&second);
    assert!(at(start).is_none());
    assert!(at(start + 40).is_none());
    assert_eq!(completion.try_recv(), Err(TryRecvError::Empty));
    assert!(Arc::ptr_eq(&at(start + 64).unwrap(), &adjacent));
    bytes.lock().unwrap()[40..56].fill(0x77);
    drop(second_landing);
    completion.recv_timeout(LIMIT).expect("replacement did not finish");
    worker.join().unwrap();

    assert!(!*first.lock_alive());
    assert!(!*second.lock_alive());
    let live = of(start, 64).unwrap();
    let mut expected = [0x55u8; 64];
    expected[16..32].fill(0x66);
    expected[40..56].fill(0x77);
    let baseline = *blake3::hash(&expected).as_bytes();
    assert_eq!(live.compare_seqlocked(|| Some(baseline)), Compared::Equal(baseline, 0));
    assert!(Arc::ptr_eq(&at(start + 64).unwrap(), &adjacent));
    assert!(released(start));
    assert!(released(start + 64));
}

struct Guest(*mut [u8]);

impl Guest {
    fn new() -> Self {
        let guest = Self(Box::into_raw(vec![0; SIZE].into_boxed_slice()));
        // Model the coherent heap's reservation without marking the simulated
        // heap as permanently committed memory in the process-wide copier.
        regions::reserved(guest.address(), SIZE, 0x2000, 0x183, 0x22004, false);
        guest
    }

    fn pointer(&self) -> *mut u8 {
        self.0.cast()
    }

    fn address(&self) -> usize {
        self.pointer() as usize
    }

    fn fill(&mut self, range: std::ops::Range<usize>, value: u8) {
        assert!(range.start <= range.end && range.end <= SIZE);
        // SAFETY: this fixture owns SIZE bytes and all guest access is
        // performed on this thread through the original pointer.
        unsafe {
            self.pointer()
                .add(range.start)
                .write_bytes(value, range.len())
        };
    }

    fn create(&self) -> Arc<Shadow> {
        let address = self.address();
        wcheap::creating(0x80, 0x10, true, false);
        shadow::register(1, address as u64, SIZE as u64);
        wcheap::create_ended(true);
        let shadow =
            shadow::find(address as u64, SIZE as u64).expect("GPU copy of the guest object");
        assert!(
            shadow.readback().is_some(),
            "guest buffer must be a readback object"
        );
        shadow
    }

    fn release(&self) {
        wcheap::released(self.address(), 2);
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        self.release();
        // SAFETY: self owns the original Box allocation until drop.
        drop(unsafe { Box::from_raw(self.0) });
    }
}

fn adapter_and_queue(host: &Host) -> ID3D12CommandQueue {
    // SAFETY: plain queries and creation on the live D3D12 device.
    unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
        let adapter: IDXGIAdapter1 = factory
            .EnumAdapterByLuid(host.device.GetAdapterLuid())
            .unwrap();
        let desc = adapter.GetDesc1().unwrap();
        assert_eq!(
            desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32,
            0,
            "the D3D12 adapter must be hardware"
        );
        let name = String::from_utf16_lossy(&desc.Description);
        eprintln!("D3D12 adapter: {}", name.trim_end_matches('\0'));
        host.device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                ..Default::default()
            })
            .unwrap()
    }
}

fn upload(host: &Host, bytes: &[u8]) -> ID3D12Resource {
    let (buffer, data) = host
        .upload_buffer(Pool::Upload, bytes.len() as u64)
        .expect("upload buffer");
    // SAFETY: the upload buffer is mapped and has bytes.len() bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
        buffer.Unmap(0, None);
    }
    buffer
}

fn gpu_finished(host: &Host, queue: &ID3D12CommandQueue, lists: &[Option<ID3D12CommandList>]) {
    // SAFETY: all lists are closed; the caller holds the lists and their
    // resources through the wait. The fence and event stay live for the wait.
    unsafe {
        let fence: ID3D12Fence = host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let event = CreateEventW(None, false, false, None).unwrap();
        queue.ExecuteCommandLists(lists);
        queue.Signal(&fence, 1).unwrap();
        fence.SetEventOnCompletion(1, event).unwrap();
        let result = WaitForSingleObject(event, 10_000);
        CloseHandle(event).unwrap();
        assert_eq!(result, WAIT_OBJECT_0, "GPU readback fence wait");
        assert_eq!(fence.GetCompletedValue(), 1);
        host.device.GetDeviceRemovedReason().unwrap();
    }
}

fn run_writes(
    host: &Host,
    queue: &ID3D12CommandQueue,
    shadow: &Arc<Shadow>,
    writes: &[&[(usize, usize)]],
    number: u64,
    after_gpu: impl FnOnce(),
) {
    // The test fixture initializes the GPU gap but declares only the
    // subsequent GPU writes as part of the production readback submission.
    let seed = upload(host, &[0x11; SIZE]);
    let init = host.new_list().unwrap();
    // SAFETY: the open list and both buffers are live and hold SIZE bytes.
    unsafe {
        init.list
            .CopyBufferRegion(&shadow.buffer, 0, &seed, 0, SIZE as u64)
    };
    init.close();
    gpu_finished(host, queue, &[Some(init.list.cast().unwrap())]);

    let mut payload = [0x42; SIZE];
    payload[..4].copy_from_slice(&HEADWORD);
    payload[TAIL..].copy_from_slice(&TAILWORD);
    let source = upload(host, &payload);
    let start = shadow.span().0;
    let lists: Vec<HostList> = writes
        .iter()
        .map(|ranges| {
            let list = host.new_list().unwrap();
            for &(offset, len) in *ranges {
                // SAFETY: the list is open, both buffers live through the
                // submission, and the ranges lie inside the buffers.
                unsafe {
                    list.list.CopyBufferRegion(
                        &shadow.buffer,
                        offset as u64,
                        &source,
                        offset as u64,
                        len as u64,
                    )
                };
                shadow.gpu_writes(&list, start + offset as u64, len as u64);
                barriers::wait(&list, barriers::Wait::CopyAfter);
            }
            list.close();
            list
        })
        .collect();
    let runs: Vec<_> = lists.iter().collect();
    let mut tail = None;
    copyback::behind(host, &runs, number, &mut Vec::new(), &mut tail);
    let mut commands: Vec<_> = lists.iter().map(|l| Some(l.list.cast().unwrap())).collect();
    tail.expect("readback commands").close(number, &mut commands);
    gpu_finished(host, queue, &commands);
    after_gpu();
    lists.last().unwrap().land_readbacks_for_test();
}

const COUNTERS: [usize; 6] = [COPY_BYTES, LANDED_BYTES, BUFFERS, COPIES, LANDED, GONE];

fn counts() -> [u64; 6] {
    COUNTERS.map(|i| EVER[i].load(Relaxed))
}

fn check(
    case: &str,
    ptr: *const u8,
    want: &[u8],
    before: [u64; 6],
    expected_delta: [u64; 6],
    errors: &mut Vec<String>,
) {
    // SAFETY: ptr is the original guest pointer, whose allocation still
    // holds SIZE bytes, and delivery has finished on this thread.
    let got = unsafe { std::slice::from_raw_parts(ptr, SIZE) };
    let mismatch = got.iter().zip(want).position(|(got, want)| got != want);
    let after = counts();
    let actual_delta: [u64; 6] = std::array::from_fn(|i| after[i] - before[i]);
    eprintln!(
        "{case}: COPY_BYTES={}, LANDED_BYTES={}, BUFFERS={}, COPIES={}, LANDED={}, GONE={}, first differing byte={:?}",
        actual_delta[0],
        actual_delta[1],
        actual_delta[2],
        actual_delta[3],
        actual_delta[4],
        actual_delta[5],
        mismatch.map(|i| (i, got[i], want[i])),
    );
    if mismatch.is_some() || actual_delta != expected_delta {
        errors.push(format!(
            "{case}: first differing byte {:?}; counters {:?}, expected {:?}",
            mismatch.map(|i| (i, got[i], want[i])),
            actual_delta,
            expected_delta
        ));
    }
}

#[cfg(feature = "diagnostics")]
fn compare_full_object(
    host: &Host,
    queue: &ID3D12CommandQueue,
    request: impl FnOnce(),
    ptr: *const u8,
    number: u64,
    equal: bool,
) {
    // SAFETY: the live guest object holds SIZE bytes and delivery happens on
    // this thread. Save its contents before recording the diagnostic work.
    let before = unsafe { std::slice::from_raw_parts(ptr, SIZE) }.to_vec();
    let counters = [
        VERIFY_COPIES,
        VERIFY_EQUAL,
        VERIFY_DIFFERENT,
        COPY_BYTES,
        LANDED_BYTES,
    ];
    let start = counters.map(|i| EVER[i].load(Relaxed));
    request();
    let list = host.new_list().unwrap();
    list.close();
    let mut tail = None;
    copyback::behind(host, &[&list], number, &mut Vec::new(), &mut tail);
    let mut commands = vec![Some(list.list.cast().unwrap())];
    tail.expect("full-object diagnostic compare")
        .close(number, &mut commands);
    gpu_finished(host, queue, &commands);
    list.land_readbacks_for_test();
    // SAFETY: as above, now after delivery, through the same guest pointer.
    assert_eq!(unsafe { std::slice::from_raw_parts(ptr, SIZE) }, before);
    let end = counters.map(|i| EVER[i].load(Relaxed));
    let delta: [u64; 5] = std::array::from_fn(|i| end[i] - start[i]);
    eprintln!(
        "full-object diagnostic compare: equal={}, different={}, COPY_BYTES={}, LANDED_BYTES={}",
        delta[1], delta[2], delta[3], delta[4]
    );
    assert_eq!(delta, [1, u64::from(equal), u64::from(!equal), 0, 0]);
}

#[test]
#[ignore = "requires a hardware D3D12 adapter with enhanced barriers"]
fn readback_write_ranges_on_hardware() {
    let host = crate::host::host().expect("LARP D3D12 host");
    let queue = adapter_and_queue(host);
    let mut guest = Guest::new();
    let ptr = guest.pointer().cast_const();
    let mut errors = Vec::new();
    let gap_expected = {
        let mut bytes = vec![0x7e; SIZE];
        bytes[..4].copy_from_slice(&HEADWORD);
        bytes[TAIL..].copy_from_slice(&TAILWORD);
        bytes
    };

    const HEAD: (usize, usize) = (0, 4);
    const LAST: (usize, usize) = (TAIL, 4);
    let same_list = &[&[LAST, HEAD][..]][..];
    let two_lists = &[&[HEAD][..], &[LAST][..]][..];
    let joined = &[&[(4, 8), (0, 8)][..], &[(12, 4)][..]][..];
    let mut joined_expected = vec![0x7e; SIZE];
    joined_expected[..16].fill(0x42);
    joined_expected[..4].copy_from_slice(&HEADWORD);

    for (i, (name, writes, wanted, cpu_range, bytes)) in [
        (
            "disjoint writes in one list",
            same_list,
            &gap_expected,
            4..TAIL,
            8,
        ),
        (
            "disjoint writes across two lists",
            two_lists,
            &gap_expected,
            4..TAIL,
            8,
        ),
        (
            "overlapping and adjacent writes",
            joined,
            &joined_expected,
            16..SIZE,
            16,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        guest.fill(0..SIZE, 0);
        let shadow = guest.create();
        let rb = shadow.readback().unwrap();
        let seq = rb.seq.load(Relaxed);
        let before = counts();
        let number = 2 * i as u64 + 1;
        run_writes(host, &queue, &shadow, writes, number, || {
            assert_eq!(rb.in_air.lock().unwrap().len(), 1);
            guest.fill(cpu_range, 0x7e)
        });
        check(
            name,
            ptr,
            wanted,
            before,
            [bytes, bytes, 1, 1, 1, 0],
            &mut errors,
        );
        assert!(rb.in_air.lock().unwrap().is_empty());
        assert_eq!(rb.sent.load(Relaxed), 1);
        assert_eq!(rb.seq.load(Relaxed), seq + 2);
        // SAFETY: delivery has ended and ptr still owns SIZE guest bytes.
        let landed = unsafe { std::slice::from_raw_parts(ptr, SIZE) };
        assert_eq!(
            *rb.hash.lock().unwrap(),
            Some(*blake3::hash(landed).as_bytes())
        );
        assert_eq!(rb.landed_sent.load(Relaxed), crate::frame::current() + 1);
        #[cfg(feature = "diagnostics")]
        if i < 2 {
            guest.fill(4..TAIL, 0x11);
            let equal = i == 0;
            if !equal {
                guest.fill(SIZE / 2..SIZE / 2 + 1, 0x7e);
            }
            compare_full_object(host, &queue, || locked(rb, true), ptr, number + 1, equal);
        }
        guest.release();
    }

    guest.fill(0..SIZE, 0);
    let old = guest.create();
    let old_rb = old.readback().unwrap();
    let before = counts();
    let seq = old_rb.seq.load(Relaxed);
    let mut new = None;
    run_writes(host, &queue, &old, same_list, 7, || {
        assert_eq!(old_rb.in_air.lock().unwrap().len(), 1);
        guest.release();
        guest.fill(0..SIZE, 0xa5);
        new = Some(guest.create());
    });
    let new = new.unwrap();
    let new_rb = new.readback().unwrap();
    assert_eq!(new_rb.start, old_rb.start);
    assert!(!Arc::ptr_eq(new_rb, old_rb));
    assert_eq!(new_rb.sent.load(Relaxed), 0);
    assert_eq!(new_rb.landed_sent.load(Relaxed), 0);
    assert!(old_rb.in_air.lock().unwrap().is_empty());
    assert_eq!(old_rb.sent.load(Relaxed), 1);
    assert_eq!(old_rb.landed_sent.load(Relaxed), 0);
    assert_eq!(old_rb.seq.load(Relaxed), seq);
    check(
        "delayed delivery after reuse of the same guest address",
        ptr,
        &[0xa5; SIZE],
        before,
        [8, 0, 1, 1, 0, 1],
        &mut errors,
    );
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[cfg(feature = "diagnostics")]
#[test]
#[ignore = "requires a hardware D3D12 adapter with enhanced barriers; run alone"]
fn grouped_writes_take_precedence_over_verification_on_hardware() {
    let host = crate::host::host().expect("LARP D3D12 host");
    let queue = adapter_and_queue(host);
    let mut guest = Guest::new();
    guest.fill(0..SIZE, 0x11); // Matches the card seed in run_writes.
    let ptr = guest.pointer().cast_const();
    let shadow = guest.create();
    let rb = shadow.readback().unwrap();
    let seq = rb.seq.load(Relaxed);
    let before = counts();
    let skipped = EVER[VERIFY_SKIPPED].load(Relaxed);
    let compares = EVER[VERIFY_COPIES].load(Relaxed);
    locked(rb, true);
    assert!(rb.verify.lock().unwrap().is_some());
    let frame = rb.verified.load(Relaxed) - 1;

    // Two lists, one overlapping prefix and a disjoint suffix. A queued
    // diagnostic read must not claim a second buffer or compare the old
    // hash with the bytes these lists are about to write.
    let writes: &[&[(usize, usize)]] = &[&[(0, 8)], &[(4, 8), (TAIL, 4)]];
    run_writes(host, &queue, &shadow, writes, 1, || {
        // The real fence has completed, but CPU delivery has not run.
        assert_eq!(rb.in_air.lock().unwrap().len(), 1);
        assert_eq!(rb.seq.load(Relaxed), seq);
        assert_eq!(rb.landed_sent.load(Relaxed), 0);
        assert!(rb.verify.lock().unwrap().is_none());
        assert_eq!(EVER[VERIFY_SKIPPED].load(Relaxed), skipped + 1);
        assert_eq!(EVER[VERIFY_COPIES].load(Relaxed), compares);
    });
    let mut expected = vec![0x11; SIZE];
    expected[..12].fill(0x42);
    expected[..4].copy_from_slice(&HEADWORD);
    expected[TAIL..].copy_from_slice(&TAILWORD);
    let mut errors = Vec::new();
    check("writer before verification", ptr, &expected, before, [16, 16, 1, 1, 1, 0], &mut errors);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    assert!(rb.in_air.lock().unwrap().is_empty());
    assert_eq!(rb.seq.load(Relaxed), seq + 2);

    // Advance only this object's diagnostic sample clock, not the global
    // frame. The first eligible read should now see the new data.
    super::check(rb, true, frame + 7);
    assert!(rb.verify.lock().unwrap().is_none());
    compare_full_object(host, &queue, || super::check(rb, true, frame + 8), ptr, 2, true);
    assert_eq!(rb.sent.load(Relaxed), 1);
    assert_eq!(rb.landings.load(Relaxed), 1);
    assert_eq!(rb.seq.load(Relaxed), seq + 2);
}

#[test]
#[ignore = "requires an isolated hardware D3D12 process with enhanced barriers"]
fn delayed_cpu_landings_keep_two_device_snapshots_on_hardware() {
    delayed_snapshots(&[0x00, 0xff]);
}

#[test]
#[ignore = "requires an isolated hardware D3D12 process with enhanced barriers"]
fn delayed_cpu_landings_keep_the_uncached_fifth_snapshot_on_hardware() {
    // Four busy cached resources, then one transient held by its Back.
    delayed_snapshots(&[0x00, 0xff, 0x5a, 0xa5, 0x33]);
}

fn delayed_snapshots(masks: &[u8]) {
    use std::mem::ManuallyDrop;
    use std::time::{Duration, Instant};

    assert!(matches!(masks.len(), 2 | 5));
    let host = crate::host::host().expect("LARP D3D12 host");
    let queue = adapter_and_queue(host);
    // SAFETY: this fixture is the only user of the queue and fence.
    let fence: ID3D12Fence = unsafe { host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.unwrap();
    assert!(objects().is_empty(), "run this fixture in a separate process");
    let mut guest = Guest::new();
    let mut payload = vec![0x5a; SIZE];
    guest.fill(0..SIZE, payload[0]);
    let ptr = guest.pointer().cast_const();
    let shadow = guest.create();
    let rb = shadow.readback().unwrap();
    let seq = rb.seq.load(Relaxed);
    let before = counts();
    // Private queue completion must not advance the host's retirement
    // watermark: all CPU landings will still be pending after the waits.
    let finished = crate::host::finished();
    let count = masks.len() as u64;
    assert_ne!(finished.checked_add(count).unwrap(), u64::MAX);
    let deadline = Instant::now() + Duration::from_secs(10);
    let send = |ticket: u64, bytes: &[u8]| {
        assert_eq!(bytes.len(), SIZE);
        let source = upload(host, bytes);
        let list = host.new_list().unwrap();
        // SAFETY: both buffers belong to this fixture and hold SIZE bytes.
        unsafe { list.list.CopyBufferRegion(&shadow.buffer, 0, &source, 0, SIZE as u64) };
        shadow.gpu_writes(&list, shadow.span().0, SIZE as u64);
        barriers::wait(&list, barriers::Wait::CopyAfter);
        list.close();

        // Use the ordinary object path, without draining the independent
        // texture queue. Check ownership before recording any readback.
        let copies = super::copies(host, &[&list], ticket);
        assert_eq!(copies.len(), 1);
        assert!(Arc::ptr_eq(&copies[0].rb, rb) && Arc::ptr_eq(&copies[0].shadow, &shadow));
        assert_eq!(copies[0].ranges.as_slice(), [(0, SIZE)]);
        // Record identity only: an extra COM reference could hide a
        // premature release of the uncached resource.
        let id = copies[0].buffer.as_raw() as usize;
        let tail = list.open_behind().expect("fixture copy-back list");
        super::record(tail.list(), &copies);
        super::recorded(&list, copies, crate::frame::current());
        let mut commands = vec![Some(list.list.cast().unwrap())];
        tail.close(ticket, &mut commands);

        // No helper thread or event. On a signal error or timeout, retain
        // all possibly in-flight references until this failed process exits.
        assert!(Instant::now() < deadline, "fixture deadline before ticket {ticket}");
        let flight = ManuallyDrop::new((queue.clone(), fence.clone(), commands, source, list));
        let (direct, mark, commands, _, _) = &*flight;
        // SAFETY: the lists are closed; flight owns their allocator leases,
        // source and deferred copy (including its shadow and readback).
        unsafe {
            direct.ExecuteCommandLists(commands);
            direct.Signal(mark, ticket).unwrap();
        }
        loop {
            // SAFETY: a plain query of this fixture's live fence.
            let done = unsafe { mark.GetCompletedValue() };
            assert_ne!(done, u64::MAX, "device removed");
            assert!(done <= ticket && Instant::now() < deadline, "fence {ticket} at {done}");
            if done == ticket {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        // SAFETY: a plain query after the private fence reached its ticket.
        unsafe { host.device.GetDeviceRemovedReason() }.unwrap();
        (ManuallyDrop::into_inner(flight).4, id)
    };

    let check_cache = |ids: &[usize]| {
        let slots = rb.buffers.lock().unwrap();
        assert_eq!(slots.len(), ids.len().min(4));
        for (i, (buffer, ticket)) in slots.iter().enumerate() {
            assert_eq!(buffer.as_raw() as usize, ids[i]);
            assert_eq!(*ticket, finished + i as u64 + 1);
        }
    };
    let fill = |bytes: &mut [u8], mask: u8| {
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = (i ^ (i >> 8)) as u8 ^ mask;
        }
    };
    let mut pending = Vec::with_capacity(masks.len());
    let mut ids = Vec::with_capacity(masks.len());
    for (i, &mask) in masks.iter().enumerate() {
        fill(&mut payload, mask);
        let (list, id) = send(finished + i as u64 + 1, &payload);
        assert!(!ids.contains(&id), "busy snapshot reused at index {i}");
        ids.push(id);
        pending.push(list);
        check_cache(&ids);
    }
    assert_eq!(crate::host::finished(), finished);
    let sent = count * SIZE as u64;
    let mut errors = Vec::new();
    payload.fill(0x5a);
    let stage = if count == 2 { "both fenced" } else { "five fenced" };
    check(stage, ptr, &payload, before, [sent, 0, count, count, 0, 0], &mut errors);
    assert_eq!(rb.in_air.lock().unwrap().len(), masks.len());
    assert_eq!(rb.seq.load(Relaxed), seq);
    let labels = ["first", "second", "third", "fourth", "uncached fifth"];
    for (i, list) in pending.into_iter().enumerate() {
        fill(&mut payload, masks[i]);
        list.land_readbacks_for_test();
        list.land_readbacks_for_test(); // Each submission is consumed once.
        let n = i as u64 + 1;
        let delta = [sent, n * SIZE as u64, count, count, n, 0];
        check(labels[i], ptr, &payload, before, delta, &mut errors);
        check_cache(&ids);
        assert_eq!(rb.in_air.lock().unwrap().len(), masks.len() - i - 1);
        assert_eq!(rb.seq.load(Relaxed), seq + 2 * n);
        assert_eq!(*rb.hash.lock().unwrap(), Some(*blake3::hash(&payload).as_bytes()));
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    let cached = rb.buffers.lock().unwrap().len();
    eprintln!("readback snapshots: {} distinct, {cached} cached, {} transient", ids.len(), ids.len() - cached);
}
