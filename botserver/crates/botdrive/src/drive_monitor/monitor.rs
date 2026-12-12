use std::sync::atomic::Ordering;
use std::time::Duration;

use super::types::DriveMonitor;

/// Default polling interval for the DriveMonitor and DriveCompiler (seconds).
/// A 5s cadence saturated a core on a busy instance; 60s keeps the fallback
/// reconciliation cheap. Override with `DRIVE_MONITOR_INTERVAL`.
pub const CHECK_INTERVAL_SECS: u64 = 60;

/// True when an operator asked the Drive monitors to stop polling.
pub fn drive_monitor_disabled() -> bool {
    std::env::var("DRIVE_MONITOR_DISABLED")
        .map(|value| matches!(value.as_str(), "1" | "true" | "yes"))
        .unwrap_or(false)
}

/// True when an operator excluded this bot from polling, e.g.
/// `DRIVE_MONITOR_SKIP="noisy-bot,archive-bot"`. API reads/writes still work;
/// only the reconciliation loop stops.
pub fn drive_monitor_skipped(bot_name: &str) -> bool {
    std::env::var("DRIVE_MONITOR_SKIP")
        .map(|value| {
            value
                .split(',')
                .map(str::trim)
                .any(|entry| !entry.is_empty() && entry == bot_name)
        })
        .unwrap_or(false)
}

fn configured_interval_secs() -> u64 {
    std::env::var("DRIVE_MONITOR_INTERVAL")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value >= 5)
        .unwrap_or(CHECK_INTERVAL_SECS)
}

/// Backoff for a given number of consecutive failures.
///
/// The first four failures double the interval; from there it stays at the
/// cap so a permanently broken bucket does not hammer the object store.
#[must_use]
pub fn backoff_for_failures(failures: u32) -> Duration {
    let interval = configured_interval_secs();
    if failures == 0 {
        return Duration::from_secs(interval);
    }
    let backoff_secs = interval * (1u64 << failures.min(4)).min(300 / interval.max(1));
    Duration::from_secs(backoff_secs.min(300))
}

impl DriveMonitor {
    pub fn calculate_backoff(&self) -> Duration {
        backoff_for_failures(self.consecutive_failures.load(Ordering::Relaxed))
    }
}

#[cfg(test)]
mod backoff_tests {
    use super::*;

    #[test]
    fn a_healthy_monitor_polls_at_the_check_interval() {
        assert_eq!(
            backoff_for_failures(0),
            Duration::from_secs(CHECK_INTERVAL_SECS)
        );
    }

    #[test]
    fn each_failure_doubles_the_interval() {
        assert_eq!(backoff_for_failures(1), Duration::from_secs(120));
        assert_eq!(backoff_for_failures(2), Duration::from_secs(240));
        assert_eq!(backoff_for_failures(3), Duration::from_secs(300));
        assert_eq!(backoff_for_failures(4), Duration::from_secs(300));
    }

    #[test]
    fn the_interval_is_capped() {
        for failures in [5, 6, 10, 32, u32::MAX] {
            let backoff = backoff_for_failures(failures);
            assert!(backoff <= Duration::from_secs(300), "{failures} failures");
        }
    }

    #[test]
    fn the_interval_never_regresses_as_failures_grow() {
        let mut previous = Duration::ZERO;
        for failures in 0..12 {
            let current = backoff_for_failures(failures);
            assert!(
                current >= previous,
                "{failures} failures must not back off less than {}",
                failures.saturating_sub(1)
            );
            previous = current;
        }
    }
}
