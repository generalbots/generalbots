//! Data model for recoverable Private Cloud migrations of a Standard workspace.
//!
//! Everything in this module is plain data: a job can be serialized into the
//! `cloud_workspace_migrations` row, re-read after an interruption and resumed
//! without any hidden process state. Secret values never belong here — only
//! references to the approved secret store.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use uuid::Uuid;

pub use super::model_recovery::*;
pub use super::model_refusal::MigrationRefusal;

pub const MANIFEST_SCHEMA_VERSION: u32 = 1;
pub const MAX_LEDGER_AGE_SECS: i64 = 300;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceScope {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub workspace_id: Uuid,
    /// Seller of record (issuer). Historical accounting stays at this issuer.
    pub seller_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestinationTarget {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub workspace_id: Uuid,
    pub provider: String,
    pub region: String,
    pub owner_id: Uuid,
    pub ownership_verified: bool,
    pub approved_regions: Vec<String>,
    pub capacity_bytes: Option<u64>,
    pub supported_features: Vec<String>,
    pub compatibility_version: String,
    pub required_compatibility: String,
    /// Destination seller. A different seller requires a separate approval.
    pub seller_id: Uuid,
    /// Approved secret-store path used to rebind destination credentials.
    pub secret_store_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomerAuthorization {
    pub customer_owner_id: Uuid,
    pub source_org_id: Uuid,
    pub authorized: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InventoryCategory {
    Branches,
    Bots,
    PublishedUrls,
    Aliases,
    MembersRoles,
    DriveObjects,
    StructuredRecords,
    Xrm,
    Conversations,
    Automations,
    ModelSettings,
    Integrations,
}

impl InventoryCategory {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Branches => "branches",
            Self::Bots => "bots",
            Self::PublishedUrls => "published_urls",
            Self::Aliases => "aliases",
            Self::MembersRoles => "members_roles",
            Self::DriveObjects => "drive_objects",
            Self::StructuredRecords => "structured_records",
            Self::Xrm => "xrm",
            Self::Conversations => "conversations",
            Self::Automations => "automations",
            Self::ModelSettings => "model_settings",
            Self::Integrations => "integrations",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InventoryItem {
    pub category: InventoryCategory,
    pub key: String,
    pub digest: String,
    pub bytes: u64,
    pub version: Option<String>,
    pub updated_at: Option<DateTime<Utc>>,
    pub owner_org_id: Uuid,
    pub owner_branch_id: Uuid,
    pub owner_workspace_id: Uuid,
    pub metadata: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exclusion {
    pub category: InventoryCategory,
    pub key: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnsupportedData {
    pub category: InventoryCategory,
    pub key: String,
    pub reason: String,
    pub owner: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InventoryManifest {
    pub schema_version: u32,
    pub source: SourceScope,
    pub destination_org_id: Uuid,
    pub destination_branch_id: Uuid,
    pub destination_workspace_id: Uuid,
    pub generated_at: DateTime<Utc>,
    pub items: Vec<InventoryItem>,
    pub exclusions: Vec<Exclusion>,
    pub unsupported: Vec<UnsupportedData>,
    pub counts: BTreeMap<String, u64>,
    pub total_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CredentialBinding {
    pub name: String,
    pub source_secret_ref: String,
    pub destination_secret_ref: String,
    pub approved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryObjective {
    pub rpo_secs: u64,
    pub rto_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewOptions {
    pub operational_owner: String,
    pub cutover_timezone: String,
    pub estimated_downtime_secs: u64,
    pub recovery_objective_secs: u64,
    pub renewed_permissions: Vec<String>,
    pub credential_bindings: Vec<CredentialBinding>,
    pub retention_days: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckState {
    Ready,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreflightCheck {
    pub id: String,
    pub state: CheckState,
    pub evidence: String,
    pub owner: String,
}

impl PreflightCheck {
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.state == CheckState::Ready
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreflightReport {
    pub checks: Vec<PreflightCheck>,
    pub ready: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationReview {
    pub job_id: Uuid,
    pub plan_revision: String,
    pub manifest_sha256: String,
    pub estimated_downtime_secs: u64,
    pub copy_size_bytes: u64,
    pub item_counts: BTreeMap<String, u64>,
    pub unsupported_dependencies: Vec<UnsupportedData>,
    pub exclusions: Vec<Exclusion>,
    pub renewed_permissions: Vec<String>,
    pub operational_owner: String,
    pub cutover_timezone: String,
    pub last_reversible_point: String,
    pub recovery_objective: RecoveryObjective,
    pub seller_transfer_required: bool,
    pub historical_seller_id: Uuid,
    pub accounting_stays_at_issuer: bool,
    pub credential_bindings: Vec<CredentialBinding>,
    pub retention_days: u32,
    pub preflight: PreflightReport,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationWindow {
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub timezone: String,
    pub operational_owner: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalKind {
    CustomerOwner,
    SellerTransfer,
    Cutover,
    Rollback,
    Decommission,
}

impl ApprovalKind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CustomerOwner => "customer_owner",
            Self::SellerTransfer => "seller_transfer",
            Self::Cutover => "cutover",
            Self::Rollback => "rollback",
            Self::Decommission => "decommission",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    Approved,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Approval {
    pub id: Uuid,
    pub kind: ApprovalKind,
    pub approver_id: Uuid,
    pub approver_role: String,
    pub target_revision: String,
    pub decision: ApprovalDecision,
    pub note: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupRef {
    pub id: Uuid,
    pub uri_ref: String,
    pub sha256: String,
    pub encrypted: bool,
    pub key_ref: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotRecord {
    pub id: String,
    pub sha256: String,
    pub items: u64,
    pub bytes: u64,
    pub immutable: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationStep {
    Backup,
    RestoreRehearsal,
    CopySnapshot,
    CopyDelta,
    FinalSync,
    VerifyDestination,
    FreezeSource,
    SwitchRouting,
    RoutingRollback,
    DataRollback,
    Decommission,
}

impl MigrationStep {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Backup => "backup",
            Self::RestoreRehearsal => "restore_rehearsal",
            Self::CopySnapshot => "copy_snapshot",
            Self::CopyDelta => "copy_delta",
            Self::FinalSync => "final_sync",
            Self::VerifyDestination => "verify_destination",
            Self::FreezeSource => "freeze_source",
            Self::SwitchRouting => "switch_routing",
            Self::RoutingRollback => "routing_rollback",
            Self::DataRollback => "data_rollback",
            Self::Decommission => "decommission",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepCheckpoint {
    pub step: MigrationStep,
    pub input_digest: String,
    pub status: StepStatus,
    pub result_digest: Option<String>,
    pub items_completed: u64,
    pub attempts: u32,
    pub updated_at: DateTime<Utc>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestinationWrite {
    pub object_key: String,
    pub digest: String,
    pub bytes: u64,
    pub wrote_at: DateTime<Utc>,
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CutoverChecks {
    pub critical_counts: BTreeMap<String, u64>,
    pub content_hashes: BTreeMap<String, String>,
    pub access_checks_passed: bool,
    pub permissions_verified: bool,
    pub routes_checked: bool,
    pub dns_ready: bool,
    pub links_rewritten: bool,
    pub integrations_rebound: bool,
    pub worker_ownership_moved: bool,
    pub synthetic_bot_ok: bool,
    pub duplicate_jobs_disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestinationVerification {
    pub verified_at: DateTime<Utc>,
    pub manifest_sha256: String,
    pub verified_items: u64,
    pub total_items: u64,
    pub checks: CutoverChecks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActiveWriter {
    Source,
    SourceFrozen,
    Destination,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationPhase {
    Draft,
    Approved,
    Rehearsing,
    RehearsalFailed,
    Rehearsed,
    ReadyForCutover,
    CutoverLive,
    Accepted,
    RolledBack,
    Decommissioned,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetentionPolicy {
    pub days: u32,
    pub retain_until: Option<DateTime<Utc>>,
    pub protected: bool,
    pub retained: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BillingEvent {
    pub at: DateTime<Utc>,
    pub source_active: bool,
    pub destination_active: bool,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BillingAlignment {
    pub historical_issuer_id: Uuid,
    pub source_active: bool,
    pub destination_active: bool,
    pub overlap_agreement: Option<Uuid>,
    pub events: Vec<BillingEvent>,
}


