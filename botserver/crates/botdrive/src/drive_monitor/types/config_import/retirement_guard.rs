//! Fleet-safety checks for retiring the legacy `config.csv` shim.
//!
//! A per-bot import marker proves one bot completed migration. It does not
//! prove that every deployed bot has been observed. This module deliberately
//! keeps that distinction explicit so a future shim removal cannot turn an
//! unobserved deployment into silent data loss.

/// The durable state recorded for one bot's migration attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MigrationState {
    /// No attempt has completed for this bot (including an unseen bot).
    Unknown,
    /// An import is in progress or will be retried.
    Pending,
    /// The import completed and the durable completion marker was written.
    Complete,
    /// An attempt failed and must remain retryable.
    Failed,
}

/// Decode the durable status value emitted by the importer.
///
/// Missing, empty, or future values deliberately become `Unknown`: telemetry
/// is an observation used to decide whether the compatibility shim may be
/// removed, so an unrecognised value must never make retirement look safe.
pub fn migration_state(value: Option<&str>) -> MigrationState {
    match value.map(str::trim) {
        Some("complete") => MigrationState::Complete,
        Some("pending") => MigrationState::Pending,
        Some("failed") => MigrationState::Failed,
        _ => MigrationState::Unknown,
    }
}

/// Return true only when every observed bot has a durable completion marker
/// and at least one bot was observed. Empty inventories are intentionally not
/// safe: an empty scan is not evidence that no old deployment exists.
pub fn retirement_allowed(states: impl IntoIterator<Item = MigrationState>) -> bool {
    let mut observed = false;
    for state in states {
        observed = true;
        if state != MigrationState::Complete {
            return false;
        }
    }
    observed
}

#[cfg(test)]
mod tests {
    use super::{migration_state, retirement_allowed, MigrationState};

    #[test]
    fn durable_status_decoding_fails_closed() {
        assert_eq!(migration_state(Some("complete")), MigrationState::Complete);
        assert_eq!(migration_state(Some(" pending ")), MigrationState::Pending);
        assert_eq!(migration_state(Some("failed")), MigrationState::Failed);
        for value in [None, Some(""), Some("unknown"), Some("COMPLETE")] {
            assert_eq!(migration_state(value), MigrationState::Unknown);
        }
    }

    #[test]
    fn empty_inventory_is_not_proof() {
        assert!(!retirement_allowed([]));
    }

    #[test]
    fn unknown_pending_and_failed_states_block_retirement() {
        for state in [
            MigrationState::Unknown,
            MigrationState::Pending,
            MigrationState::Failed,
        ] {
            assert!(!retirement_allowed([MigrationState::Complete, state]));
        }
    }

    #[test]
    fn all_completed_observations_allow_retirement() {
        assert!(retirement_allowed([
            MigrationState::Complete,
            MigrationState::Complete,
        ]));
    }
}
