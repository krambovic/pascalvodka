//! Minimum spacing of consecutive plain presents, opt-in with `LARP_PACE_FPS`.
//! Adapted from nogueiraaaabb/aura's `pace.rs` (c916496, 6ad5252; GPL-3.0-or-later).
//! This can add input latency on the submitting thread. It limits calls to
//! Present, not scanout, guest ticks or generated frames. No catch-up grid.

use std::time::{Duration, Instant};

/// Owned and serialized by one Presenter, not shared across swap chains.
pub(crate) struct Pacer {
    interval: Duration,
    last: Option<(Instant, Duration)>,
}

impl Pacer {
    fn parse(value: &str) -> Option<Self> {
        let fps: f64 = value.trim().parse().ok()?;
        if !(5.0..=120.0).contains(&fps) {
            return None;
        }
        Some(Self {
            interval: Duration::from_secs_f64(1.0 / fps),
            last: None,
        })
    }

    pub(crate) fn from_env() -> Option<Self> {
        let value = std::env::var("LARP_PACE_FPS").ok()?;
        let Some(pacer) = Self::parse(&value) else {
            tracing::warn!("LARP_PACE_FPS: expected 5 to 120 fps; pacing off");
            return None;
        };
        if crate::host::vsync_requested() || !crate::host::late() {
            tracing::info!("LARP_PACE_FPS: pacing off for VSync or GPU timing");
            return None;
        }
        tracing::info!(
            interval = ?pacer.interval,
            "LARP_PACE_FPS: plain presents only, below the guest cap"
        );
        Some(pacer)
    }

    pub(crate) fn reset(&mut self) {
        self.last = None;
    }

    pub(crate) fn before_present(&mut self, plain: bool) {
        // Release the guest clock lock before waiting. Use its existing
        // bounded spin tail; never change a guest deadline or consume a tick.
        self.step(plain.then(super::clock_interval), Instant::now, |deadline| {
            let _zone = larp_tracy::zone!("plain present: pacing wait");
            Self::wait_until(deadline, Instant::now, std::thread::sleep);
        });
    }

    fn wait_until(deadline: Instant, mut now: impl FnMut() -> Instant, sleep: impl FnOnce(Duration)) {
        // Preemption before entering this callback already consumed part or all
        // of the wait. Keep the original deadline for both the sleep and spin.
        let remaining = deadline.saturating_duration_since(now());
        if remaining.is_zero() {
            return;
        }
        let (coarse, _) = super::sleep_spin_split(remaining);
        if !coarse.is_zero() {
            sleep(coarse);
        }
        while now() < deadline {
            std::hint::spin_loop();
        }
    }

    fn step(
        &mut self,
        guest: Option<Duration>,
        now: impl Fn() -> Instant,
        wait_until: impl FnOnce(Instant),
    ) {
        let previous = self.last.take();
        // The guest clock rounds to microseconds. Never add a second cap
        // at the same or a higher rate, including e.g. 30 vs 33,333 us.
        let Some(guest) = guest.filter(|g| self.interval > g.saturating_add(Duration::from_micros(1)))
        else {
            return;
        };
        let mut release = now();
        if let Some((last, old)) = previous
            && guest == old
        {
            // Time already spent in the guest wait or in Present counts.
            let wait = self.interval.saturating_sub(release.saturating_duration_since(last));
            if !wait.is_zero() {
                if let Some(deadline) = release.checked_add(wait) {
                    wait_until(deadline);
                }
                // Rebase on actual wake, including any scheduler overshoot.
                release = now();
            }
        }
        self.last = Some((release, guest));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn only_a_finite_explicit_rate_in_range_enables_pacing() {
        for value in ["", "off", "0", "nan", "inf", "-1", "4.99", "120.01"] {
            assert!(Pacer::parse(value).is_none());
        }
        for value in ["5", " 19.5 ", "120"] {
            assert!(Pacer::parse(value).is_some());
        }
    }

    const SIXTY: Duration = Duration::from_micros(16_667);
    const THIRTY: Duration = Duration::from_micros(33_333);

    #[test]
    fn equal_or_slower_guest_cap_never_reads_time_or_waits() {
        for rate in ["30", "60", "120"] {
            let mut p = Pacer::parse(rate).unwrap();
            p.last = Some((Instant::now(), SIXTY));
            p.step(Some(THIRTY), || panic!("clock read"), |_| panic!("second cap"));
            assert!(p.last.is_none());
        }
    }

    #[test]
    fn late_frames_and_oversleeps_do_not_shorten_the_next_interval() {
        let mut p = Pacer::parse("20").unwrap();
        let start = Instant::now();
        let clock = Cell::new(start);
        let mut present = |at, extra| {
            clock.set(start + Duration::from_millis(at));
            let mut waited = Duration::ZERO;
            p.step(
                Some(SIXTY),
                || clock.get(),
                |deadline| {
                    waited = deadline.duration_since(clock.get());
                    clock.set(deadline + Duration::from_millis(extra));
                },
            );
            waited
        };
        assert_eq!(present(0, 0), Duration::ZERO);
        assert_eq!(present(56, 0), Duration::ZERO);
        assert_eq!(present(100, 3), Duration::from_millis(6)); // released at 109
        assert_eq!(present(150, 0), Duration::from_millis(9));
        assert_eq!(present(500, 0), Duration::ZERO);
    }

    #[test]
    fn preemption_before_the_wait_does_not_move_the_deadline() {
        let start = Instant::now();
        let at = |us| start + Duration::from_micros(us);
        for (entry, coarse) in [
            (20_000, 28_500), // No gap before the wait.
            (24_000, 24_500),
            (48_499, 1),
            (48_500, 0), // Only the 1.5 ms spin tail remains.
            (48_501, 0),
            (50_000, 0),
            (60_000, 0),
        ] {
            let mut p = Pacer::parse("20").unwrap();
            p.last = Some((start, SIXTY));
            let clock = Cell::new(at(20_000));
            let mut slept = None;
            p.step(Some(SIXTY), || clock.get(), |deadline| {
                assert_eq!(deadline, at(50_000));
                clock.set(at(entry));
                // First read at entry, then advance straight through any spin tail.
                let mut reads = [at(entry), at(entry.max(50_000))].into_iter();
                Pacer::wait_until(deadline, || reads.next().unwrap(), |d| slept = Some(d));
                clock.set(at(entry.max(50_000)));
            });
            assert_eq!(slept, (coarse > 0).then(|| Duration::from_micros(coarse)));
            assert_eq!(p.last, Some((at(entry.max(50_000)), SIXTY)));
        }
    }

    #[test]
    fn skipped_present_resize_and_live_rate_change_restart_without_waiting() {
        let mut p = Pacer::parse("20").unwrap();
        let t = Instant::now();
        p.step(Some(SIXTY), || t, |_| panic!("first present"));
        p.before_present(false);
        assert!(p.last.is_none());
        for guest in [SIXTY, THIRTY] {
            p.step(Some(guest), || t, |_| panic!("stale deadline"));
        }
        p.reset();
        p.step(Some(THIRTY), || t, |_| panic!("stale deadline after resize"));
    }
}
