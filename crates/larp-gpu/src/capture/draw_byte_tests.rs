//! Capture metadata only: no D3D12 device, files, environment or global locks.
use super::{BYTES_SLOTS, ByteRead, Bytes};

// One view per draw. Width 0 is an unreadable range, even if the buffer is full.
fn record(bytes: &mut Bytes<()>, frame: u64, width: u64) {
    let host = bytes.reserve("test", 4, 0, width, 4).map(|(slot, n)| (slot, n, String::new()));
    let read = ByteRead {
        label: String::new(),
        address: 0,
        len: 4,
        note: String::new(),
        title: None,
        host,
    };
    bytes.draws.push((frame, 0, String::new(), Vec::new(), vec![read]));
}

fn dump(bytes: &mut Bytes<()>, frame: u64) -> (usize, u64, u64, u64) {
    let (mine, used, mut misses) = bytes.take_draws(frame);
    for draw in &mine {
        assert!(draw.0 <= frame);
        for read in &draw.4 {
            if let Err(why) = &read.host {
                let text = misses.describe(why);
                assert!(matches!(
                    text.as_str(),
                    "host not read: test: no room left in the readback buffer"
                        | "host not read: test: offset 0x0 past its end (0x0), or nothing held there"
                ));
            }
        }
    }
    (mine.len(), used, misses.unread, misses.full)
}

#[test]
fn full_slot_is_reported_with_its_draw() {
    let mut bytes = Bytes::new(());
    bytes.next = BYTES_SLOTS - 1;
    record(&mut bytes, 10, 4);
    record(&mut bytes, 11, 4);
    assert_eq!(dump(&mut bytes, 10), (1, BYTES_SLOTS, 0, 0));
    assert_eq!(bytes.next, BYTES_SLOTS);
    assert_eq!(dump(&mut bytes, 11), (1, BYTES_SLOTS, 1, 1));
    assert_eq!(bytes.next, 0);
    record(&mut bytes, 12, 4);
    assert_eq!(dump(&mut bytes, 12), (1, 1, 0, 0));
}

#[test]
fn empty_and_older_dumps_do_not_steal_future_misses() {
    let mut bytes = Bytes::new(());
    bytes.next = BYTES_SLOTS;
    for (frame, width) in [(12, 4), (11, 4), (11, 0), (12, 4)] {
        record(&mut bytes, frame, width);
    }
    assert_eq!(dump(&mut bytes, 10), (0, BYTES_SLOTS, 0, 0));
    assert_eq!(dump(&mut bytes, 11), (2, BYTES_SLOTS, 2, 1));
    assert_eq!(dump(&mut bytes, 10), (0, BYTES_SLOTS, 0, 0));
    assert_eq!(dump(&mut bytes, 13), (2, BYTES_SLOTS, 2, 2));
    assert_eq!(dump(&mut bytes, 13), (0, 0, 0, 0));
}

#[test]
fn a_full_buffer_does_not_turn_other_errors_into_overflow() {
    let mut bytes = Bytes::new(());
    bytes.next = BYTES_SLOTS;
    record(&mut bytes, 7, 0);
    record(&mut bytes, 7, 4);
    assert_eq!(dump(&mut bytes, 7), (2, BYTES_SLOTS, 2, 1));
}

#[cfg(target_pointer_width = "64")]
#[test]
fn host_result_fits_the_previous_x64_view_slot() {
    let mut bytes = Bytes::new(());
    record(&mut bytes, 1, 4);
    let read = &bytes.draws[0].4[0];
    type OldHost = Result<(u64, u64, String), String>;
    assert!(std::mem::size_of_val(&read.host) <= std::mem::size_of::<OldHost>());
    assert!(std::mem::align_of_val(&read.host) <= std::mem::align_of::<OldHost>());
}
