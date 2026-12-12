//! Per-account retry backoff for the IMAP sync worker (#3338).
//!
//! A refused mailbox used to be retried on every sync pass, filling the log
//! and burning CPU. Failures now wait out an exponential delay and a repeated
//! failure parks the account for the cap instead of hammering the server.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// First retry delay after a failed mailbox connection. It matches the sync
/// pass interval, so a broken mailbox is retried at most once per pass
/// instead of on every pass while the delay is still short.
const BASE_BACKOFF_SECS: u64 = 300;

/// A repeatedly failing account is parked for this long before another
/// attempt; this is the circuit breaker that stopped the retry storm.
pub(crate) const MAX_BACKOFF_SECS: u64 = 1800;

/// Consecutive failures after which the account is treated as broken.
pub(crate) const CIRCUIT_OPEN_AFTER: u32 = 5;

pub(crate) struct AccountBackoff {
    failures: u32,
    next_attempt: Instant,
}

fn backoff_state() -> &'static Mutex<HashMap<Uuid, AccountBackoff>> {
    static STATE: OnceLock<Mutex<HashMap<Uuid, AccountBackoff>>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn with_backoff_state<T>(f: impl FnOnce(&mut HashMap<Uuid, AccountBackoff>) -> T) -> T {
    match backoff_state().lock() {
        Ok(mut state) => f(&mut state),
        // A previous holder panicked; the map itself is still usable.
        Err(poisoned) => f(&mut poisoned.into_inner()),
    }
}

/// Exponential delay for `failures` consecutive errors, capped at
/// [`MAX_BACKOFF_SECS`]. The first failure waits [`BASE_BACKOFF_SECS`].
fn backoff_delay(failures: u32) -> Duration {
    let exponent = failures.saturating_sub(1).min(16);
    let secs = BASE_BACKOFF_SECS.saturating_mul(1u64 << exponent);
    Duration::from_secs(secs.min(MAX_BACKOFF_SECS))
}

pub(crate) fn is_due(account_id: Uuid, now: Instant) -> bool {
    with_backoff_state(|state| match state.get(&account_id) {
        Some(entry) => entry.next_attempt <= now,
        None => true,
    })
}

pub(crate) fn record_failure(account_id: Uuid, now: Instant) -> (u32, Duration) {
    with_backoff_state(|state| {
        let entry = state.entry(account_id).or_insert(AccountBackoff {
            failures: 0,
            next_attempt: now,
        });
        entry.failures = entry.failures.saturating_add(1);
        let delay = backoff_delay(entry.failures);
        entry.next_attempt = now + delay;
        (entry.failures, delay)
    })
}

pub(crate) fn record_success(account_id: Uuid) {
    with_backoff_state(|state| {
        state.remove(&account_id);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_failure_waits_the_base_delay() {
        assert_eq!(backoff_delay(1), Duration::from_secs(BASE_BACKOFF_SECS));
    }

    #[test]
    fn each_failure_doubles_the_delay_until_the_cap() {
        assert_eq!(backoff_delay(2), Duration::from_secs(600));
        assert_eq!(backoff_delay(3), Duration::from_secs(1200));
        assert_eq!(backoff_delay(4), Duration::from_secs(MAX_BACKOFF_SECS));
        assert_eq!(backoff_delay(5), Duration::from_secs(MAX_BACKOFF_SECS));
    }

    #[test]
    fn the_delay_never_exceeds_the_cap() {
        for failures in [8, 20, 100, u32::MAX] {
            assert!(backoff_delay(failures) <= Duration::from_secs(MAX_BACKOFF_SECS));
        }
    }

    #[test]
    fn an_account_is_due_before_any_failure_and_parked_after_one() {
        let account = Uuid::new_v4();
        let now = Instant::now();
        assert!(is_due(account, now));

        record_failure(account, now);
        assert!(!is_due(account, now));
        assert!(is_due(
            account,
            now + Duration::from_secs(BASE_BACKOFF_SECS + 1)
        ));

        record_success(account);
        assert!(is_due(account, now));
    }
}
