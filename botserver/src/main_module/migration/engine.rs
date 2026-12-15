//! Shared, source-independent migration job primitives.
//!
//! Persistence and provider adapters can use these types without coupling the
//! job contract to a particular source. The importer in this module remains a
//! separate bundle workflow; these types define the lifecycle for the
//! organization migration engine.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    GbReference,
    GbOrg,
    M365,
    Google,
    LegacyXrm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    Identity,
    Mail,
    File,
    Calendar,
    Contact,
    KnowledgeBase,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Draft,
    Discovering,
    Mapped,
    DryRun,
    Seeding,
    PauseRequested,
    Paused,
    Delta,
    Cutover,
    Verifying,
    Done,
    Failed,
    RolledBack,
}

impl JobState {
    /// Enforce only forward lifecycle transitions, plus the explicit
    /// operational pause, failure, and rollback transitions.
    pub fn can_transition_to(self, next: Self) -> bool {
        use JobState::*;
        matches!(
            (self, next),
            (Draft, Discovering)
                | (Discovering, Mapped)
                | (Mapped, DryRun)
                | (DryRun, Seeding)
                | (Seeding, Delta)
                | (Delta, Cutover)
                | (Cutover, Verifying)
                | (Verifying, Done)
                | (
                    Draft | Discovering | Mapped | DryRun | Seeding | Delta | Cutover | Verifying,
                    Failed
                )
                | (Seeding | Delta, RolledBack)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationItemStatus {
    Pending,
    Skipped,
    Done,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobCounters {
    pub discovered: u64,
    pub pending: u64,
    pub skipped: u64,
    pub done: u64,
    pub errors: u64,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub source_kind: SourceKind,
    pub target_org_id: Uuid,
    pub state: JobState,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub counters: JobCounters,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_run: Option<BundleRun>,
}

/// The immutable plan identity and the single claim held by the ZIP worker.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleRun {
    pub bot_id: Uuid,
    pub bundle_sha256: String,
    pub plan_revision: Uuid,
    pub checkpoint_revision: Uuid,
    pub generation: Uuid,
    pub in_flight: Option<String>,
}

impl Job {
    pub fn transition(&mut self, next: JobState, at: DateTime<Utc>) -> Result<(), &'static str> {
        if !self.state.can_transition_to(next) {
            return Err("invalid migration job state transition");
        }
        self.state = next;
        self.updated_at = at;
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationItem {
    pub job_id: Uuid,
    pub surface: Surface,
    pub source_id: String,
    pub target_id: Option<String>,
    pub status: MigrationItemStatus,
    pub error: Option<String>,
    pub retries: u32,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    pub job_id: Uuid,
    pub surface: Surface,
    pub cursor: Option<String>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MappingStatus {
    Mapped,
    Unmatched,
    Conflict,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdentityMapping {
    pub source_id: String,
    pub email_or_upn: Option<String>,
    pub target_user_id: Option<Uuid>,
    pub status: MappingStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Conflict {
    pub surface: Surface,
    pub source_id: String,
    pub kind: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceSummary {
    pub discovered: u64,
    pub pending: u64,
    pub skipped: u64,
    pub done: u64,
    pub errors: u64,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationReport {
    pub job_id: Uuid,
    pub started_at: Option<DateTime<Utc>>,
    pub ended_at: Option<DateTime<Utc>>,
    pub totals: JobCounters,
    pub surfaces: BTreeMap<Surface, SurfaceSummary>,
    pub conflicts: Vec<Conflict>,
    pub estimated_bytes: u64,
    pub estimated_seconds: Option<u64>,
    pub go: bool,
}

impl MigrationReport {
    /// Create a dry-run decision: unresolved identities and blocking conflicts
    /// prevent execution while all source rows remain represented in the report.
    pub fn dry_run(
        job_id: Uuid,
        totals: JobCounters,
        surfaces: BTreeMap<Surface, SurfaceSummary>,
        conflicts: Vec<Conflict>,
        unmatched: usize,
        estimated_seconds: Option<u64>,
    ) -> Self {
        let estimated_bytes = totals.bytes;
        let go = unmatched == 0 && conflicts.is_empty();
        Self {
            job_id,
            started_at: None,
            ended_at: Some(Utc::now()),
            totals,
            surfaces,
            conflicts,
            estimated_bytes,
            estimated_seconds,
            go,
        }
    }
}

/// In-memory provider token bucket. Persist configuration at the provider
/// adapter boundary; each request must acquire before contacting its source.
pub struct ProviderRateLimiter {
    capacity: f64,
    tokens: f64,
    refill_per_second: f64,
    last: Instant,
}

impl ProviderRateLimiter {
    pub fn new(capacity: u32, refill_per_second: f64) -> Self {
        let capacity = f64::from(capacity.max(1));
        Self {
            capacity,
            tokens: capacity,
            refill_per_second: refill_per_second.max(0.001),
            last: Instant::now(),
        }
    }
    pub fn available(&mut self) -> u32 {
        self.refill();
        self.tokens.floor().clamp(0.0, f64::from(u32::MAX)) as u32
    }
    /// Returns the wait duration when no token is currently available.
    pub fn try_acquire(&mut self) -> Result<(), Duration> {
        self.refill();
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            Ok(())
        } else {
            Err(Duration::from_secs_f64(
                (1.0 - self.tokens) / self.refill_per_second,
            ))
        }
    }
    /// Honor a provider Retry-After delay by withholding tokens until it ends.
    pub fn defer(&mut self, retry_after: Duration) {
        self.tokens = 0.0;
        self.last = Instant::now() + retry_after;
    }
    fn refill(&mut self) {
        let now = Instant::now();
        if now < self.last {
            return;
        }
        self.tokens = (self.tokens
            + now.duration_since(self.last).as_secs_f64() * self.refill_per_second)
            .min(self.capacity);
        self.last = now;
    }
}
