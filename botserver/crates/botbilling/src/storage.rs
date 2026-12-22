//! Per-organization storage quota policy (#4646).
//!
//! The plan catalog (`default_product_config` + `quotas::resolve_plan`) is the
//! single source of truth for `storage_mb` limits. This module keeps the pure
//! arithmetic and plan/subscription mapping testable without a database while
//! the Drive ledger (`botdrive::storage_ledger`) performs the atomic SQL
//! reservation against it.

use crate::plans::infer_plan_id_from_recurring;
use crate::quotas::resolve_plan;
use crate::LimitValue;

/// Bytes in one plan-catalog megabyte.
pub const STORAGE_BYTES_PER_MB: u64 = 1024 * 1024;
/// Free plan storage ceiling (20 MB).
pub const FREE_STORAGE_BYTES: u64 = 20 * STORAGE_BYTES_PER_MB;
/// Standard (`shared`) plan storage ceiling (50 GB).
pub const STANDARD_STORAGE_BYTES: u64 = 50 * 1024 * STORAGE_BYTES_PER_MB;

/// Result of attempting to reserve bytes against an organization's plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageReservationOutcome {
    Allowed {
        used_bytes: u64,
        reserved_bytes: u64,
        requested_bytes: u64,
        limit_bytes: Option<u64>,
        remaining_bytes: Option<u64>,
    },
    Exceeded {
        used_bytes: u64,
        reserved_bytes: u64,
        requested_bytes: u64,
        limit_bytes: u64,
    },
}

impl StorageReservationOutcome {
    pub fn is_allowed(&self) -> bool {
        matches!(self, Self::Allowed { .. })
    }
}

/// Convert a plan `storage_mb` value into bytes without overflowing u64.
pub fn storage_bytes_from_mb(storage_mb: u64) -> u64 {
    storage_mb.saturating_mul(STORAGE_BYTES_PER_MB)
}

/// Resolve the effective plan id and storage byte limit from the catalog.
///
/// Unknown or missing plan ids fail closed to Free. The byte limit is
/// `LimitValue::Limited` for Free/Standard and `Unlimited` for Private Cloud.
pub fn storage_limit_for_plan(plan_id: Option<&str>) -> (String, LimitValue) {
    let (key, limits) = resolve_plan(plan_id);
    (key, limits.storage_bytes)
}

/// Resolve the storage limit directly from a legacy `billing_recurring` row
/// (`description` + `amount`), the same persisted fields bot creation uses.
/// Missing subscriptions fail closed to Free.
pub fn storage_limit_from_subscription(
    description: Option<&str>,
    amount_minor: u64,
) -> (String, LimitValue) {
    let inferred = infer_plan_id_from_recurring(description, amount_minor);
    storage_limit_for_plan(Some(&inferred))
}

/// Pure reservation check. `used_bytes` is committed live storage and
/// `reserved_bytes` is in-flight upload reservations. Exactly reaching the cap
/// is allowed; one byte over is refused. Unlimited plans always allow.
pub fn evaluate_storage_reservation(
    used_bytes: u64,
    reserved_bytes: u64,
    requested_bytes: u64,
    limit: LimitValue,
) -> StorageReservationOutcome {
    let occupied = used_bytes.saturating_add(reserved_bytes);
    match limit {
        LimitValue::Unlimited => StorageReservationOutcome::Allowed {
            used_bytes,
            reserved_bytes,
            requested_bytes,
            limit_bytes: None,
            remaining_bytes: None,
        },
        LimitValue::Limited(limit_bytes) => {
            let needed = occupied.saturating_add(requested_bytes);
            if needed > limit_bytes {
                StorageReservationOutcome::Exceeded {
                    used_bytes,
                    reserved_bytes,
                    requested_bytes,
                    limit_bytes,
                }
            } else {
                StorageReservationOutcome::Allowed {
                    used_bytes,
                    reserved_bytes,
                    requested_bytes,
                    limit_bytes: Some(limit_bytes),
                    remaining_bytes: Some(limit_bytes.saturating_sub(needed)),
                }
            }
        }
    }
}

/// Ensures a plan key has a non-empty byte limit before a ledger is written.
/// Returns `None` only for the genuinely unlimited Private Cloud tier.
pub fn plan_limit_bytes(plan_id: &str) -> Option<u64> {
    let (key, limits) = resolve_plan(Some(plan_id));
    if key == "private-cloud" {
        return None;
    }
    match limits.storage_bytes {
        LimitValue::Unlimited => None,
        LimitValue::Limited(bytes) => Some(bytes),
    }
}

/// Checks that a freshly resolved key is one of the catalog tiers; used by
/// defensive callers that must not treat an unknown value as unlimited.
pub fn known_plan_key(plan_id: Option<&str>) -> String {
    let (key, _) = resolve_plan(plan_id);
    key
}

/// Pure in-memory ledger state used by concurrency and release tests. The
/// production implementation performs the same transitions under a row lock.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StorageLedgerTotals {
    pub used_bytes: u64,
    pub reserved_bytes: u64,
}

impl StorageLedgerTotals {
    pub fn reserve(
        &mut self,
        requested_bytes: u64,
        limit: LimitValue,
    ) -> StorageReservationOutcome {
        let outcome = evaluate_storage_reservation(
            self.used_bytes,
            self.reserved_bytes,
            requested_bytes,
            limit,
        );
        if outcome.is_allowed() {
            self.reserved_bytes = self.reserved_bytes.saturating_add(requested_bytes);
        }
        outcome
    }

    pub fn commit(&mut self, reserved_bytes: u64) {
        self.reserved_bytes = self.reserved_bytes.saturating_sub(reserved_bytes);
        self.used_bytes = self.used_bytes.saturating_add(reserved_bytes);
    }

    pub fn abort(&mut self, reserved_bytes: u64) {
        self.reserved_bytes = self.reserved_bytes.saturating_sub(reserved_bytes);
    }

    pub fn release(&mut self, bytes: u64) {
        self.used_bytes = self.used_bytes.saturating_sub(bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tokio::sync::Mutex;

    #[test]
    fn free_plan_is_twenty_megabytes_and_standard_is_fifty_gigabytes() {
        let (free_key, free_limit) = storage_limit_for_plan(Some("free"));
        assert_eq!(free_key, "free");
        assert_eq!(free_limit, LimitValue::Limited(20 * 1024 * 1024));
        assert_eq!(FREE_STORAGE_BYTES, 20 * 1024 * 1024);

        let (standard_key, standard_limit) = storage_limit_from_subscription(
            Some("Standard"),
            0,
        );
        assert_eq!(standard_key, "shared");
        assert_eq!(
            standard_limit,
            LimitValue::Limited(50 * 1024 * 1024 * 1024)
        );
        assert_eq!(STANDARD_STORAGE_BYTES, 50 * 1024 * 1024 * 1024);

        let (paid_key, paid_limit) =
            storage_limit_from_subscription(None, 399);
        assert_eq!(paid_key, "shared");
        assert_eq!(paid_limit, LimitValue::Limited(STANDARD_STORAGE_BYTES));
    }

    #[test]
    fn private_cloud_and_unknown_plan_fail_closed_on_missing_plan() {
        let (private_key, private_limit) = storage_limit_from_subscription(
            Some("Private Cloud"),
            0,
        );
        assert_eq!(private_key, "private-cloud");
        assert_eq!(private_limit, LimitValue::Unlimited);

        let (missing_key, missing_limit) = storage_limit_for_plan(None);
        assert_eq!(missing_key, "free");
        assert_eq!(missing_limit, LimitValue::Limited(FREE_STORAGE_BYTES));

        let (unknown_key, unknown_limit) = storage_limit_for_plan(Some("nonsense"));
        assert_eq!(unknown_key, "free");
        assert_eq!(unknown_limit, LimitValue::Limited(FREE_STORAGE_BYTES));
    }

    #[test]
    fn boundary_is_exact_and_one_byte_over_is_refused() {
        let limit = LimitValue::Limited(FREE_STORAGE_BYTES);
        let exact = evaluate_storage_reservation(0, 0, FREE_STORAGE_BYTES, limit);
        assert!(exact.is_allowed());
        match exact {
            StorageReservationOutcome::Allowed { remaining_bytes, .. } => {
                assert_eq!(remaining_bytes, Some(0));
            }
            _ => panic!("exact boundary must be allowed"),
        }

        let over = evaluate_storage_reservation(0, 0, FREE_STORAGE_BYTES + 1, limit);
        assert!(matches!(
            over,
            StorageReservationOutcome::Exceeded {
                limit_bytes,
                requested_bytes,
                ..
            } if limit_bytes == FREE_STORAGE_BYTES && requested_bytes == FREE_STORAGE_BYTES + 1
        ));
    }

    #[test]
    fn standard_fifty_gigabytes_has_the_same_exact_boundary() {
        let limit = LimitValue::Limited(STANDARD_STORAGE_BYTES);
        assert!(evaluate_storage_reservation(
            STANDARD_STORAGE_BYTES - 1,
            0,
            1,
            limit
        )
        .is_allowed());
        assert!(!evaluate_storage_reservation(
            STANDARD_STORAGE_BYTES,
            0,
            1,
            limit
        )
        .is_allowed());
        // Private Cloud is unlimited, not a 50 GB alias.
        assert!(evaluate_storage_reservation(
            STANDARD_STORAGE_BYTES * 10,
            0,
            STANDARD_STORAGE_BYTES,
            LimitValue::Unlimited
        )
        .is_allowed());
    }

    #[test]
    fn overwrite_replacement_only_charges_the_net_delta() {
        // Free plan with 20 MB - 100 B used; replacing a 100 B file with 200 B
        // charges only 100 B (exact boundary) and never the full 200 B.
        let limit = LimitValue::Limited(FREE_STORAGE_BYTES);
        let used = FREE_STORAGE_BYTES - 100;
        let delta = 100u64;
        assert!(evaluate_storage_reservation(used, 0, delta, limit).is_allowed());
        assert!(!evaluate_storage_reservation(used, 0, 101, limit).is_allowed());
    }

    #[test]
    fn pending_reservations_count_toward_the_cap() {
        let limit = LimitValue::Limited(100);
        let first = evaluate_storage_reservation(0, 60, 40, limit);
        assert!(first.is_allowed());
        let second = evaluate_storage_reservation(0, 60, 41, limit);
        assert!(!second.is_allowed());
    }

    #[test]
    fn unlimited_plan_ignores_cap_but_never_overflows() {
        let limit = LimitValue::Unlimited;
        assert!(evaluate_storage_reservation(u64::MAX, u64::MAX, 10, limit).is_allowed());
        assert!(evaluate_storage_reservation(1 << 40, 0, 1 << 40, limit).is_allowed());
    }

    #[test]
    fn ledger_release_and_abort_return_bytes_to_the_cap() {
        let limit = LimitValue::Limited(100);
        let mut ledger = StorageLedgerTotals::default();
        assert!(ledger.reserve(80, limit).is_allowed());
        assert!(!ledger.reserve(30, limit).is_allowed());
        ledger.commit(80);
        assert_eq!(ledger.used_bytes, 80);
        assert_eq!(ledger.reserved_bytes, 0);

        ledger.release(50);
        assert_eq!(ledger.used_bytes, 30);
        assert!(ledger.reserve(70, limit).is_allowed());
        ledger.abort(70);
        assert_eq!(ledger.reserved_bytes, 0);
        assert_eq!(ledger.used_bytes, 30);
        // Releasing more than used clamps at zero.
        ledger.release(1_000);
        assert_eq!(ledger.used_bytes, 0);
    }

    #[tokio::test]
    async fn concurrent_reservations_cannot_overshoot_free_cap() {
        let ledger = Arc::new(Mutex::new(StorageLedgerTotals::default()));
        let limit = LimitValue::Limited(FREE_STORAGE_BYTES);
        let chunk = 64 * 1024u64;
        let callers = 400usize; // 25 MB requested against a 20 MB cap
        let mut handles = Vec::with_capacity(callers);
        for _ in 0..callers {
            let ledger = Arc::clone(&ledger);
            handles.push(tokio::spawn(async move {
                let mut guard = ledger.lock().await;
                guard.reserve(chunk, limit).is_allowed()
            }));
        }
        let mut admitted = 0usize;
        for handle in handles {
            if let Ok(true) = handle.await {
                admitted += 1;
            }
        }
        let expected = (FREE_STORAGE_BYTES / chunk) as usize;
        assert_eq!(admitted, expected);
        assert!(admitted as u64 * chunk <= FREE_STORAGE_BYTES);
        let guard = ledger.lock().await;
        assert_eq!(guard.reserved_bytes, admitted as u64 * chunk);
        assert_eq!(guard.used_bytes, 0);
    }
}
