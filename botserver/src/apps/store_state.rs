//! Tenant/branch-scoped App Store state (#4777).
//!
//! The store keeps popularity counters and per-user install/pin membership in
//! one process-local service. Every read and write resolves through a
//! [`StoreScope`] (tenant + branch) and a verified user id, so one branch never
//! observes or mutates another branch's popularity ranking or launcher layout.
//!
//! Fresh scopes receive a deterministic, idempotent fixture seed: the same
//! tenant/branch always starts with the same popularity counts, and repeated
//! seeding never inflates them. Install/remove/pin operations are idempotent as
//! well, so a retried request cannot double-count popularity.

use crate::security::auth_api::types::AuthenticatedUser;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, OnceLock};
use uuid::Uuid;

/// Tenant/branch partition of the store state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct StoreScope {
    pub tenant_id: Uuid,
    pub branch_id: Uuid,
}

impl StoreScope {
    pub fn new(tenant_id: Uuid, branch_id: Uuid) -> Self {
        Self {
            tenant_id,
            branch_id,
        }
    }

    /// Resolve the scope from the verified principal. Desktop-local and
    /// anonymous principals use the nil tenant/branch, matching the rest of
    /// the server's single-scope fallback behaviour.
    pub fn from_user(user: Option<&AuthenticatedUser>) -> Self {
        let Some(user) = user else {
            return Self::default();
        };
        let tenant_id = user.organization_id.unwrap_or_else(Uuid::nil);
        let branch_id = user
            .metadata
            .get("branch_id")
            .and_then(|value| Uuid::parse_str(value).ok())
            .unwrap_or_else(Uuid::nil);
        Self {
            tenant_id,
            branch_id,
        }
    }
}

/// Result of one install/remove/pin mutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreChange {
    pub installs: u64,
    pub pinned: bool,
    pub changed: bool,
}

/// Read-only snapshot of the caller's scope for API responses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreSnapshot {
    pub installs: BTreeMap<String, u64>,
    pub installed: Vec<String>,
    pub pinned: Vec<String>,
}

/// Deterministic fixture popularity per app. The scope salt varies the counts
/// between tenants/branches while keeping each scope stable across boots.
const STORE_FIXTURE_INSTALLS: &[(&str, u64)] = &[
    ("chat", 18),
    ("drive", 12),
    ("calendar", 9),
    ("docs", 7),
];

fn fixture_salt(scope: StoreScope, app_id: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in scope
        .tenant_id
        .as_bytes()
        .iter()
        .chain(scope.branch_id.as_bytes().iter())
        .chain(app_id.as_bytes().iter())
    {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Deterministic fixture counts for a scope. Calling it repeatedly returns the
/// exact same values; different tenants or branches get distinct counts.
pub fn fixture_installs(scope: StoreScope) -> Vec<(String, u64)> {
    STORE_FIXTURE_INSTALLS
        .iter()
        .map(|(app_id, base)| {
            let variation = fixture_salt(scope, app_id) % 5;
            ((*app_id).to_string(), base.saturating_add(variation))
        })
        .collect()
}

#[derive(Default)]
struct ScopeState {
    installs: BTreeMap<String, u64>,
    installed_by_user: HashMap<Uuid, BTreeSet<String>>,
    pinned_by_user: HashMap<Uuid, BTreeSet<String>>,
}

impl ScopeState {
    /// Idempotent fixture seed: existing counters (including user-installed
    /// ones) are never overwritten or incremented again.
    fn seed(&mut self, scope: StoreScope) {
        for (app_id, count) in fixture_installs(scope) {
            self.installs.entry(app_id).or_insert(count);
        }
    }
}

/// Process-wide store state partitioned by [`StoreScope`].
#[derive(Default)]
pub struct StoreState {
    scopes: Mutex<BTreeMap<StoreScope, ScopeState>>,
}

impl StoreState {
    pub fn new() -> Self {
        Self::default()
    }

    fn with_scope<R>(
        &self,
        scope: StoreScope,
        action: impl FnOnce(&mut ScopeState) -> R,
    ) -> R {
        let mut guard = match self.scopes.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let state = guard.entry(scope).or_default();
        state.seed(scope);
        action(state)
    }

    pub fn install(&self, scope: StoreScope, user_id: Uuid, app_id: &str) -> StoreChange {
        self.with_scope(scope, |state| {
            let inserted = state
                .installed_by_user
                .entry(user_id)
                .or_default()
                .insert(app_id.to_string());
            if inserted {
                let count = state.installs.entry(app_id.to_string()).or_insert(0);
                *count = count.saturating_add(1);
            }
            let pinned = state
                .pinned_by_user
                .get(&user_id)
                .is_some_and(|pins| pins.contains(app_id));
            StoreChange {
                installs: state.installs.get(app_id).copied().unwrap_or(0),
                pinned,
                changed: inserted,
            }
        })
    }

    pub fn uninstall(&self, scope: StoreScope, user_id: Uuid, app_id: &str) -> StoreChange {
        self.with_scope(scope, |state| {
            let removed = state
                .installed_by_user
                .get_mut(&user_id)
                .is_some_and(|installed| installed.remove(app_id));
            if removed {
                if let Some(count) = state.installs.get_mut(app_id) {
                    *count = count.saturating_sub(1);
                }
                if let Some(pins) = state.pinned_by_user.get_mut(&user_id) {
                    pins.remove(app_id);
                }
            }
            let pinned = state
                .pinned_by_user
                .get(&user_id)
                .is_some_and(|pins| pins.contains(app_id));
            StoreChange {
                installs: state.installs.get(app_id).copied().unwrap_or(0),
                pinned,
                changed: removed,
            }
        })
    }

    /// Pin or unpin an app for one user. `pinned = None` toggles the current
    /// state, keeping the endpoint idempotent for explicit retries.
    pub fn set_pinned(
        &self,
        scope: StoreScope,
        user_id: Uuid,
        app_id: &str,
        pinned: Option<bool>,
    ) -> StoreChange {
        self.with_scope(scope, |state| {
            let current = state
                .pinned_by_user
                .get(&user_id)
                .is_some_and(|pins| pins.contains(app_id));
            let next = pinned.unwrap_or(!current);
            let pins = state.pinned_by_user.entry(user_id).or_default();
            if next {
                pins.insert(app_id.to_string());
            } else {
                pins.remove(app_id);
            }
            StoreChange {
                installs: state.installs.get(app_id).copied().unwrap_or(0),
                pinned: next,
                changed: next != current,
            }
        })
    }

    pub fn snapshot(&self, scope: StoreScope, user_id: Uuid) -> StoreSnapshot {
        self.with_scope(scope, |state| {
            let installed = state
                .installed_by_user
                .get(&user_id)
                .map(|items| items.iter().cloned().collect::<Vec<_>>())
                .unwrap_or_default();
            let pinned = state
                .pinned_by_user
                .get(&user_id)
                .map(|items| items.iter().cloned().collect::<Vec<_>>())
                .unwrap_or_default();
            StoreSnapshot {
                installs: state.installs.clone(),
                installed,
                pinned,
            }
        })
    }

    /// Popularity ranking for a scope (seeded when first read).
    pub fn stats(&self, scope: StoreScope) -> BTreeMap<String, u64> {
        self.with_scope(scope, |state| state.installs.clone())
    }

    /// Explicit idempotent seed for a scope; safe to call at boot/startup.
    pub fn seed_scope(&self, scope: StoreScope) {
        self.with_scope(scope, |_| ());
    }
}

static STORE_STATE: OnceLock<Arc<StoreState>> = OnceLock::new();

/// Shared store state used by the HTTP handlers.
pub fn store_state() -> Arc<StoreState> {
    STORE_STATE
        .get_or_init(|| Arc::new(StoreState::new()))
        .clone()
}

#[cfg(test)]
mod tests {
    use super::{
        fixture_installs, store_state, StoreScope, StoreState,
    };
    use uuid::Uuid;

    fn scope(tenant: u128, branch: u128) -> StoreScope {
        StoreScope::new(Uuid::from_u128(tenant), Uuid::from_u128(branch))
    }

    #[test]
    fn fixture_seed_is_deterministic_and_idempotent() {
        let state = StoreState::new();
        let tenant = scope(11, 22);
        state.seed_scope(tenant);
        let first = state.stats(tenant);
        state.seed_scope(tenant);
        state.seed_scope(tenant);
        let second = state.stats(tenant);
        assert_eq!(first, second, "seed must be idempotent");
        let expected: std::collections::BTreeMap<String, u64> =
            fixture_installs(tenant).into_iter().collect();
        assert_eq!(first, expected);
        assert!(!first.is_empty(), "fixture must expose popular apps");
    }

    #[test]
    fn fixture_seed_is_tenant_and_branch_scoped() {
        let state = StoreState::new();
        let a = scope(1, 10);
        let other_branch = scope(1, 11);
        let other_tenant = scope(2, 10);
        let a_stats = state.stats(a);
        let branch_stats = state.stats(other_branch);
        let tenant_stats = state.stats(other_tenant);
        assert_ne!(a_stats, branch_stats, "branch must isolate seed counts");
        assert_ne!(a_stats, tenant_stats, "tenant must isolate seed counts");
    }

    #[test]
    fn install_remove_pin_are_idempotent_and_scoped() {
        let state = StoreState::new();
        let a = scope(1, 10);
        let b = scope(1, 11);
        let user = Uuid::from_u128(99);
        let other_user = Uuid::from_u128(100);
        let baseline = state
            .stats(a)
            .get("chat")
            .copied()
            .unwrap_or_default();

        let installed = state.install(a, user, "chat");
        assert!(installed.changed);
        assert_eq!(installed.installs, baseline.saturating_add(1));
        let retried = state.install(a, user, "chat");
        assert!(!retried.changed, "repeat install must not double count");
        assert_eq!(retried.installs, installed.installs);

        let pinned = state.set_pinned(a, user, "chat", Some(true));
        assert!(pinned.pinned);
        assert!(state.snapshot(a, user).pinned.contains(&"chat".to_string()));
        assert!(!state.snapshot(b, user).pinned.contains(&"chat".to_string()));
        assert!(state.snapshot(a, other_user).installed.is_empty());

        let removed = state.uninstall(a, user, "chat");
        assert!(removed.changed);
        assert_eq!(removed.installs, baseline);
        assert!(!removed.pinned, "removing an app also clears its pin");
        let removed_again = state.uninstall(a, user, "chat");
        assert!(!removed_again.changed);
        assert_eq!(removed_again.installs, baseline);
    }

    #[test]
    fn global_state_is_shared() {
        let first = store_state();
        let second = store_state();
        assert!(std::sync::Arc::ptr_eq(&first, &second));
    }
}
