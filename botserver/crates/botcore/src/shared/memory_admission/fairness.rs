//! Process-wide memory reservations with tenant fairness for Office work (#3717).
//!
//! [`MemoryAdmission`](super::MemoryAdmission) owns exactly one [`MemoryFairness`]
//! instance, and every Office route admits through that same gate. The two
//! properties a per-crate gate could not provide live here:
//!
//! 1. **One aggregate budget.** A permit reserves its estimated peak heap from
//!    this ledger before any importer allocates. Docs, Sheets, Slides, Drive,
//!    JSON saves and exports therefore share one budget instead of each crate
//!    reserving the same headroom independently.
//! 2. **One tenant share.** A single tenant may hold at most
//!    [`MemoryFairness::max_leases_per_tenant`] heavy leases at once, whatever
//!    mix of apps it uses. Interactive work from other tenants keeps its slots.
//!
//! A refusal is transient by construction: it happens before any work starts,
//! carries only sizes and a reason, and is retryable (the gate maps it to the
//! stable `office_busy` 429). The lock is held only for counter updates, never
//! across an await.
//!
//! Tenant identifiers are hashed before they become keys, so the ledger keeps
//! no tenant string, document name or content in memory and the snapshot
//! cannot leak one. A hash collision only merges two tenants' shares, which
//! can tighten fairness but never widen it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// Smallest tenant share; zero would refuse every attributed request.
pub const MIN_LEASES_PER_TENANT: usize = 1;

/// Why a reservation was refused. Both variants are retryable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FairnessRefusal {
    /// The aggregate in-flight peak would exceed the process budget.
    OverBudget {
        reserved_bytes: u64,
        requested_bytes: u64,
        budget_bytes: u64,
    },
    /// This tenant already holds its share of heavy leases.
    TenantShare {
        tenant_leases: usize,
        max_leases: usize,
    },
}

impl FairnessRefusal {
    /// Stable, content-free reason for the structured log.
    #[must_use]
    pub fn reason(self) -> &'static str {
        match self {
            Self::OverBudget { .. } => "aggregate_budget",
            Self::TenantShare { .. } => "tenant_share",
        }
    }

    /// A refusal happens before any work starts, so retrying later is safe.
    #[must_use]
    pub fn is_retryable(self) -> bool {
        true
    }
}

/// Content-free view of the ledger: counters only, never a tenant id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct FairnessSnapshot {
    /// Peak-heap budget shared by every Office class.
    pub budget_bytes: u64,
    /// Estimated peak heap reserved by permits currently held.
    pub reserved_peak_bytes: u64,
    /// High-water mark of [`Self::reserved_peak_bytes`] since boot.
    pub peak_reserved_bytes: u64,
    /// Permits currently holding a reservation, across every class.
    pub leases: usize,
    /// Distinct hashed tenant buckets that hold at least one lease.
    pub tenant_buckets: usize,
    /// Leases held by the busiest single tenant right now.
    pub busiest_tenant_leases: usize,
    /// Lease share one tenant may hold at the same time.
    pub max_leases_per_tenant: usize,
    /// Aggregate-budget refusals since boot.
    pub budget_refusals: u64,
    /// Per-tenant-share refusals since boot.
    pub tenant_refusals: u64,
}

#[derive(Debug, Default)]
struct LedgerState {
    /// Hashed tenant key -> leases held. The raw tenant id is never stored.
    tenants: HashMap<u64, usize>,
    reserved_peak_bytes: u64,
    peak_reserved_bytes: u64,
    leases: usize,
    budget_refusals: u64,
    tenant_refusals: u64,
}

/// The shared reservation ledger. One instance per process, owned by the
/// process-wide [`MemoryAdmission`](super::MemoryAdmission).
#[derive(Debug)]
pub struct MemoryFairness {
    budget_bytes: u64,
    max_leases_per_tenant: usize,
    state: Mutex<LedgerState>,
}

impl MemoryFairness {
    /// A ledger with a shared peak budget and a per-tenant lease share.
    #[must_use]
    pub fn new(budget_bytes: u64, max_leases_per_tenant: usize) -> Self {
        Self {
            budget_bytes,
            max_leases_per_tenant: max_leases_per_tenant.max(MIN_LEASES_PER_TENANT),
            state: Mutex::new(LedgerState::default()),
        }
    }

    #[must_use]
    pub fn budget_bytes(&self) -> u64 {
        self.budget_bytes
    }

    #[must_use]
    pub fn max_leases_per_tenant(&self) -> usize {
        self.max_leases_per_tenant
    }

    /// A poisoned lock is recovered instead of panicking: admission counters
    /// have no invariants that a panic elsewhere can corrupt beyond repair.
    fn state(&self) -> MutexGuard<'_, LedgerState> {
        match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => {
                log::error!("[office_admission] fairness ledger was poisoned; recovering");
                poisoned.into_inner()
            }
        }
    }

    /// Reserves `peak_bytes` for one operation. `tenant` is the authenticated
    /// tenant id; `None` marks unattributed internal work, bounded by the
    /// aggregate budget but not by a tenant share. The returned [`MemoryLease`]
    /// releases both on drop, on every exit path.
    pub fn reserve(
        self: &Arc<Self>,
        tenant: Option<&str>,
        peak_bytes: u64,
    ) -> Result<MemoryLease, FairnessRefusal> {
        let key = tenant.map(tenant_key);
        let mut state = self.state();

        let reserved = state.reserved_peak_bytes;
        let requested_total = reserved.saturating_add(peak_bytes);
        if requested_total > self.budget_bytes {
            state.budget_refusals = state.budget_refusals.saturating_add(1);
            return Err(FairnessRefusal::OverBudget {
                reserved_bytes: reserved,
                requested_bytes: peak_bytes,
                budget_bytes: self.budget_bytes,
            });
        }

        let held = match key {
            Some(key) => state.tenants.get(&key).copied().unwrap_or(0),
            None => 0,
        };
        if key.is_some() && held >= self.max_leases_per_tenant {
            state.tenant_refusals = state.tenant_refusals.saturating_add(1);
            return Err(FairnessRefusal::TenantShare {
                tenant_leases: held,
                max_leases: self.max_leases_per_tenant,
            });
        }

        state.reserved_peak_bytes = requested_total;
        state.peak_reserved_bytes = state.peak_reserved_bytes.max(requested_total);
        state.leases = state.leases.saturating_add(1);
        if let Some(key) = key {
            *state.tenants.entry(key).or_insert(0) += 1;
        }
        drop(state);

        Ok(MemoryLease {
            fairness: Arc::clone(self),
            tenant: key,
            peak_bytes,
        })
    }

    /// Returns one reservation to the ledger. Called only by
    /// [`MemoryLease::drop`], so a lease is released exactly once.
    fn release(&self, tenant: Option<u64>, peak_bytes: u64) {
        let mut state = self.state();
        state.reserved_peak_bytes = state.reserved_peak_bytes.saturating_sub(peak_bytes);
        state.leases = state.leases.saturating_sub(1);
        if let Some(key) = tenant {
            if let Some(held) = state.tenants.get_mut(&key) {
                *held = held.saturating_sub(1);
                if *held == 0 {
                    state.tenants.remove(&key);
                }
            }
        }
    }

    #[must_use]
    pub fn snapshot(&self) -> FairnessSnapshot {
        let state = self.state();
        FairnessSnapshot {
            budget_bytes: self.budget_bytes,
            reserved_peak_bytes: state.reserved_peak_bytes,
            peak_reserved_bytes: state.peak_reserved_bytes,
            leases: state.leases,
            tenant_buckets: state.tenants.len(),
            busiest_tenant_leases: state.tenants.values().copied().max().unwrap_or(0),
            max_leases_per_tenant: self.max_leases_per_tenant,
            budget_refusals: state.budget_refusals,
            tenant_refusals: state.tenant_refusals,
        }
    }
}

/// RAII reservation. Dropping it returns the peak bytes and the tenant lease.
#[derive(Debug)]
pub struct MemoryLease {
    fairness: Arc<MemoryFairness>,
    tenant: Option<u64>,
    peak_bytes: u64,
}

impl MemoryLease {
    /// The peak heap this lease reserved from the shared budget.
    #[must_use]
    pub fn peak_bytes(&self) -> u64 {
        self.peak_bytes
    }

    /// The hashed tenant bucket this lease was counted against, if any.
    #[must_use]
    pub fn tenant_bucket(&self) -> Option<u64> {
        self.tenant
    }
}

impl Drop for MemoryLease {
    fn drop(&mut self) {
        self.fairness.release(self.tenant, self.peak_bytes);
    }
}

/// FNV-1a over a domain separator plus the tenant id. Deliberately not a
/// cryptographic hash: the ledger only needs a stable, compact bucket, and a
/// collision tightens one bucket's share instead of widening it.
fn tenant_key(tenant: &str) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET_BASIS;
    for byte in b"office-memory-tenant\0".iter().chain(tenant.as_bytes()) {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const MIB: u64 = 1024 * 1024;

    fn ledger(budget_mib: u64, share: usize) -> Arc<MemoryFairness> {
        Arc::new(MemoryFairness::new(budget_mib * MIB, share))
    }

    #[test]
    fn one_aggregate_budget_is_shared_across_classes() {
        let fairness = ledger(128, 2);
        let held = fairness.reserve(Some("tenant-a"), 64 * MIB);
        assert!(held.is_ok(), "the first half of the budget must fit");
        assert_eq!(fairness.snapshot().reserved_peak_bytes, 64 * MIB);

        match fairness.reserve(Some("tenant-b"), 65 * MIB) {
            Err(FairnessRefusal::OverBudget {
                reserved_bytes,
                requested_bytes,
                budget_bytes,
            }) => {
                assert_eq!(reserved_bytes, 64 * MIB);
                assert_eq!(requested_bytes, 65 * MIB);
                assert_eq!(budget_bytes, 128 * MIB);
            }
            other => panic!("expected OverBudget, got {other:?}"),
        }
        assert_eq!(fairness.snapshot().budget_refusals, 1);
        assert_eq!(fairness.snapshot().reserved_peak_bytes, 64 * MIB);
    }

    #[test]
    fn a_dropped_lease_returns_both_the_bytes_and_the_tenant_slot() {
        let fairness = ledger(128, 1);
        let lease = fairness.reserve(Some("tenant-a"), 64 * MIB);
        assert!(lease.is_ok());
        assert_eq!(fairness.snapshot().leases, 1);
        assert_eq!(fairness.snapshot().tenant_buckets, 1);
        assert_eq!(fairness.snapshot().busiest_tenant_leases, 1);

        drop(lease);
        let snapshot = fairness.snapshot();
        assert_eq!(snapshot.reserved_peak_bytes, 0);
        assert_eq!(snapshot.leases, 0);
        assert_eq!(snapshot.tenant_buckets, 0);
        assert_eq!(snapshot.busiest_tenant_leases, 0);
        assert_eq!(snapshot.peak_reserved_bytes, 64 * MIB);

        // A later, smaller lease never lowers the high-water mark.
        let smaller = fairness.reserve(Some("tenant-a"), 32 * MIB);
        assert!(smaller.is_ok());
        assert_eq!(fairness.snapshot().peak_reserved_bytes, 64 * MIB);
        assert_eq!(fairness.snapshot().reserved_peak_bytes, 32 * MIB);
    }

    #[test]
    fn one_tenant_cannot_hold_more_than_its_share() {
        let fairness = ledger(256, 2);
        let first = fairness.reserve(Some("tenant-a"), MIB);
        let second = fairness.reserve(Some("tenant-a"), MIB);
        assert!(first.is_ok());
        assert!(second.is_ok());

        match fairness.reserve(Some("tenant-a"), MIB) {
            Err(FairnessRefusal::TenantShare {
                tenant_leases,
                max_leases,
            }) => {
                assert_eq!(tenant_leases, 2);
                assert_eq!(max_leases, 2);
            }
            other => panic!("expected TenantShare, got {other:?}"),
        }
        assert_eq!(fairness.snapshot().tenant_refusals, 1);
        assert_eq!(
            MemoryFairness::new(MIB, 0).max_leases_per_tenant(),
            MIN_LEASES_PER_TENANT
        );

        // A different tenant is unaffected by the first tenant's share.
        assert!(fairness.reserve(Some("tenant-b"), MIB).is_ok());
        assert_eq!(fairness.snapshot().tenant_buckets, 2);
    }

    #[test]
    fn unattributed_work_is_bounded_only_by_the_aggregate_budget() {
        let fairness = ledger(16, 1);
        let mut held = Vec::new();
        for _ in 0..4 {
            match fairness.reserve(None, 4 * MIB) {
                Ok(lease) => held.push(lease),
                Err(other) => panic!("unattributed work must fit until the budget, got {other:?}"),
            }
        }
        assert_eq!(fairness.snapshot().leases, 4);
        assert_eq!(fairness.snapshot().tenant_buckets, 0);
        assert!(fairness.reserve(None, MIB).is_err(), "budget is exhausted");
        drop(held);
        assert_eq!(fairness.snapshot().reserved_peak_bytes, 0);
    }

    #[test]
    fn zero_peak_leases_still_count_against_the_tenant_share() {
        let fairness = ledger(64, 1);
        let lease = fairness.reserve(Some("tenant-a"), 0);
        assert!(lease.is_ok(), "a zero-byte lease must be admitted");
        assert!(
            fairness.reserve(Some("tenant-a"), 0).is_err(),
            "a zero-byte lease still occupies the tenant share"
        );
        drop(lease);
        assert!(fairness.reserve(Some("tenant-a"), 0).is_ok());
    }

    #[test]
    fn concurrent_reservations_never_exceed_the_budget() {
        let fairness = ledger(100, 4);
        let held = fairness.reserve(None, 60 * MIB);
        assert!(held.is_ok(), "the first lease must fit");
        let refusals = AtomicUsize::new(0);

        std::thread::scope(|scope| {
            for _ in 0..8 {
                let fairness = Arc::clone(&fairness);
                let refusals = &refusals;
                scope.spawn(move || {
                    if fairness.reserve(None, 60 * MIB).is_err() {
                        refusals.fetch_add(1, Ordering::Relaxed);
                    }
                });
            }
        });

        assert_eq!(refusals.load(Ordering::Relaxed), 8);
        assert_eq!(fairness.snapshot().reserved_peak_bytes, 60 * MIB);
        assert_eq!(fairness.snapshot().leases, 1);
        drop(held);
        assert_eq!(fairness.snapshot().reserved_peak_bytes, 0);
        assert_eq!(fairness.snapshot().leases, 0);
    }

    #[test]
    fn tenant_ids_are_hashed_and_never_serialized() {
        let secret = "tenant-acme-corp-007";
        let fairness = ledger(64, 1);
        let lease = fairness.reserve(Some(secret), MIB);
        assert!(lease.is_ok());

        let serialized = serde_json::to_string(&fairness.snapshot())
            .expect("a numeric fairness snapshot always serializes");
        assert!(
            !serialized.contains(secret),
            "the snapshot leaked the tenant id: {serialized}"
        );

        assert_eq!(tenant_key(secret), tenant_key(secret));
        assert_ne!(tenant_key("tenant-a"), tenant_key("tenant-b"));
        let bucket = match &lease {
            Ok(lease) => lease.tenant_bucket(),
            Err(_) => None,
        };
        assert_eq!(bucket, Some(tenant_key(secret)));
    }

    #[test]
    fn every_refusal_is_retryable_and_carries_a_stable_reason() {
        let over = FairnessRefusal::OverBudget {
            reserved_bytes: 1,
            requested_bytes: 2,
            budget_bytes: 1,
        };
        let share = FairnessRefusal::TenantShare {
            tenant_leases: 2,
            max_leases: 2,
        };
        assert_eq!(over.reason(), "aggregate_budget");
        assert_eq!(share.reason(), "tenant_share");
        assert!(over.is_retryable());
        assert!(share.is_retryable());
    }
}
