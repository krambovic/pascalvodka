use super::{BOUND, Bytes, UploadCharge};

const MIB: u64 = 1 << 20;
const LIVE: u64 = 192 * MIB;
const CUT: u64 = 48 * MIB;
const NEXT: u64 = 32 * MIB;

#[test]
fn release_during_read_returns_only_its_cut_exactly_once() {
    let mut queued = LIVE;
    let mut state = Bytes::Reading;
    let charge = UploadCharge::default();
    let next = UploadCharge::default();
    assert!(charge.admits(queued, CUT, false));
    charge.record(&mut queued, CUT, false);
    assert_eq!(queued, LIVE + CUT);
    assert!(!next.admits(queued, NEXT, false));

    queued -= charge.cancel(&mut state).unwrap();
    assert_eq!(queued, LIVE);
    assert!(matches!(state, Bytes::Dropped));
    assert!(next.admits(queued, NEXT, false));
    next.record(&mut queued, NEXT, false);
    assert_eq!(charge.cancel(&mut state), None);
    assert_eq!(queued, LIVE + NEXT);
}

#[test]
fn release_while_making_a_buffer_survives_the_queue_drain() {
    let mut state = Bytes::Reading;
    let old = UploadCharge::default();
    assert!(old.admits(0, CUT, false));
    // Outside the lock while the buffer is made: release, drain, then
    // another upload at the same address with its own reservation.
    assert_eq!(old.cancel(&mut state), Some(0));
    let mut queued = 0;
    let current = UploadCharge::default();
    current.record(&mut queued, LIVE, false);
    assert!(!old.admits(queued, CUT, false));
    assert!(!old.admits(queued, CUT, true));
    assert_eq!(queued, LIVE);
    assert!(UploadCharge::default().admits(queued, NEXT, false));
}

#[test]
fn completed_reads_and_drain_keep_the_original_budget_rules() {
    let mut queued = 0;
    let worker = UploadCharge::default();
    assert!(worker.admits(queued, BOUND + 1, false));
    worker.record(&mut queued, BOUND + 1, false);
    let mut done = Bytes::Read(None);
    let drain = UploadCharge::default();
    assert!(!drain.admits(queued, CUT, false));
    assert!(drain.admits(queued, CUT, true));
    drain.record(&mut queued, CUT, true);
    assert_eq!(drain.cancel(&mut Bytes::Reading), Some(0));
    assert_eq!(queued, BOUND + 1);
    queued -= worker.cancel(&mut done).unwrap();
    assert_eq!(queued, 0);
    assert!(UploadCharge::default().admits(BOUND - CUT, CUT, false));
    assert!(!UploadCharge::default().admits(BOUND - CUT + 1, CUT, false));
    assert_eq!(UploadCharge::default().cancel(&mut Bytes::Waiting), Some(0));
}
