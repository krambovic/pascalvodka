//! Isolated, copy-only queue workload. The per-call weights and hazards are
//! controlled; their frequency is synthetic, not a basis for a live policy.

use super::*;
use crate::host::{self, StepFrom};
use crate::object::S_OK;
use crate::resource::PAGEABLE_IIDS;
use std::ptr::null;
use windows::Win32::Graphics::Direct3D12::D3D12_COMMAND_QUEUE_DESC;

const WEIGHTS: [u64; 5] = [255, 256, 384, 511, 512];

// Keep the ends equal for the duplicate control and the first cut at halfway.
fn weights(total: u64) -> [u64; 4] {
    let n = total.div_ceil(4);
    [n, total - 3 * n, n, n]
}

#[test]
fn thresholds_do_not_override_dependencies() {
    for threshold in [512, 256] {
        for weight in WEIGHTS {
            let mut lists = weights(weight).map(|weight| Summary {
                weight,
                ..Default::default()
            });
            let expected: &[usize] = if weight >= threshold {
                &[0, 2, 4]
            } else {
                &[0, 4]
            };
            assert_eq!(cut_bounds_with(&lists, 2, threshold), expected);
            // Every possible cut leaves the consumer after the producer.
            lists[0].writes.push((0, 64, 68));
            lists[3].reads.push((0, 64, 68, K_COPY));
            assert_eq!(cut_bounds_with(&lists, 2, threshold), [0, 4]);
        }
    }
}

// As in list::wait_tests, use the actual guest queue entry point. The lists
// have real host sides, but only deferred copies and no draw workload.
struct Guest(This);

impl Guest {
    fn new(make: impl FnOnce(*mut This) -> i32) -> Self {
        let mut ptr = null();
        assert_eq!(make(&mut ptr), S_OK);
        assert!(!ptr.is_null());
        Self(ptr)
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        // SAFETY: each constructor hands out a single live reference;
        // every guest object uses slot 2 for Release.
        let release: extern "system" fn(This) -> u32 =
            unsafe { std::mem::transmute(*(*self.0).table().add(2)) };
        release(self.0);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Case {
    Independent,
    Dependent,
    Duplicate,
}

fn counters() -> [u64; N] {
    std::array::from_fn(|i| TOTAL[i].load(Relaxed))
}

fn sends() -> u64 {
    // Includes unsplit fallbacks, unlike sendprep's SUBMITS. This test has
    // exclusive use of the queue and no presentation resetting frame stats.
    host::LATE_STATS[0].load(Relaxed)
}

fn run(queue: &Guest, allocator: &Guest, weight: u64, case: Case) -> (u128, u128) {
    const STRIDE: usize = 128;
    let input: Vec<u32> = (1..=4 * STRIDE as u32).collect();
    let mut output = vec![0u32; input.len()];
    let mut expected = output.clone();
    let dst = output.as_mut_ptr();
    let lists = weights(weight)
        .into_iter()
        .enumerate()
        .map(|(i, part)| {
            let command = Guest::new(|out| {
                crate::list::create_list(null(), 0, 0, allocator.0, null(), &PAGEABLE_IIDS[1], out)
            });
            let h = crate::list::host_list(command.0).expect("direct recording");
            // Weight = one per host part plus one per four-byte copy. Keep both
            // backing arrays alive through settlement, including the dependency.
            for j in 0..part as usize - 1 {
                let at = i * STRIDE + j;
                let dependency = case == Case::Dependent && i == 3 && j == 0;
                let from = if dependency {
                    dst.cast_const()
                } else {
                    input.as_ptr().wrapping_add(at)
                };
                h.defer_copy(
                    dst.wrapping_add(at).cast(),
                    from.cast(),
                    4,
                    StepFrom::CopyRegion,
                );
                if i != 3 || case != Case::Duplicate {
                    expected[at] = if dependency { input[0] } else { input[at] };
                }
            }
            h.close_title();
            command
        })
        .collect::<Vec<_>>();
    let mut order = lists.iter().map(|list| list.0).collect::<Vec<_>>();
    if case == Case::Duplicate {
        order[3] = order[0];
    }
    assert_eq!(quick_weight(&order, u64::MAX), weight);
    // SAFETY: slot 10 is ExecuteCommandLists in both supported queue layouts.
    // These are four valid closed guest command lists, owned until settlement.
    let execute: extern "system" fn(This, u32, *const This) =
        unsafe { std::mem::transmute(*(*queue.0).table().add(10)) };
    let before = counters();
    let submitted = sends();
    let start = Instant::now();
    execute(queue.0, order.len() as u32, order.as_ptr());
    let cpu = start.elapsed().as_nanos();
    host::settle_now(host::WHY_FENCE);
    let landed = start.elapsed().as_nanos();
    assert_eq!(output, expected, "{weight} {case:?}");
    let after = counters();
    let delta = |i: usize| after[i] - before[i];
    let enabled = mode() != OFF;
    let planned = enabled && weight >= min_weight();
    let split = planned && case == Case::Independent;
    let live_split = split && mode() == LIVE;
    assert_eq!(
        sends() - submitted,
        1 + u64::from(live_split),
        "{weight} {case:?}"
    );
    assert_eq!(delta(CALLS), u64::from(enabled));
    assert_eq!(delta(SMALL), u64::from(enabled && !planned));
    assert_eq!(delta(SPLIT), u64::from(split));
    assert_eq!(delta(SUBMITS), u64::from(split) + u64::from(live_split));
    assert_eq!(
        delta(CUT_TWICE),
        u64::from(planned && case == Case::Duplicate)
    );
    assert_eq!(delta(CUT_READ_COPY) > 0, planned && case == Case::Dependent);
    assert_eq!(
        (delta(UNMATCHED), delta(ORDER_BAD), delta(DEP_UNSENT)),
        (0, 0, 0)
    );
    (cpu, landed)
}

/// Run this exact test in separate processes (mode, parts and threshold
/// are OnceLocks). Set LARP_DEFER_LISTS=0, LARP_SUBMIT_AHEAD=0 and
/// LARP_SEND_AS_PREPARED_PARTS=2; leave LARP_GPU_TIMING unset. Use
/// LARP_SEND_AS_PREPARED=1 and LARP_SEND_AS_PREPARED_MIN_WEIGHT in
/// 512/256/256/512 order, then repeat at 256 with report and off.
#[test]
#[ignore = "isolated D3D12 queue, --test-threads=1 --nocapture"]
fn queue_threshold_window() {
    let _guard = crate::queue::QUEUE_TEST
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let host = host::host().expect("D3D12 host");
    assert!(host::late() && !crate::list::thin_on() && !crate::submitahead::on());
    assert_eq!(parts(), 2);
    let threshold = min_weight();
    assert!(matches!(threshold, 256 | 512));
    if let Ok(value) = std::env::var("LARP_SEND_AS_PREPARED_MIN_WEIGHT") {
        assert_eq!(
            threshold,
            value
                .trim()
                .parse::<u64>()
                .expect("numeric threshold override")
        );
    }
    let expected_mode = match std::env::var("LARP_SEND_AS_PREPARED").as_deref() {
        Ok("off" | "0") => OFF,
        Ok("report") => REPORT,
        Ok("1") | Err(_) => LIVE,
        _ => panic!("run with 1, report, or off"),
    };
    assert_eq!(mode(), expected_mode);
    let desc = D3D12_COMMAND_QUEUE_DESC::default();
    let queue = Guest::new(|out| {
        crate::queue::create(null(), (&raw const desc).cast(), &PAGEABLE_IIDS[1], out)
    });
    let allocator =
        Guest::new(|out| crate::list::create_allocator(null(), 0, &PAGEABLE_IIDS[1], out));
    let window = |rounds: usize| {
        let mut cpu = Vec::new();
        let mut landed = Vec::new();
        for _ in 0..rounds {
            for weight in WEIGHTS {
                for case in [Case::Independent, Case::Dependent, Case::Duplicate] {
                    let (a, b) = run(&queue, &allocator, weight, case);
                    if case == Case::Independent && (256..512).contains(&weight) {
                        cpu.push(a);
                        landed.push(b);
                    }
                }
            }
        }
        (cpu, landed)
    };
    window(1); // Warm up the same workload and lazy counters before measurement.
    let before = counters();
    let submitted = sends();
    let (mut cpu, mut landed) = window(8);
    let after = counters();
    let delta = |i: usize| after[i] - before[i];
    cpu.sort_unstable();
    landed.sort_unstable();
    let us =
        |samples: &[u128], p: usize| samples[(p * samples.len()).div_ceil(100) - 1] as f64 / 1000.0;
    eprintln!(
        "sendprep: {} mode={} min={threshold} debug={} calls=120 splits_or_proposals={} sends={} \
         plan_check_us={} later_blocked={} eligible_band_samples={} \
         cpu_us_p50/p95={:.2}/{:.2} through_settle_us_p50/p95={:.2}/{:.2}",
        host::wait_test_support::adapter_name(host),
        name(mode()),
        cfg!(debug_assertions),
        delta(SPLIT),
        sends() - submitted,
        delta(PLAN_US),
        delta(LATER_BLOCKED),
        cpu.len(),
        us(&cpu, 50),
        us(&cpu, 95),
        us(&landed, 50),
        us(&landed, 95),
    );
    window(1); // A final unmeasured pass still checks order and payloads.
}
