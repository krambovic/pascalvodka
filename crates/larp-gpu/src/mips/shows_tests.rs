//! Isolated production-drain regression/benchmark for larpcity/larp #4404.
//! Run the same fixture before and after the host change. It times a synchronous
//! submission including the fence, not GPU work alone or the cost of wave setup.
use super::*;

#[test]
#[ignore = "requires an isolated D3D12 process; use --exact --nocapture --test-threads=1"]
fn shows_only_publishes_previously_uploaded_levels() {
    run_shows(false);
}

#[test]
#[ignore = "requires an isolated D3D12 device and late submissions"]
fn ready_shows_publish_on_the_late_graphics_path() {
    run_shows(true);
}

fn run_shows(late: bool) {
    use crate::host::{offline_host, submissions, wait_test_support::adapter_name};
    use std::time::Instant;

    let _guard = crate::queue::QUEUE_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let host = offline_host().expect("a D3D12 device");
    eprintln!("D3D12 adapter: {}", adapter_name(host));
    assert!(OPS.lock().unwrap().is_empty(), "use an isolated test process");
    // Match texevents::registry_tests: one linear RGBA8 level, no external assets.
    let desc = [3, 0, 0, 0, 64, 0, 64, 0x10001, 28, 1, 0, 1, 0, 0];
    let size = crate::resource::placed_bytes(&desc).unwrap();
    let mut fixtures = Vec::new();
    for tag in 1u8..=64 {
        let data = vec![tag; size as usize];
        let handle = hand_out_loaded(&Loaded {
            texture: usize::from(tag),
            desc,
            memory: data.as_ptr() as usize,
            size,
            row_prefix_len: 0,
        });
        field_names(handle, true);
        // Wait for this worker to finish publishing both operations.
        let image = level_image(handle, 0).expect("CPU upload image");
        assert_eq!(image.bytes.len(), 64 * 64 * 4);
        assert!(image.bytes.iter().all(|&b| b == tag));
        let hosted = with_mips(|m| record(m, handle).unwrap().shown.as_ref().unwrap().2.clone());
        fixtures.push((handle, hosted, image.bytes));
    }
    assert!(placed_pages(&[]).is_empty());

    // Send uploads first, leaving *only* the exchanges for the next drain.
    // The resources must reach their resting state, but no reader may yet
    // switch from the retained CPU upload to a submitted readback.
    let (uploads, shows): (Vec<_>, Vec<_>) =
        take().into_iter().partition(|op| matches!(op, Op::Upload { .. }));
    assert_eq!(uploads.len(), fixtures.len());
    assert_eq!(shows.len(), fixtures.len());
    assert!(shows.iter().all(|op| matches!(op, Op::Shows { .. })));
    assert!(!ready_shows(&[]));
    assert!(!ready_shows(&uploads));
    assert!(!ready_shows(&shows));
    let shape = crate::texevents::handle_shape(&desc, 0).unwrap();
    let absent = Hosted::for_loaded(&shape).unwrap();
    // An attempted publication after a failed creation also sets ready.
    absent.set_sent(1);
    assert!(!ready_shows(&[Op::Shows { handle: fixtures[0].0, hosted: absent }]));
    let submit = || {
        let list = host.new_list().unwrap();
        // Keep a closed graphics list as an explicit end-of-submission fence
        // point even with no caller work beyond the mip prelude.
        list.note_gpu_work();
        list.close();
        let before = submissions().0;
        let start = Instant::now();
        if late {
            crate::host::wait_test_support::submit_mip_batch(host, &list);
        } else {
            host.execute(&[&list]);
        }
        let ns = start.elapsed().as_nanos();
        list.release();
        assert_eq!(submissions(), (before + 1, before + 1));
        assert!(OPS.lock().unwrap().is_empty());
        ns
    };
    let check = |published| {
        for (handle, hosted, expected) in &fixtures {
            assert!(hosted.ready());
            assert_eq!(hosted.settled(), published);
            with_mips(|m| {
                let loading = record(m, *handle).unwrap().loaded.as_ref().unwrap();
                assert_eq!(loading.sent, published);
                assert_eq!(loading.unsent.is_none(), published);
            });
            let image = level_image(*handle, 0).expect("loaded image");
            assert!(image.bytes.as_ref() == expected.as_ref(), "handle {handle:#x}");
        }
    };
    queue(uploads);
    submit();
    check(false);
    assert!(ready_shows(&shows));
    let mut mixed = vec![Op::Shows { handle: fixtures[0].0, hosted: fixtures[0].1.clone() }];
    mixed.push(Op::Copy { from: fixtures[0].1.clone(), into: fixtures[1].1.clone(), subresources: vec![(0, 0)] });
    assert!(!ready_shows(&mixed));
    drop(mixed);
    queue(shows);
    submit();
    check(true);
    if late {
        queue(fixtures.iter().cycle().take(4096).map(|(handle, hosted, _)| Op::Shows {
            handle: *handle,
            hosted: hosted.clone(),
        }));
        submit();
        check(true);
    } else {
        // Repeated references stress the per-op allocation separately from the
        // number of distinct resources. 63/64 straddle prepare_burst's threshold.
        for count in [0, 1, 63, 64, 4096] {
            let mut samples = Vec::new();
            for round in 0..105 {
                queue(fixtures.iter().cycle().take(count).map(|(handle, hosted, _)| Op::Shows {
                    handle: *handle,
                    hosted: hosted.clone(),
                }));
                let ns = submit();
                if round >= 5 {
                    samples.push(ns);
                }
            }
            samples.sort_unstable();
            eprintln!(
                "Shows-only count={count} n=100 sync p50/p95/p99 ns={}/{}/{}",
                samples[49], samples[94], samples[98]
            );
        }
        check(true);
    }
    for (handle, _, _) in fixtures {
        field_names(handle, false);
        assert!(!is_loaded(handle));
    }
    // SAFETY: the offline device remains alive; the call is a plain query.
    unsafe { host.device.GetDeviceRemovedReason().unwrap() };
}
