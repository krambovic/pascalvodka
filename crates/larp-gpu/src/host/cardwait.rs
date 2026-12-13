use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D12::ID3D12Fence;
use windows::Win32::System::Threading::INFINITE;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Off,
    Report,
    Watchdog,
}

pub(super) fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(
        || match std::env::var("LARP_CARD_WAIT").as_deref().map(str::trim) {
            Ok("0" | "off") => Mode::Off,
            Ok("report") => Mode::Report,
            _ => Mode::Watchdog,
        },
    )
}

fn bound() -> Option<Duration> {
    static SECONDS: OnceLock<u64> = OnceLock::new();
    let seconds = *SECONDS.get_or_init(|| {
        std::env::var("LARP_CARD_WAIT_BOUND_S")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(30)
    });
    (seconds != 0).then(|| Duration::from_secs(seconds))
}

#[derive(Debug, PartialEq, Eq)]
enum PollFailure {
    Removed,
    TimedOut(u64),
}

/// After registration fails there is no event to wait on. Keep one
/// deadline across polls, and let an already completed fence win at it.
fn poll(
    target: u64,
    limit: Option<Duration>,
    mut completed: impl FnMut() -> u64,
    elapsed: impl Fn() -> Duration,
    mut removed: impl FnMut() -> bool,
    mut pause: impl FnMut(),
) -> Result<(), PollFailure> {
    let mut check_device = Duration::ZERO;
    loop {
        let value = completed();
        if value == u64::MAX {
            return Err(PollFailure::Removed);
        }
        if value >= target {
            return Ok(());
        }
        let now = elapsed();
        if now >= check_device {
            if removed() {
                return Err(PollFailure::Removed);
            }
            check_device = now + Duration::from_secs(1);
        }
        if limit.is_some_and(|bound| now >= bound) {
            return Err(PollFailure::TimedOut(value));
        }
        pause();
    }
}

pub(super) fn poll_fence(fence: &ID3D12Fence, target: u64, what: &str) {
    let start = Instant::now();
    let limit = if mode() == Mode::Watchdog { bound() } else { None };
    // SAFETY: queries on the caller's live fence and the process device.
    let result = poll(
        target,
        limit,
        || unsafe { fence.GetCompletedValue() },
        || start.elapsed(),
        || super::host().is_some_and(|host| unsafe { host.device.GetDeviceRemovedReason() }.is_err()),
        || std::thread::sleep(Duration::from_millis(1)),
    );
    match result {
        Ok(()) => {}
        Err(PollFailure::Removed) => super::fail(format_args!("device removed polling {what} fence {target}")),
        Err(PollFailure::TimedOut(value)) => {
            let context = format!(
                "{what} fence at {value}, waiting for {target} exceeded LARP_CARD_WAIT_BOUND_S after {} s",
                start.elapsed().as_secs()
            );
            crate::stall::say(&context);
            super::fail(format_args!("{context}"));
        }
    }
}

#[test]
fn failed_registration_polls_one_deadline_and_rejects_removal() {
    use std::cell::Cell;
    let simulate = |values: &[u64], limit: Option<u64>, lost_at: usize| {
        let tick = Cell::new(0);
        poll(
            3,
            limit.map(Duration::from_secs),
            || values[tick.get()],
            || Duration::from_secs(tick.get() as u64),
            || tick.get() >= lost_at,
            || tick.set(tick.get() + 1),
        )
    };
    assert_eq!(simulate(&[0, 1, 3], Some(2), 99), Ok(()));
    assert_eq!(simulate(&[0, 1, 2], Some(2), 99), Err(PollFailure::TimedOut(2)));
    assert_eq!(simulate(&[0, 0, 0, 4], None, 99), Ok(()));
    assert_eq!(simulate(&[1, u64::MAX], None, 99), Err(PollFailure::Removed));
    assert_eq!(simulate(&[1, 1], None, 1), Err(PollFailure::Removed));
}

/// Waits in one-second slices so removal and a stuck GPU are recognized
/// before the title's own watchdog times out.
pub(super) fn wait(event: HANDLE, what: &str, on_slow: impl FnOnce()) {
    let mode = mode();
    let start = Instant::now();
    let bound = bound();
    let mut on_slow = Some(on_slow);
    loop {
        let slice = if mode == Mode::Watchdog {
            1000
        } else {
            INFINITE
        };
        if super::card_event_ready(event, slice, what) {
            let elapsed = start.elapsed();
            if elapsed >= Duration::from_secs(1) {
                tracing::warn!(what, ms = elapsed.as_millis() as u64, "card wait ended");
            }
            return;
        }
        // SAFETY: a plain query on the live device.
        if let Some(host) = super::host()
            && unsafe { host.device.GetDeviceRemovedReason() }.is_err()
        {
            super::fail(format_args!(
                "host GPU device removed while waiting for {what}"
            ));
        }
        let elapsed = start.elapsed();
        if bound.is_some_and(|bound| elapsed >= bound) {
            let context = format!(
                "card wait for {what} exceeded LARP_CARD_WAIT_BOUND_S after {} s, submissions started {}, finished {}",
                elapsed.as_secs(),
                super::started(),
                super::finished(),
            );
            crate::stall::say(&context);
            super::fail(format_args!("{context}"));
        }
        if elapsed >= Duration::from_secs(5)
            && let Some(on_slow) = on_slow.take()
        {
            on_slow();
        }
    }
}
