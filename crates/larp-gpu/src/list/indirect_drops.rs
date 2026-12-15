//! Why a recorded ExecuteIndirect did not run. No GPU reads or PSO waits.
//! Counts are calls, not the number of records a count buffer would yield.

use std::sync::Mutex;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum IndirectDrop {
    Signature,
    NoList,
    Arguments,
    Counter,
    Excluded,
    StructureBuilder,
    Unavailable,
    Pending,
    Refused,
    PipelineMismatch,
    SkyPolicy,
    CornerPrepare,
    Clamp,
    HostSignature,
    Prepare,
}

impl IndirectDrop {
    pub(super) fn classify(self, program: Option<u64>, refused: bool) -> Self {
        match self {
            Self::Unavailable if refused => Self::Refused,
            Self::Unavailable if program.is_some() => Self::Pending,
            other => other,
        }
    }
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
struct Key {
    reason: IndirectDrop,
    kind: Option<u32>,
    program: Option<u64>,
}

// A hot failure should never allocate per call. Bound the number of
// distinct labels during startup and retain the count of every other call.
const LIMIT: usize = 16;
struct Window {
    rows: Vec<(Key, u64)>,
    other: u64,
}

impl Window {
    const fn new() -> Self {
        Self {
            rows: Vec::new(),
            other: 0,
        }
    }

    fn add(&mut self, key: Key, n: u64) {
        if let Some((_, count)) = self.rows.iter_mut().find(|(k, _)| *k == key) {
            *count += n;
        } else if self.rows.len() < LIMIT {
            self.rows.push((key, n));
        } else {
            self.other += n;
        }
    }

    fn take(&mut self, from: &mut Self) {
        for (key, n) in from.rows.drain(..) {
            self.add(key, n);
        }
        self.other += std::mem::take(&mut from.other);
    }
}

static DROPS: [Mutex<Window>; super::RECORDING_SHARDS] =
    [const { Mutex::new(Window::new()) }; super::RECORDING_SHARDS];

pub(super) fn note(args: &[[u32; 4]], reason: IndirectDrop, program: Option<u64>) {
    let kind = match args {
        [[kind, ..]] => Some(*kind),
        _ => None,
    };
    DROPS[super::recording_shard()]
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .add(
            Key {
                reason,
                kind,
                program,
            },
            1,
        );
}

pub(super) fn report() {
    let mut window = Window::new();
    for shard in &DROPS {
        window.take(
            &mut shard
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
    }
    if window.rows.is_empty() {
        return;
    }
    window
        .rows
        .sort_unstable_by_key(|&(k, n)| (std::cmp::Reverse(n), k));
    let mut text = String::new();
    use std::fmt::Write;
    for (key, n) in window.rows {
        let kind = match key.kind {
            Some(0) => "draw",
            Some(1) => "indexed",
            Some(2 | 105) => "compute",
            Some(10) => "mesh",
            _ => "other",
        };
        let _ = write!(text, "{kind} {:?}", key.reason);
        if let Some(hash) = key.program {
            let _ = write!(text, " {hash:016x}");
        }
        let _ = write!(text, " {n}; ");
    }
    tracing::info!(
        "indirect drops (LARP_CARD_TIMES), calls since previous report by kind, reason and primary shader: {text}other {}",
        window.other
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intentional_drops_are_distinct_from_pending_and_refused_pipelines() {
        use IndirectDrop::*;
        assert_eq!(Unavailable.classify(None, false), Unavailable);
        assert_eq!(Unavailable.classify(Some(0), false), Pending);
        assert_eq!(Unavailable.classify(Some(1), true), Refused);
        for reason in [SkyPolicy, StructureBuilder, Excluded, Prepare, Clamp] {
            assert_eq!(reason.classify(Some(1), true), reason);
        }
    }

    #[test]
    fn repeated_drops_and_overflow_are_drained_once() {
        let mut target = Window::new();
        let mut source = Window::new();
        let key = |n| Key {
            kind: Some(10),
            reason: IndirectDrop::Pending,
            program: Some(n),
        };
        for n in 0..LIMIT as u64 + 5 {
            source.add(key(n), 1);
        }
        source.add(key(0), 3);
        target.add(key(0), 2);
        target.take(&mut source);
        target.take(&mut source);
        assert!(source.rows.is_empty());
        assert_eq!(source.other, 0);
        assert_eq!(target.rows.len(), LIMIT);
        assert_eq!(target.rows[0].1, 6);
        assert_eq!(target.other, 5);
        assert_eq!(
            target.rows.iter().map(|(_, n)| n).sum::<u64>() + target.other,
            LIMIT as u64 + 10
        );
    }
}
