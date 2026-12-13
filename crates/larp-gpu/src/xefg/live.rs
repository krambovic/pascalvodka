//! Live controls for an existing Intel swap chain. Inspired by nogueira's
//! F10 fix in nogueiraaaabb/aura 5299d68ff116f126026c8f436412dd4f037ec182
//! (GPL-3.0-or-later). Unlike a fresh settings lookup, this preserves an
//! explicit LARP_XESS_FG start even if the saved controls were off.
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    On,
    Off,
    Switched,
}

// Start without a pause. The launch settings have already selected the
// swap chain and multiplier. Only later edits change these independent
// controls. Updating one must not clear a pause requested by the other.
pub(crate) struct Controls(AtomicU8);

impl Controls {
    const OFF: u8 = 1;
    const OTHER: u8 = 2;

    pub(crate) const fn new() -> Self {
        Self(AtomicU8::new(0))
    }

    fn set_pause(&self, reason: u8, paused: bool) {
        if paused {
            self.0.fetch_or(reason, Relaxed);
        } else {
            self.0.fetch_and(!reason, Relaxed);
        }
    }

    pub(crate) fn generation(&self, presenting: bool, count: u32) {
        if presenting {
            self.set_pause(Self::OFF, count == 0);
        }
    }

    pub(crate) fn generator(&self, presenting: bool, which: Option<u32>) {
        if presenting {
            self.set_pause(Self::OTHER, which != Some(3));
        }
    }

    pub(crate) fn mode(&self) -> Mode {
        let pauses = self.0.load(Relaxed);
        if pauses & Self::OFF != 0 {
            Mode::Off
        } else if pauses & Self::OTHER != 0 {
            Mode::Switched
        } else {
            Mode::On
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Controls, Mode};

    #[test]
    fn explicit_launch_ignores_saved_off_until_a_live_edit() {
        let live = Controls::new();
        // LARP_XESS_FG can select Intel even with both settings unset.
        live.generation(false, 0);
        live.generator(false, None);
        assert_eq!(live.mode(), Mode::On);
        live.generation(true, 0);
        assert_eq!(live.mode(), Mode::Off);
        live.generation(true, 1);
        assert_eq!(live.mode(), Mode::On);
    }

    #[test]
    fn changing_the_generator_and_toggling_off_are_independent() {
        for other in [None, Some(1), Some(2), Some(4)] {
            let live = Controls::new();
            live.generator(false, Some(3));
            live.generation(false, 2);
            assert_eq!(live.mode(), Mode::On);
            live.generator(true, other);
            assert_eq!(live.mode(), Mode::Switched);
            live.generation(true, 0);
            assert_eq!(live.mode(), Mode::Off);
            live.generation(true, 3);
            assert_eq!(live.mode(), Mode::Switched);
            live.generation(true, 0);
            live.generator(true, Some(3));
            assert_eq!(live.mode(), Mode::Off);
            live.generation(true, 1);
            assert_eq!(live.mode(), Mode::On);
            live.generator(true, other);
            live.generator(true, Some(3));
            assert_eq!(live.mode(), Mode::On);
        }
    }
}
