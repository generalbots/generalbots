//! #3209 — server-side state for Docs co-editing.
//!
//! The editor keeps three pieces of state that used to live only in the
//! browser: the structured document model, the review state (status, reviewer,
//! comment) and the per-role permissions matrix. They now travel through
//! [`CollabRecord`], one JSON sidecar per document, written beside the document
//! body (`users/{owner}/docs/{doc_id}.collab.json`) inside the tenant bucket.
//! The bucket *is* the branch boundary, so a record can never be read across
//! branches — [`CollabKey`] carries the branch id anyway so the key is explicit
//! in an in-memory store and in tests.
//!
//! Everything in this module is plain data plus a version check; I/O lives in
//! [`super::store`], the transitions in [`super::review`] and
//! [`super::permissions`], and the HTTP mapping in [`super::handlers`].

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::permissions::PermissionsMatrix;
use super::review::ReviewState;

/// Version of the persisted record shape. A record written by a newer schema is
/// refused rather than silently reinterpreted.
pub const COLLAB_SCHEMA_VERSION: i64 = 1;

/// Largest accepted structured model, in bytes. The model is a JSON object the
/// client sends wholesale; an unbounded body would let one request exhaust the
/// process.
pub const MAX_MODEL_BYTES: usize = 2 * 1024 * 1024;

/// Longest accepted document id. Ids are UUIDs today; the cap stops a hostile
/// caller from turning the object key into a multi-kilobyte path.
const MAX_DOCUMENT_ID_LEN: usize = 128;

/// Identity of one persisted collab record: a document inside a branch and an
/// owner namespace.
///
/// Branch, owner and document are all part of the key so a record from another
/// branch can never be mistaken for this one — the isolation is asserted when
/// reading (see [`CollabRecord::decode`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollabKey {
    /// Branch/tenant id. The Drive bucket is branch-scoped; this is the stable
    /// UUID derived from it.
    pub branch_id: String,
    /// Owner namespace the document body lives in.
    pub owner: String,
    /// Document id shared with `POST /api/docs/save`.
    pub document_id: String,
}

impl CollabKey {
    /// Validates and builds a key. A missing branch/owner or a document id that
    /// is empty, reserved (`current`) or carries path separators is refused.
    pub fn new(
        branch_id: impl Into<String>,
        owner: impl Into<String>,
        document_id: impl Into<String>,
    ) -> Result<Self, CollabError> {
        let branch_id = branch_id.into().trim().to_string();
        let owner = owner.into().trim().to_string();
        let document_id = document_id.into().trim().to_string();
        if branch_id.is_empty() || owner.is_empty() {
            return Err(CollabError::InvalidDocumentId);
        }
        if !is_valid_document_id(&document_id) {
            return Err(CollabError::InvalidDocumentId);
        }
        Ok(Self {
            branch_id,
            owner,
            document_id,
        })
    }

    /// Stable key used by in-memory stores and tests.
    #[must_use]
    pub fn storage_key(&self) -> String {
        format!("{}|{}|{}", self.branch_id, self.owner, self.document_id)
    }
}

/// Document ids are path segments: only characters that cannot escape the
/// bucket prefix are accepted.
#[must_use]
pub fn is_valid_document_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_DOCUMENT_ID_LEN
        && id != "current"
        && id != "."
        && id != ".."
        && id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.'))
}

/// The structured document model as the editor produced it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelState {
    /// Monotonic version, starting at 0 for "never written". Every write
    /// answers the new version and a caller must echo it back as
    /// `base_version`; a stale echo is a 409.
    pub version: i64,
    /// Opaque JSON produced by the editor (`DocsModel.state` today). The server
    /// validates its size and that it is an object, never its internals.
    #[serde(default)]
    pub model: serde_json::Value,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub updated_by: String,
    /// Recent immutable heads used to rebase typed block edits.  Keeping the
    /// snapshots in the sidecar makes an offline client safe after a restart.
    #[serde(default)]
    pub history: Vec<ModelRevision>,
    /// Idempotency records for typed operations.  A retry returns the original
    /// acknowledgement instead of creating another revision or broadcast.
    #[serde(default)]
    pub operations: Vec<AppliedOperation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelRevision {
    pub version: i64,
    pub model: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppliedOperation {
    pub operation_id: String,
    pub actor: String,
    pub base_version: i64,
    pub block_id: String,
    pub base_text: String,
    pub replacement: String,
    pub resulting_version: i64,
}

impl Default for ModelState {
    fn default() -> Self {
        Self {
            version: 0,
            model: serde_json::Value::Null,
            updated_at: String::new(),
            updated_by: String::new(),
            history: Vec::new(),
            operations: Vec::new(),
        }
    }
}

/// One persisted record: model + review + permissions for a document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CollabRecord {
    pub schema_version: i64,
    pub branch_id: String,
    pub document_id: String,
    pub model: ModelState,
    pub review: ReviewState,
    pub permissions: super::permissions::PermissionsState,
}

impl CollabRecord {
    /// A record for a document that has never been written. Versions start at 0
    /// so the first write is accepted with `base_version: 0`.
    #[must_use]
    pub fn new(key: &CollabKey) -> Self {
        Self {
            schema_version: COLLAB_SCHEMA_VERSION,
            branch_id: key.branch_id.clone(),
            document_id: key.document_id.clone(),
            model: ModelState::default(),
            review: ReviewState::default(),
            permissions: super::permissions::PermissionsState::new(PermissionsMatrix::default()),
        }
    }

    /// Serialises the record for the store.
    pub fn encode(&self) -> Result<Vec<u8>, CollabError> {
        serde_json::to_vec(self)
            .map_err(|error| CollabError::Store(format!("encode collab state: {error}")))
    }

    /// Parses a stored record and proves it belongs to `key`.
    ///
    /// A mismatched branch or document is an error, never a default: silently
    /// returning an empty record would overwrite another branch's data on the
    /// next write, and silently returning the foreign record would leak it.
    pub fn decode(bytes: &[u8], key: &CollabKey) -> Result<Self, CollabError> {
        let record: Self = serde_json::from_slice(bytes)
            .map_err(|error| CollabError::Store(format!("decode collab state: {error}")))?;
        if record.schema_version > COLLAB_SCHEMA_VERSION {
            return Err(CollabError::Store(
                "stored collab state was written by a newer schema".to_string(),
            ));
        }
        if record.branch_id != key.branch_id {
            return Err(CollabError::Store(
                "stored collab state belongs to another branch".to_string(),
            ));
        }
        if record.document_id != key.document_id {
            return Err(CollabError::Store(
                "stored collab state belongs to another document".to_string(),
            ));
        }
        Ok(record)
    }
}

/// Why a collab-state request failed. The HTTP layer maps each variant to a
/// status and a stable `code`, never to raw storage text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CollabError {
    /// The document id is empty, reserved or not a safe path segment.
    InvalidDocumentId,
    /// The model payload is not a JSON object.
    InvalidModel,
    /// The model payload exceeds [`MAX_MODEL_BYTES`].
    ModelTooLarge,
    /// `from -> to` is not in the allowed-transition table.
    InvalidTransition { from: String, to: String },
    /// The caller's role lacks the capability the operation requires.
    NotPermitted(&'static str),
    /// `base_version` is behind the persisted version.
    StaleVersion { current_version: i64 },
    /// A typed edit could not be safely rebased without losing another edit.
    OperationConflict {
        kind: &'static str,
        current_version: i64,
        block_id: String,
        current_text: Option<String>,
        base_text: String,
        proposed_text: String,
    },
    /// An operation id was reused for a different payload.
    OperationIdReuse { operation_id: String },
    /// The storage layer failed; the text is for the log, not the client.
    Store(String),
}

impl std::fmt::Display for CollabError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidDocumentId => write!(f, "invalid document id"),
            Self::InvalidModel => write!(f, "the document model must be a JSON object"),
            Self::ModelTooLarge => write!(f, "the document model exceeds the size limit"),
            Self::InvalidTransition { from, to } => {
                write!(f, "review transition {from} -> {to} is not allowed")
            }
            Self::NotPermitted(capability) => {
                write!(f, "the caller's role lacks the {capability} capability")
            }
            Self::StaleVersion { current_version } => {
                write!(f, "stale base_version; current is {current_version}")
            }
            Self::OperationConflict { kind, block_id, .. } => {
                write!(f, "typed operation conflict ({kind}) on block {block_id}")
            }
            Self::OperationIdReuse { operation_id } => {
                write!(f, "operation id was reused with a different payload: {operation_id}")
            }
            Self::Store(message) => write!(f, "collab state store failed: {message}"),
        }
    }
}

/// RFC 3339 timestamp for a record field. One helper so every writer stamps the
/// same shape and tests can pass a fixed instant.
#[must_use]
pub fn timestamp(now: DateTime<Utc>) -> String {
    now.to_rfc3339()
}
