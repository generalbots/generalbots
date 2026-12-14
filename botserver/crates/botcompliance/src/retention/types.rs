//! Data contracts for retention and disposal.
//!
//! These types carry lifecycle facts only: no message text, document body or
//! customer identifier. The enforcer lives in [`super::enforcer`].

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// A business information class named in the #3589 review.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InformationClass {
    Mail,
    Hr,
    Vault,
    Xrm,
    Chat,
    KnowledgeRetrieval,
    Drive,
    MeetRecording,
}

impl InformationClass {
    pub const ALL: [Self; 8] = [
        Self::Mail,
        Self::Hr,
        Self::Vault,
        Self::Xrm,
        Self::Chat,
        Self::KnowledgeRetrieval,
        Self::Drive,
        Self::MeetRecording,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mail => "mail",
            Self::Hr => "hr",
            Self::Vault => "vault",
            Self::Xrm => "xrm",
            Self::Chat => "chat",
            Self::KnowledgeRetrieval => "knowledge_retrieval",
            Self::Drive => "drive",
            Self::MeetRecording => "meet_recording",
        }
    }
}

/// A place where an information class can exist. Disposal must cover every
/// visible surface, not only the table that happens to own the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    /// The source record (mail row, HR document, chat message, and so on).
    Primary,
    /// An authorised export or copy handed to another department/processor.
    ExportedCopy,
    /// A record derived from the primary source (summary, activity row, fact).
    Derived,
    /// Full-text/metadata search index.
    SearchIndex,
    /// Notification queue, digest or outbound reminder.
    NotificationQueue,
    /// Knowledge retrieval/vector index used by the assistant.
    RetrievalIndex,
    /// Encrypted backup copy. Retained until its own expiry and filtered on
    /// restore by [`RetentionEnforcer::filter_restored`].
    BackupCopy,
}

impl Surface {
    /// Surfaces that a live disposal run must purge. Backups are handled by
    /// their own retention schedule plus the restore tombstone filter.
    pub fn is_live(self) -> bool {
        self != Self::BackupCopy
    }
}

/// What starts the retention clock for a class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetentionTrigger {
    CreatedAt,
    LastActivity,
    RecordClosed,
    ContractEnd,
}

/// How an approved deletion is carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeletionMethod {
    HardDelete,
    SoftDeleteThenPurge,
    CryptoShred,
    Anonymise,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyPolicy {
    /// Whether an authorised export/copy may exist at all.
    pub export_allowed: bool,
    /// Maximum age of a copy after the primary record left retention.
    pub retain_days: u32,
    /// External processors approved for a copy (opaque role/contract refs).
    pub external_processors: &'static [&'static str],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivedPolicy {
    /// Maximum age of a derived row.
    pub retain_days: u32,
    /// A derived row may never outlive the primary record it describes.
    pub must_not_outlive_primary: bool,
    /// Index surfaces that derive from the record.
    pub index_surfaces: &'static [Surface],
}

/// One entry of the restricted information inventory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InformationAsset {
    pub class: InformationClass,
    /// Processing purpose; deliberately short and free of customer data.
    pub purpose: &'static str,
    /// Role accountable for the class and for approving exceptions.
    pub owner_role: &'static str,
    /// Every surface this class may occupy.
    pub surfaces: &'static [Surface],
    pub retention_trigger: RetentionTrigger,
    pub retention_days: u32,
    pub deletion_method: DeletionMethod,
    pub copies: CopyPolicy,
    pub derived: DerivedPolicy,
    /// Conditions that suspend deletion: legal hold, statutory retention, and
    /// similar exceptions named by policy rather than by customer record.
    pub exceptions: &'static [&'static str],
}

/// Whether a row is the source, an exported copy or a derived row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordFamily {
    Primary,
    ExportedCopy,
    Derived,
}

/// The minimum lifecycle facts needed to enforce retention. No content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackedRecord {
    pub id: String,
    pub class: InformationClass,
    pub family: RecordFamily,
    pub created_at: DateTime<Utc>,
    pub last_activity_at: Option<DateTime<Utc>>,
    pub closed_at: Option<DateTime<Utc>>,
    /// When an authorised copy was handed to another processor.
    pub exported_at: Option<DateTime<Utc>>,
    /// Source record id for a copy or derived row.
    pub parent_id: Option<String>,
}

impl TrackedRecord {
    pub fn primary(
        id: impl Into<String>,
        class: InformationClass,
        created_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id: id.into(),
            class,
            family: RecordFamily::Primary,
            created_at,
            last_activity_at: None,
            closed_at: None,
            exported_at: None,
            parent_id: None,
        }
    }

    pub fn derived(
        id: impl Into<String>,
        class: InformationClass,
        parent_id: impl Into<String>,
        created_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id: id.into(),
            class,
            family: RecordFamily::Derived,
            created_at,
            last_activity_at: None,
            closed_at: None,
            exported_at: None,
            parent_id: Some(parent_id.into()),
        }
    }

    pub fn exported_copy(
        id: impl Into<String>,
        class: InformationClass,
        parent_id: impl Into<String>,
        exported_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id: id.into(),
            class,
            family: RecordFamily::ExportedCopy,
            created_at: exported_at,
            last_activity_at: None,
            closed_at: None,
            exported_at: Some(exported_at),
            parent_id: Some(parent_id.into()),
        }
    }

    pub fn with_last_activity(mut self, at: DateTime<Utc>) -> Self {
        self.last_activity_at = Some(at);
        self
    }

    pub fn with_closed_at(mut self, at: DateTime<Utc>) -> Self {
        self.closed_at = Some(at);
        self
    }
}

/// A legal hold keeps a class, or one record, from being disposed. `reason_ref`
/// and `owner_ref` are opaque references; no case names or personal data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegalHold {
    pub id: String,
    pub class: InformationClass,
    pub record_id: Option<String>,
    pub owner_ref: String,
    pub reason_ref: String,
    pub placed_at: DateTime<Utc>,
    pub released_at: Option<DateTime<Utc>>,
}

impl LegalHold {
    pub fn is_active(&self) -> bool {
        self.released_at.is_none()
    }

    pub(super) fn covers(&self, class: InformationClass, record_id: &str) -> bool {
        self.is_active()
            && self.class == class
            && self
                .record_id
                .as_deref()
                .map_or(true, |held| held == record_id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewDecision {
    Retry,
    Accepted,
    Escalated,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExceptionReview {
    pub reviewer_ref: String,
    pub decision: ReviewDecision,
    pub reviewed_at: DateTime<Utc>,
}

/// A failed disposal surface. The exception is visible to the owner role until
/// an independent reviewer records a decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisposalException {
    pub id: String,
    pub class: InformationClass,
    pub failed_surface: Surface,
    pub message: String,
    pub raised_at: DateTime<Utc>,
    pub review: Option<ExceptionReview>,
}

/// Minimal deletion evidence. Deliberately excludes the record id and content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisposalLogEntry {
    pub class: InformationClass,
    pub surface_count: usize,
    pub disposed_at: DateTime<Utc>,
    pub reason: DisposalReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisposalReason {
    RetentionExpired,
    LegalHoldReleased,
    ExplicitErasureRequest,
    ParentRecordRemoved,
    RestoreSuppressed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisposalPlan {
    pub class: InformationClass,
    pub record_id: String,
    pub surfaces: Vec<Surface>,
    pub retention_until: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisposalReceipt {
    pub class: InformationClass,
    pub surfaces_disposed: usize,
    pub disposed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoldWorkflow {
    /// The record is re-queued for the next disposal run.
    Restarted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoldRelease {
    pub hold_id: String,
    pub released_at: DateTime<Utc>,
    /// Retention is measured from the original trigger, not reset by the hold.
    pub workflow: HoldWorkflow,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreOutcome {
    pub restored: Vec<TrackedRecord>,
    pub suppressed_disposed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RetentionError {
    #[error("record {record_id} is inside retention until {until}")]
    WithinRetention {
        record_id: String,
        until: DateTime<Utc>,
    },
    #[error("record {record_id} is under legal hold {hold_id}")]
    LegalHold { record_id: String, hold_id: String },
    #[error("record {record_id} was already disposed")]
    AlreadyDisposed { record_id: String },
    #[error("retention trigger {trigger:?} has not occurred for record {record_id}")]
    TriggerMissing {
        record_id: String,
        trigger: RetentionTrigger,
    },
    #[error("surface {surface:?} failed: {message} (exception {exception_id})")]
    SurfaceFailed {
        surface: Surface,
        message: String,
        exception_id: String,
    },
    #[error("unknown legal hold {0}")]
    UnknownHold(String),
    #[error("legal hold {0} was already released")]
    HoldAlreadyReleased(String),
    #[error("unknown disposal exception {0}")]
    UnknownException(String),
    #[error("disposal exception {0} was already reviewed")]
    ExceptionAlreadyReviewed(String),
    #[error("validation: {0}")]
    Validation(String),
}

/// Adapter implemented by the stores that own each surface. Implementations
/// must be idempotent: a retry after a partial failure may call the same surface
/// twice.
pub trait DisposalSink {
    fn purge(&mut self, surface: Surface, record: &TrackedRecord) -> Result<(), String>;
}
