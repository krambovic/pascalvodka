//! Use the real front, chunker, command decoder and translation loop. Only the
//! device decision and final dispatches are substituted; no global overrides.
use super::*;
use std::cell::RefCell;
use std::ptr::null;

fn record(fill: impl FnOnce(This)) -> (Box<List>, Arc<Recording>) {
    let mut list = upload_tests::closed_list();
    list.thin.begin(0, null());
    let rec = list.thin.recording.clone().unwrap();
    // Reserve all chunks for this test instead of racing a global worker.
    held(&rec.inner).scheduled = true;
    let this: This = (&raw mut *list).cast_const().cast();
    fill(this);
    list_close(this);
    (list, rec)
}

fn indirect(this: This, first: u64, count: u64) {
    for index in first..first + count {
        // Null objects allow a real signature rejection without a GPU.
        execute_indirect(this, null(), 1, null(), 16 + index * 12, null(), 7);
    }
}

#[test]
fn state_query_mask_and_wait_boundaries_preserve_scalar_order() {
    let (_front, rec) = record(|this| {
        indirect(this, 0, 4);
        graphics_constant(this, 2, 77, 3);
        indirect(this, 4, 4);
        set_pipeline(this, null());
        indirect(this, 8, 8);
        begin_query(this, null(), 0, 5);
        indirect(this, 16, 4);
        end_query(this, null(), 0, 5);
        indirect(this, 20, 4);
        quad_mask(this, 0);
        indirect(this, 24, 4);
        wait_value(this, 0, 3, 1, u32::MAX, 0);
        indirect(this, 28, 4);
        set_pipeline(this, null());
        indirect(this, 32, 8);
    });
    let inner = held(&rec.inner);
    let [chunk] = &inner.chunks[..] else {
        panic!("expected one chunk")
    };
    let expected: Vec<_> = commands(chunk)
        .filter(|(op, _)| *op != RESET && *op != CLOSE)
        .map(|(op, args)| (op, args.to_vec()))
        .collect();
    for (enabled, accept) in [(false, false), (true, false), (true, true)] {
        let mut back = upload_tests::closed_list();
        let list = (&raw mut *back).cast_const().cast();
        let sent = RefCell::new(Vec::new());
        let mut attempts = Vec::new();
        let result = translate_with(
            list,
            chunk,
            &rec.abandoned,
            || enabled,
            |this, first, count| {
                attempts.push((first[3], count));
                if !accept {
                    return try_mesh_run(this, first, count);
                }
                // Expand accepted ranges to compare every original argument.
                for i in 0..count {
                    let mut args = first.to_vec();
                    args[3] += 12 * i as u64;
                    sent.borrow_mut()
                        .push((Plain::EXECUTE_INDIRECT as u64, args));
                }
                true
            },
            |op, _, args| {
                if op >= Plain::END as u64 {
                    return false;
                }
                sent.borrow_mut().push((op, args.to_vec()));
                true
            },
        );
        assert_eq!(result, (expected.len() as u64 + 2, true));
        assert_eq!(sent.into_inner(), expected);
        if enabled {
            assert_eq!(attempts, [(16 + 8 * 12, 8), (16 + 32 * 12, 8)]);
        } else {
            assert!(attempts.is_empty());
        }
    }
}

#[test]
fn empty_mesh_axes_stay_empty_without_joining_indirect_runs() {
    let (_front, rec) = record(|this| {
        indirect(this, 0, 8);
        dispatch_mesh(this, 7, 0, 1);
        indirect(this, 8, 8);
        set_pipeline(this, null());
        dispatch_mesh(this, 7, 1, 0);
        dispatch_mesh(this, 0, 1, 1);
        dispatch_mesh(this, 11, 1, 1);
        dispatch_mesh(this, 13, 2, 3);
        dispatch_mesh(this, 17, u32::MAX, u32::MAX);
        dispatch_mesh_x(this, 19, 0, 0, 0);
    });
    let inner = held(&rec.inner);
    let [chunk] = &inner.chunks[..] else { panic!("expected one chunk") };
    let mut back = upload_tests::closed_list();
    let mut runs = Vec::new();
    let mut groups = Vec::new();
    let mut reset_at = None;
    let mut single = None;
    let result = translate_with(
        (&raw mut *back).cast_const().cast(),
        chunk,
        &rec.abandoned,
        || true,
        |_, args, n| {
            runs.push((args[3], n));
            true
        },
        |op, _, args| {
            if op == Plain::DISPATCH_MESH as u64 {
                let &[x, y, z] = args else { panic!("expected three mesh dimensions") };
                groups.push(state::mesh_groups_1d(x as u32, y as u32, z as u32));
            } else if op == Plain::SET_PIPELINE as u64 {
                reset_at = Some(groups.len());
            } else if op == Plain::DISPATCH_MESH_X as u64 {
                // A zero flags or payload word here is not a group count.
                single = Some(args.to_vec());
            } else {
                return false;
            }
            true
        },
    );
    assert_eq!(result, (26, true));
    assert_eq!(runs, [(16, 8), (16 + 8 * 12, 8)]);
    assert_eq!(groups, [0, 0, 0, 11, 13, 17]);
    assert_eq!(reset_at, Some(1));
    assert_eq!(single, Some(vec![19, 0, 0, 0]));
}

#[test]
fn mesh_runs_end_at_handoff_even_with_contiguous_offsets() {
    let (_front, rec) = record(|this| {
        indirect(this, 0, 7);
        front(this).hand_over();
        indirect(this, 7, 8);
    });
    let mut back = upload_tests::closed_list();
    let list = (&raw mut *back).cast_const().cast();
    let mut runs = Vec::new();
    let mut scalar = Vec::new();
    let inner = held(&rec.inner);
    assert_eq!(inner.chunks.len(), 2);
    for (i, chunk) in inner.chunks.iter().enumerate() {
        let result = translate_with(
            list,
            chunk,
            &rec.abandoned,
            || true,
            |_, args, n| {
                runs.push((args[3], n));
                true
            },
            |op, _, args| {
                if op != Plain::EXECUTE_INDIRECT as u64 {
                    return false;
                }
                scalar.push(args[3]);
                true
            },
        );
        assert_eq!(result, if i == 0 { (8, false) } else { (9, true) });
    }
    assert_eq!(scalar, [16, 28, 40, 52, 64, 76, 88]);
    assert_eq!(runs, [(100, 8)]);
}

#[test]
fn abandoning_a_run_is_observed_before_command_64() {
    let (_front, rec) = record(|this| {
        // RESET + 54 state changes. Calls 56..=63 can batch, but call 64
        // must poll abandonment before attempting any more work.
        for _ in 0..54 {
            topology(this, 1);
        }
        indirect(this, 0, 16);
    });
    let mut back = upload_tests::closed_list();
    let mut runs = Vec::new();
    let mut states = 0;
    let inner = held(&rec.inner);
    let [chunk] = &inner.chunks[..] else {
        panic!("expected one chunk")
    };
    let result = translate_with(
        (&raw mut *back).cast_const().cast(),
        chunk,
        &rec.abandoned,
        || true,
        |_, args, n| {
            runs.push((args[3], n));
            rec.abandoned.store(true, Release);
            true
        },
        |op, this, args| {
            assert_ne!(op, Plain::EXECUTE_INDIRECT as u64);
            states += usize::from(op == Plain::TOPOLOGY as u64);
            run_plain(op, this, args)
        },
    );
    assert_eq!(result, (72, true));
    assert_eq!(states, 54);
    assert_eq!(runs, [(16, 8)]);
}

#[test]
fn rejected_reset_preserves_both_recordings_and_cancel_is_local() {
    for extended in [false, true] {
        for cancel in [false, true] {
            let (mut a, first) = record(|this| topology(this, 4));
            let (b, second) = record(|this| topology(this, 5));
            let this: This = (&raw mut *a).cast_const().cast();
            let status = if extended {
                list_reset_x(this, null(), null(), 0)
            } else {
                list_reset(this, null(), null())
            };
            assert_eq!(status, E_INVALIDARG);
            for (list, rec) in [(&a, &first), (&b, &second)] {
                assert!(Arc::ptr_eq(list.thin.recording.as_ref().unwrap(), rec));
                assert!(list.thin.closed && !list.thin.submitted);
                assert!(!rec.abandoned.load(Acquire) && !rec.done());
                assert_eq!(rec.handed.load(Acquire), 1);
                assert_eq!(rec.translated.load(Acquire), 0);
                assert!(held(&rec.inner).scheduled);
            }
            if cancel {
                a.thin.begin(0, null());
            }
            assert_eq!(first.abandoned.load(Acquire), cancel);
            assert!(!second.abandoned.load(Acquire));
            // Marker-only chunks own no upload or COM payloads; replay in either order.
            let mut order = [(&first, (!cancel).then_some(4)), (&second, Some(5))];
            for _ in 0..2 {
                for (rec, expected) in order {
                    let mut back = upload_tests::closed_list();
                    let mut seen = None;
                    let inner = held(&rec.inner);
                    let [chunk] = &inner.chunks[..] else { panic!("expected one chunk") };
                    let result = translate_with(
                        (&raw mut *back).cast_const().cast(),
                        chunk,
                        &rec.abandoned,
                        || false,
                        |_, _, _| panic!("unexpected mesh dispatch"),
                        |op, _, args| {
                            if op == Plain::TOPOLOGY as u64 {
                                assert!(seen.replace(args[0]).is_none());
                            } else {
                                assert!(op == RESET || op == CLOSE);
                            }
                            op != CLOSE
                        },
                    );
                    assert_eq!(result, (3, true));
                    assert_eq!(seen, expected);
                }
                order.reverse();
            }
        }
    }
}

#[test]
fn reset_abandons_old_mesh_calls_but_not_upload_or_close() {
    let (mut front, old) = record(|this| {
        indirect(this, 0, 8);
        assert!(!allocate_upload(this, 64, 16).is_null());
        indirect(this, 8, 8);
    });
    front.thin.begin(0, null());
    assert!(old.abandoned.load(Acquire));
    assert!(
        !front
            .thin
            .recording
            .as_ref()
            .unwrap()
            .abandoned
            .load(Acquire)
    );
    let mut back = upload_tests::closed_list();
    held(&back.uploads).push(vec![0; 1]);
    let inner = held(&old.inner);
    let [chunk] = &inner.chunks[..] else {
        panic!("expected one chunk")
    };
    let result = translate_with(
        (&raw mut *back).cast_const().cast(),
        chunk,
        &old.abandoned,
        || true,
        |_, _, _| panic!("stale mesh dispatch"),
        |op, _, _| {
            assert!(op == RESET || op == CLOSE);
            false
        },
    );
    assert_eq!(result, (19, true));
    let uploads = held(&back.uploads);
    assert_eq!(uploads.len(), 1);
    assert!(uploads[0].len() >= 64);
}

// Match the 32 pass sizes of draw::corner_test, but record individual calls
// before selection. Real 384-word chunking may cut a single pass in two.
const SIZES: [usize; 8] = [8, 15, 31, 32, 33, 47, 63, 64];

fn replay_sweep(enabled: bool) -> Vec<(u64, usize, u32)> {
    use std::cell::Cell;

    let (_front, rec) = record(|this| {
        let mut first = 0;
        for pass in 0..32 {
            graphics_constant(this, 0, pass as u32 + 1, 0);
            let n = SIZES[pass / 4] as u64;
            indirect(this, first, n);
            first += n;
        }
    });
    let inner = held(&rec.inner);
    let mut back = upload_tests::closed_list();
    let list = (&raw mut *back).cast_const().cast();
    let plan = RefCell::new(Vec::new());
    let vertices = Cell::new(0);
    let mut attempts = 0;
    for (i, chunk) in inner.chunks.iter().enumerate() {
        let result = translate_with(
            list,
            chunk,
            &rec.abandoned,
            || enabled,
            |this, args, n| {
                attempts += 1;
                // Force one full candidate down the real signature-reject path.
                if vertices.get() == 2 {
                    return try_mesh_run(this, args, n);
                }
                plan.borrow_mut().push((args[3], n, vertices.get()));
                true
            },
            |op, _, args| {
                if op == Plain::GRAPHICS_CONSTANT as u64 {
                    vertices.set(args[1] as u32);
                } else if op == Plain::EXECUTE_INDIRECT as u64 {
                    plan.borrow_mut().push((args[3], 1, vertices.get()));
                } else {
                    return false;
                }
                true
            },
        );
        assert_eq!(
            result,
            (commands(chunk).count() as u64, i + 1 == inner.chunks.len())
        );
    }
    let plan = plan.into_inner();
    let runs = plan.iter().filter(|(_, n, _)| *n > 1).count();
    let scalar = plan.len() - runs;
    assert_eq!(
        (attempts, runs, scalar),
        if enabled { (48, 47, 21) } else { (0, 0, 1172) }
    );
    let mut expected =
        (0..32).flat_map(|pass| std::iter::repeat_n(pass as u32 + 1, SIZES[pass / 4]));
    let mut next = 16;
    for &(offset, n, v) in &plan {
        assert_eq!(offset, next);
        for _ in 0..n {
            assert_eq!(expected.next(), Some(v));
            next += 12;
        }
    }
    assert_eq!(expected.next(), None);
    plan
}

#[test]
fn natural_chunks_cover_the_same_indirect_records_and_state() {
    replay_sweep(false);
    replay_sweep(true);
}

#[test]
#[ignore = "requires isolated D3D12 MeshEmu conversion and readback"]
fn selected_mesh_runs_match_scalar_gpu_records() {
    use crate::hostmem::Pool;
    use crate::meshemu::{Batch, compact_run};
    use crate::shadow::Shadow;
    use windows::Win32::Graphics::Direct3D12::D3D12_RANGE;

    // One immutable upload backs both replays. Include holes, an empty pass,
    // a sentinel and both sides of the dispatch limit. The real converters
    // receive the selected offsets and vertex counts, not a proxy or a PSO
    // from the title. No draw or timing inference is made here.
    let host = crate::host::host().unwrap();
    let bytes = 16 + 4 * SIZES.iter().sum::<usize>() as u64 * 12;
    let (buffer, data) = host.upload_buffer(Pool::Upload, bytes).unwrap();
    let mut reference = Vec::new();
    for pass in 0..32 {
        for i in 0..SIZES[pass / 4] {
            let xyz = match (pass % 4, i % 7) {
                (3, _) | (1, 0) => [0, 1, 1],
                (1, 1) => [u32::MAX, 1, 1],
                (1, 2) => [77, 0, 1],
                (1, 3) => [77, 1, 0],
                (1, 4) => [65536, 1, 1],
                (1, 5) => [65535, 1, 1],
                _ => [reference.len() as u32 + 1, 1, 1],
            };
            // SAFETY: all 1,172 records fit beyond the 16-byte prefix.
            unsafe {
                data.add(16 + reference.len() * 12)
                    .cast::<[u32; 3]>()
                    .write_unaligned(xyz)
            };
            let [x, y, z] = xyz;
            reference.push(if (1..=65535).contains(&x) && y != 0 && z != 0 {
                [pass as u32 + 1, x, 0, 0]
            } else {
                [0; 4]
            });
        }
    }
    let source = Arc::new(Shadow::pieces(buffer, 1 << 16, bytes));
    for enabled in [false, true] {
        let plan = replay_sweep(enabled);
        let list = host.new_list().unwrap();
        let back = host
            .read_back_buffer(Pool::ReadBack, reference.len() as u64 * 32)
            .unwrap();
        let mut scalar = Batch::open(&list, &source).unwrap();
        let mut copies = Vec::new();
        for &(offset, n, vertices) in &plan {
            let dst = (offset - 16) / 12 * 32;
            if n == 1 {
                let at = scalar
                    .place(source.id(), offset, vertices)
                    .unwrap_or_else(|| {
                        scalar = Batch::open(&list, &source).unwrap();
                        scalar.place(source.id(), offset, vertices).unwrap()
                    });
                copies.push((dst, scalar.scratch.clone(), at, 16));
            } else {
                let addr = source.gpu(source.span().0 + offset);
                let out = compact_run(&list, addr, vertices, n).unwrap();
                assert_eq!(out.count_at, out.base + 16 * n as u64);
                copies.push((dst, out.buffer, out.base, 16 * n as u64 + 4));
            }
        }
        crate::barriers::wait(&list, crate::barriers::Wait::CopyBefore);
        for (dst, src, at, size) in copies {
            // SAFETY: reserve 32 bytes per input, including room for counts.
            // Each scratch allocation is retained by the list through execute.
            unsafe { list.list.CopyBufferRegion(&back, dst, &src, at, size) };
        }
        list.note_gpu_work();
        list.close();
        host.execute(&[&list]);
        // SAFETY: submission is complete. Compare only the live prefix of each
        // compact result and its count. A scalar result includes zero draws.
        unsafe {
            let mut mapped = std::ptr::null_mut();
            back.Map(0, None, Some(&mut mapped)).unwrap();
            for &(offset, n, _) in &plan {
                let first = ((offset - 16) / 12) as usize;
                let start = mapped.byte_add(first * 32);
                let expected = &reference[first..first + n];
                if n != 1 {
                    let count = start.byte_add(n * 16).cast::<u32>().read_unaligned();
                    let live = expected.iter().filter(|args| args[0] != 0).count();
                    assert_eq!(count as usize, live, "first={first}");
                }
                let mut live = 0;
                for args in expected {
                    if n == 1 || args[0] != 0 {
                        let got = start.cast::<[u32; 4]>().add(live).read_unaligned();
                        assert_eq!(got, *args, "enabled={enabled}, first={first}, slot={live}");
                        live += 1;
                    }
                }
            }
            back.Unmap(0, Some(&D3D12_RANGE::default()));
        }
        list.release();
    }
}
