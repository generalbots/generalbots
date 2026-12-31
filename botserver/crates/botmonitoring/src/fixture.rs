//! #4756 — deterministic, idempotent, tenant/branch-scoped monitoring fixture.
//!
//! The Monitoring tile drilldown must be able to show SLO, cost and deploy
//! markers even on a fresh workspace. This module keeps one small in-memory
//! seed per `(tenant_id, branch_id)` scope. Values are derived from a stable
//! FNV-1a hash of the scope key and tile id, so:
//! * the same scope always produces the same markers (deterministic),
//! * seeding twice never duplicates or rewrites entries (idempotent),
//! * another tenant or branch never sees this scope's markers (scoped).
//!
//! The seed is a fixture, not a measurement: every marker says
//! `source: "monitoring fixture"` and carries no fabricated live status.

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Extension,
};
use botcore::shared::tenant;
use botsecurity_auth::auth_api::AuthenticatedUser;
use uuid::Uuid;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Every tile id the dashboard renders and the drilldown knows.
pub const FIXTURE_TILES: [&str; 12] = [
    "sessions",
    "messages",
    "response_time",
    "cpu",
    "memory",
    "disk",
    "postgresql",
    "valkey",
    "otterio",
    "llm",
    "qdrant",
    "vault",
];

pub const MAX_SCOPE_COMPONENT_LEN: usize = 64;
const FIXTURE_OBSERVED_AT: &str = "2026-12-20T09:00:00+00:00";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MonitoringScope {
    pub tenant_id: String,
    pub branch_id: String,
}

impl MonitoringScope {
    pub fn new(tenant_id: impl Into<String>, branch_id: impl Into<String>) -> Self {
        Self {
            tenant_id: component(tenant_id.into().as_str(), "default"),
            branch_id: component(branch_id.into().as_str(), "default"),
        }
    }

    /// Bind the verified branch to the same principal that passed middleware.
    pub(crate) fn verified(
        user: Option<&AuthenticatedUser>,
        headers: &HeaderMap,
        state: &impl crate::MonitoringState,
    ) -> Result<Self, StatusCode> {
        let user = user.filter(|u| u.is_authenticated()).ok_or(StatusCode::UNAUTHORIZED)?;
        let subject = tenant::user_id_from_request(headers).ok_or(StatusCode::FORBIDDEN)?;
        Self::for_principal(user, &subject, tenant::org_from_request(headers), |org| {
            state.fixture_branch(headers, org)
        })
    }

    fn for_principal(
        user: &AuthenticatedUser,
        subject: &str,
        org: Option<Uuid>,
        resolve_branch: impl FnOnce(Uuid) -> Option<Uuid>,
    ) -> Result<Self, StatusCode> {
        let subject = subject.trim();
        if subject.is_empty() || !user.is_authenticated() {
            return Err(StatusCode::UNAUTHORIZED);
        }
        // Match the SaaS provider's canonical_identity mapping for directory IDs.
        let id = Uuid::parse_str(subject).unwrap_or_else(|_| {
            Uuid::new_v5(&Uuid::NAMESPACE_DNS, format!("zitadel:{subject}").as_bytes())
        });
        let org = org.filter(|id| !id.is_nil()).ok_or(StatusCode::FORBIDDEN)?;
        if id != user.user_id || user.organization_id.is_some_and(|value| value != org) {
            return Err(StatusCode::FORBIDDEN);
        }
        let branch = resolve_branch(org)
            .filter(|id| !id.is_nil())
            .ok_or(StatusCode::FORBIDDEN)?;
        Ok(Self::new(org.to_string(), branch.to_string()))
    }

    pub fn key(&self) -> String {
        format!("{}::{}", self.tenant_id, self.branch_id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TileMarker {
    pub id: String,
    pub tile_id: String,
    /// `slo`, `cost` or `deploy`.
    pub kind: String,
    /// Catalog key for the marker kind label.
    pub label_key: String,
    pub value: String,
    pub target: Option<String>,
    pub detail: Option<String>,
    /// `ok`, `at-risk`, `breached` or `info`.
    pub status: String,
    pub at: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MonitoringFixture {
    pub scope: MonitoringScope,
    pub generated_at: String,
    pub markers: Vec<TileMarker>,
}

fn store() -> &'static Mutex<HashMap<String, MonitoringFixture>> {
    static STORE: OnceLock<Mutex<HashMap<String, MonitoringFixture>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Seeds a scope once. A second call returns the same fixture without touching
/// the store (idempotent).
pub fn seed(scope: &MonitoringScope) -> MonitoringFixture {
    let key = scope.key();
    let mut guard = match store().lock() {
        Ok(guard) => guard,
        Err(error) => {
            log::warn!("monitoring fixture lock poisoned: {error}");
            return build_fixture(scope);
        }
    };
    guard
        .entry(key)
        .or_insert_with(|| build_fixture(scope))
        .clone()
}

/// Returns the scope's markers for one known tile. Unknown tiles get an empty
/// marker list instead of a fabricated one.
pub fn markers_for(scope: &MonitoringScope, tile_id: &str) -> Vec<TileMarker> {
    if !FIXTURE_TILES.contains(&tile_id) {
        return Vec::new();
    }
    let fixture = seed(scope);
    fixture
        .markers
        .into_iter()
        .filter(|marker| marker.tile_id == tile_id)
        .collect()
}

/// Number of markers stored for a scope (used by idempotency tests and
/// diagnostics).
pub fn stored_marker_count(scope: &MonitoringScope) -> usize {
    match store().lock() {
        Ok(guard) => guard
            .get(&scope.key())
            .map(|fixture| fixture.markers.len())
            .unwrap_or(0),
        Err(error) => {
            log::warn!("monitoring fixture lock poisoned: {error}");
            0
        }
    }
}

/// Drops one scope from the in-memory seed (test helper).
#[cfg(test)]
pub fn forget(scope: &MonitoringScope) {
    if let Ok(mut guard) = store().lock() {
        guard.remove(&scope.key());
    }
}

/// `GET /api/monitoring/live/fixture` — returns the scope-seeded fixture so a
/// client or test can inspect the markers without opening a tile.
pub async fn fixture_snapshot<S: crate::MonitoringState>(
    State(state): State<Arc<S>>,
    headers: HeaderMap,
    user: Option<Extension<AuthenticatedUser>>,
) -> Result<axum::Json<MonitoringFixture>, StatusCode> {
    let scope = MonitoringScope::verified(user.as_deref(), &headers, state.as_ref())?;
    Ok(axum::Json(seed(&scope)))
}

/// Route fragment mounted by `botmonitoring::configure`.
pub fn routes<S: super::MonitoringState>() -> axum::Router<Arc<S>> {
    axum::Router::new().route(
        "/api/monitoring/live/fixture",
        axum::routing::get(fixture_snapshot::<S>),
    )
}

pub(crate) fn build_fixture(scope: &MonitoringScope) -> MonitoringFixture {
    let mut markers = Vec::with_capacity(FIXTURE_TILES.len() * 3);
    for tile_id in FIXTURE_TILES {
        markers.push(slo_marker(scope, tile_id));
        markers.push(cost_marker(scope, tile_id));
        markers.push(deploy_marker(scope, tile_id));
    }
    MonitoringFixture {
        scope: scope.clone(),
        generated_at: FIXTURE_OBSERVED_AT.to_string(),
        markers,
    }
}

fn slo_marker(scope: &MonitoringScope, tile_id: &str) -> TileMarker {
    let seed = stable_hash(&format!("{}:{}:slo", scope.key(), tile_id));
    let bucket = seed % 100;
    let (status, attainment) = match bucket {
        0..=4 => ("breached", 98.0 + (seed % 80) as f64 / 100.0),
        5..=19 => ("at-risk", 99.0 + (seed % 45) as f64 / 100.0),
        _ => ("ok", 99.5 + (seed % 45) as f64 / 100.0),
    };
    let detail = match tile_id {
        "response_time" => "p95 <= 500 ms · 30d",
        "postgresql" | "valkey" | "otterio" | "llm" | "qdrant" | "vault" => {
            "availability · 30d"
        }
        "cpu" | "memory" | "disk" => "usage <= 95% · 30d",
        _ => "throughput · 30d",
    };
    TileMarker {
        id: marker_id(scope, tile_id, "slo"),
        tile_id: tile_id.to_string(),
        kind: "slo".to_string(),
        label_key: "monitoring-marker-slo".to_string(),
        value: format!("{attainment:.2}%"),
        target: Some("99.9%".to_string()),
        detail: Some(detail.to_string()),
        status: status.to_string(),
        at: FIXTURE_OBSERVED_AT.to_string(),
        source: "monitoring fixture".to_string(),
    }
}

fn cost_marker(scope: &MonitoringScope, tile_id: &str) -> TileMarker {
    let seed = stable_hash(&format!("{}:{}:cost", scope.key(), tile_id));
    let hourly = 0.05 + (seed % 995) as f64 / 100.0;
    let units = 1_000 + (seed % 90_000);
    TileMarker {
        id: marker_id(scope, tile_id, "cost"),
        tile_id: tile_id.to_string(),
        kind: "cost".to_string(),
        label_key: "monitoring-marker-cost".to_string(),
        value: format!("${hourly:.2}/h"),
        target: None,
        detail: Some(format!("{units} tokens · 24h")),
        status: "info".to_string(),
        at: FIXTURE_OBSERVED_AT.to_string(),
        source: "monitoring fixture".to_string(),
    }
}

fn deploy_marker(scope: &MonitoringScope, tile_id: &str) -> TileMarker {
    let seed = stable_hash(&format!("{}:{}:deploy", scope.key(), tile_id));
    let version = option_env!("BOTSERVER_BUILD_VERSION")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(env!("CARGO_PKG_VERSION"));
    let commit = format!("{:08x}", (seed as u32) ^ 0x4756_0000);
    let minute = seed % 60;
    TileMarker {
        id: marker_id(scope, tile_id, "deploy"),
        tile_id: tile_id.to_string(),
        kind: "deploy".to_string(),
        label_key: "monitoring-marker-deploy".to_string(),
        value: format!("v{}", version.trim_start_matches('v')),
        target: None,
        detail: Some(format!("{commit} · 2026-12-20")),
        status: "info".to_string(),
        at: format!("2026-12-20T08:{minute:02}:00+00:00"),
        source: "monitoring fixture".to_string(),
    }
}

fn marker_id(scope: &MonitoringScope, tile_id: &str, kind: &str) -> String {
    let hash = stable_hash(&format!("{}:{}:{}", scope.key(), tile_id, kind));
    format!("marker-{hash:016x}")
}

fn component(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return fallback.to_string();
    }
    if trimmed.chars().count() <= MAX_SCOPE_COMPONENT_LEN {
        return trimmed.to_string();
    }

    // Keep long tenant/branch identifiers bounded without making different
    // scopes collide just because they share the same prefix.
    let suffix = format!("-{:016x}", stable_hash(trimmed));
    let prefix_len = MAX_SCOPE_COMPONENT_LEN - suffix.chars().count();
    let prefix: String = trimmed.chars().take(prefix_len).collect();
    format!("{prefix}{suffix}")
}

/// FNV-1a 64-bit — stable across builds and platforms (unlike DefaultHasher).
fn stable_hash(input: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in input.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod tests;
