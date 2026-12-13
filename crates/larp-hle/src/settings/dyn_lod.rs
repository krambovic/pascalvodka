//! Experimental object detail distance. Adapted from AURA's GPL-3.0-or-later
//! governor (nogueiraaaabb/aura, d7dbb469 and 5299d68f, as of e0a28e24).
//! Only the live settings hook supplies samples, never generated frames.
//! This module is independent of the hook and can be tested with rustc --test.

use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(2);
const GAP: Duration = Duration::from_millis(400);

#[derive(Default)]
struct Counts {
    total: u32,
    far_below: u32,
    below: u32,
    above: u32,
}

impl Counts {
    // AURA uses the upper median of frame *times*. Threshold counts give the
    // same decision without allocating a sample vector or sorting in the hook.
    fn factor(&self) -> f32 {
        if self.far_below >= self.total.div_ceil(2) {
            0.87
        } else if self.below >= self.total.div_ceil(2) {
            0.93
        } else if self.above > self.total / 2 {
            1.08
        } else {
            1.0
        }
    }
}

pub(crate) struct Governor {
    low: f64,
    high: f64,
    min: f32,
    max: f32,
    held: Option<f32>,
    last_frame: u64,
    // Start of this decision window and most recent sample.
    window: Option<(Instant, Instant)>,
    counts: Counts,
}

impl Governor {
    /// LARP_DYN_LOD=low_fps,high_fps,min_lod,max_lod. Never use a dynamic
    /// scale below 0.5: AURA reported disappearing characters in that range.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut fields = text.split(',').map(str::trim);
        let low: f64 = fields.next()?.parse().ok()?;
        let high: f64 = fields.next()?.parse().ok()?;
        let min: f32 = fields.next()?.parse().ok()?;
        let max: f32 = fields.next()?.parse().ok()?;
        if fields.next().is_some()
            || !(2.5 < low && low < high && high <= 360.0)
            || !(0.5 <= min && min < max && max <= 4.0)
        {
            return None;
        }
        Some(Self {
            low,
            high,
            min,
            max,
            held: None,
            last_frame: 0,
            window: None,
            counts: Counts::default(),
        })
    }

    pub(crate) fn held(&self) -> Option<f32> {
        self.held
    }

    /// A pause keeps the last setting. A manual LOD change relinquishes it.
    pub(crate) fn pause(&mut self, manual: bool) {
        self.last_frame = 0;
        self.window = None;
        self.counts = Counts::default();
        if manual {
            self.held = None;
        }
    }

    /// Ignore repeat polls in one base frame. Never turn a missed frame,
    /// a counter reset or a wait for the first frame into a slow sample.
    pub(crate) fn poll(
        &mut self,
        frame: u64,
        now: Instant,
        ceiling: impl FnOnce() -> Option<f32>,
    ) -> Option<f32> {
        if frame == self.last_frame {
            return None;
        }
        if frame.checked_sub(self.last_frame) != Some(1) {
            self.pause(false);
        }
        if frame == 0 {
            return None;
        }
        self.last_frame = frame;
        self.sample(now, ceiling)
    }

    /// Returns only a changed scale. Compute the unmodified settings ceiling
    /// at most once per full window; an explicit object LOD takes precedence.
    fn sample(
        &mut self,
        now: Instant,
        ceiling: impl FnOnce() -> Option<f32>,
    ) -> Option<f32> {
        let (start, last) = self.window.unwrap_or((now, now));
        let dt = now.saturating_duration_since(last);
        if dt.is_zero() || dt > GAP {
            self.window = Some((now, now));
            self.counts = Counts::default();
            return None;
        }
        self.window = Some((start, now));
        let fps = dt.as_secs_f64().recip();
        // Positive, non-overlapping intervals; even at 1 ns the two-second
        // window fits in u32, including the final crossing sample.
        self.counts.total += 1;
        self.counts.far_below += u32::from(fps < self.low - 3.0);
        self.counts.below += u32::from(fps < self.low);
        self.counts.above += u32::from(fps > self.high);
        if now.duration_since(start) < WINDOW {
            return None;
        }
        self.window = Some((now, now));
        let factor = std::mem::take(&mut self.counts).factor();
        let Some(cap) = ceiling().filter(|v| v.is_finite() && *v >= self.min) else {
            self.held = None;
            return None;
        };
        let max = cap.min(self.max);
        let current = self.held.unwrap_or(cap);
        let next = (current.min(max) * factor).clamp(self.min, max);
        self.held = (next < cap).then_some(next);
        (next != current).then_some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn governor() -> Governor {
        Governor::parse(" 15, 19, 0.5, 0.75 ").unwrap()
    }

    fn window(g: &mut Governor, now: &mut Instant, ms: u64, cap: f32) -> Option<f32> {
        assert_eq!(2000 % ms, 0);
        let mut result = None;
        for _ in 0..2000 / ms {
            assert!(result.is_none(), "changed before a full two seconds");
            *now += Duration::from_millis(ms);
            result = g.sample(*now, || Some(cap));
        }
        result
    }

    #[test]
    fn disabled_or_malformed_configuration_never_enables_a_governor() {
        for text in [
            "", "0", "off", "1", "15,19,0.5", "15,bad,19,0.5,1", "15,19,0.5,1,",
            "19,15,0.5,1", "15,15,0.5,1", "2.5,19,0.5,1", "15,361,0.5,1",
            "15,19,0.25,1", "15,19,0.5,0.5", "15,19,1,0.5", "15,19,0.5,5",
            "NaN,19,0.5,1", "15,inf,0.5,1", "15,19,NaN,1", "15,19,0.5,inf",
        ] {
            assert!(Governor::parse(text).is_none(), "{text}");
        }
    }

    #[test]
    fn slower_frames_lower_detail_and_recovery_never_exceeds_either_ceiling() {
        let mut g = governor();
        let mut now = Instant::now();
        assert_eq!(g.sample(now, || unreachable!()), None);
        assert_eq!(window(&mut g, &mut now, 80, 1.0), Some(0.75 * 0.93));
        assert_eq!(window(&mut g, &mut now, 100, 1.0), Some(0.75 * 0.93 * 0.87));
        for _ in 0..10 {
            let _ = window(&mut g, &mut now, 100, 1.0);
        }
        assert_eq!(g.held(), Some(0.5));
        assert_eq!(window(&mut g, &mut now, 100, 1.0), None);
        assert_eq!(window(&mut g, &mut now, 50, 1.0), Some(0.5 * 1.08));
        for _ in 0..10 {
            let _ = window(&mut g, &mut now, 50, 1.0);
        }
        assert_eq!(g.held(), Some(0.75));
        assert_eq!(window(&mut g, &mut now, 50, 1.0), None);
        g.pause(true);
        assert_eq!(g.sample(now, || unreachable!()), None);
        assert_eq!(window(&mut g, &mut now, 100, 0.6), Some(0.6 * 0.87));
        for _ in 0..10 {
            let _ = window(&mut g, &mut now, 50, 0.6);
        }
        assert_eq!(g.held(), None);
        assert_eq!(window(&mut g, &mut now, 50, 0.6), None);
    }

    #[test]
    fn median_ignores_outliers_and_uses_the_slower_middle_interval_for_ties() {
        let mut g = governor();
        let mut now = Instant::now();
        assert_eq!(g.sample(now, || unreachable!()), None);
        // 30 normal 16.7 fps intervals and one long interval. Mean < 15 fps.
        for _ in 0..30 {
            now += Duration::from_millis(60);
            assert_eq!(g.sample(now, || unreachable!()), None);
        }
        now += Duration::from_millis(350);
        assert_eq!(g.sample(now, || Some(0.75)), None);
        let mut result = None;
        for ms in [50, 150].into_iter().cycle().take(20) {
            now += Duration::from_millis(ms);
            result = g.sample(now, || Some(0.75));
        }
        assert_eq!(result, Some(0.75 * 0.87));
    }

    #[test]
    fn pauses_and_long_gaps_require_new_windows_without_discarding_the_scale() {
        let mut g = governor();
        let mut now = Instant::now();
        assert_eq!(g.sample(now, || unreachable!()), None);
        let held = window(&mut g, &mut now, 100, 1.0);
        assert!(held.is_some());
        for menu in [false, true] {
            for _ in 0..19 {
                now += Duration::from_millis(100);
                assert_eq!(g.sample(now, || unreachable!()), None);
            }
            if menu {
                g.pause(false);
                now += Duration::from_millis(100);
            } else {
                now += GAP + Duration::from_millis(1);
            }
            assert_eq!(g.sample(now, || unreachable!()), None);
            assert_eq!(g.held(), held);
        }
        assert_eq!(g.sample(now, || unreachable!()), None);
        assert_eq!(window(&mut g, &mut now, 50, 1.0), held.map(|v| v * 1.08));
        g.pause(true);
        assert_eq!(g.held(), None);
    }

    #[test]
    fn duplicated_polls_are_ignored_and_nonconsecutive_base_frames_restart_grace() {
        let mut g = governor();
        let mut now = Instant::now();
        for frame in [0, 0, 0, 1, 3, 5, 4, 0] {
            now += Duration::from_millis(100);
            assert_eq!(g.poll(frame, now, || unreachable!()), None);
        }
        for frame in 1..=20 {
            now += Duration::from_millis(100);
            assert_eq!(g.poll(frame, now, || unreachable!()), None);
        }
        // A missing frame just before the decision invalidates the window.
        for frame in 22..=42 {
            now += Duration::from_millis(100);
            let expected = (frame == 42).then_some(0.75 * 0.87);
            assert_eq!(g.poll(frame, now, || Some(0.75)), expected);
            for offset in [10, 20, 30, 40] {
                let later = now + Duration::from_millis(offset);
                assert_eq!(g.poll(frame, later, || unreachable!()), None);
            }
        }
        assert_eq!(g.held(), Some(0.75 * 0.87));
    }

    #[test]
    fn invalid_or_explicit_baselines_are_not_replaced() {
        let mut g = governor();
        let mut now = Instant::now();
        assert_eq!(g.sample(now, || unreachable!()), None);
        for cap in [None, Some(0.0), Some(0.49), Some(f32::NAN), Some(f32::INFINITY)] {
            for _ in 0..20 {
                now += Duration::from_millis(100);
                assert_eq!(g.sample(now, || cap), None);
            }
            assert_eq!(g.held(), None);
        }
    }
}
