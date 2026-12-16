//! Rollback, acceptance and audit structures for workspace migrations.

use super::model::{ActiveWriter, MigrationPhase};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Acceptance {
    pub customer_owner_id: Uuid,
    pub access_verified: bool,
    pub verified_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictKind {
    SourceOnly,
    DestinationOnly,
    Modified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictDisposition {
    KeepDestination,
    RestoreSource,
    ArchiveDestination,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackConflict {
    pub key: String,
    pub kind: ConflictKind,
    pub detail: String,
    pub disposition: Option<ConflictDisposition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SideLedger {
    pub side: String,
    pub complete: bool,
    pub expected_records: u64,
    pub records: BTreeMap<String, String>,
    pub owner: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackComparison {
    pub observation_id: Uuid,
    pub cutover_revision: String,
    pub observed_at: DateTime<Utc>,
    pub source: SideLedger,
    pub destination: SideLedger,
    pub conflicts: Vec<RollbackConflict>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackAssessment {
    pub observation_id: Uuid,
    pub checked_at: DateTime<Utc>,
    pub routing_only: bool,
    pub conflicts: Vec<RollbackConflict>,
    pub preserved_destination_objects: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackRecord {
    pub kind: String,
    pub at: DateTime<Utc>,
    pub actor_id: Uuid,
    pub routing_only: bool,
    pub observation_id: Option<Uuid>,
    pub preserved_destination_objects: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEvent {
    pub id: Uuid,
    pub job_id: Uuid,
    pub actor_id: Uuid,
    pub action: String,
    pub from_phase: Option<MigrationPhase>,
    pub to_phase: Option<MigrationPhase>,
    pub plan_revision: String,
    pub detail: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditExport {
    pub job_id: Uuid,
    pub generated_at: DateTime<Utc>,
    pub plan_revision: String,
    pub manifest_sha256: String,
    pub events: Vec<AuditEvent>,
}

/// Progress view for the Cloud status fragment. `total_items = None` means the
/// total is unknown so the UI must render indeterminate progress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationProgress {
    pub job_id: Uuid,
    pub phase: MigrationPhase,
    pub stage: String,
    pub paused: bool,
    pub active_writer: ActiveWriter,
    pub total_items: Option<u64>,
    pub verified_items: u64,
    pub operational_owner: String,
}
