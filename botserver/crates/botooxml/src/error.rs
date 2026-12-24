//! Typed, content-free errors returned by the pure core.

use std::fmt;

/// Stable refusal/error surface for every core operation.
///
/// Adapters translate these variants into their own error types; [`Self::code`]
/// is the machine-readable reason that must survive that translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    Limit {
        counter: &'static str,
        limit: u64,
        found: u64,
    },
    UnsupportedFormat(&'static str),
    TypeMismatch {
        declared: &'static str,
        detected: &'static str,
    },
    InvalidEnvelope(&'static str),
    UnsafeEntryName(&'static str),
    DuplicateEntry(String),
    UnsafeSize(&'static str),
    UnsupportedEncoding(&'static str),
    InvalidZip(&'static str),
    InvalidXml(&'static str),
    InvalidRelationship(&'static str),
    InvalidSplice(&'static str),
    InvalidTarget(&'static str),
    StaleRevision,
    StaleValue(&'static str),
    AmbiguousTarget(&'static str),
    CrossAppOperation(&'static str),
    Verification(&'static str),
    MissingEvidence(&'static str),
    Conflict(&'static str),
    PermissionDenied,
    CommitRefused(&'static str),
    ReconcileRequired,
    Backend(String),
}

impl CoreError {
    /// Stable machine-readable reason code.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Limit { .. } => "limit_exceeded",
            Self::UnsupportedFormat(_) => "unsupported_format",
            Self::TypeMismatch { .. } => "type_mismatch",
            Self::InvalidEnvelope(_) => "invalid_envelope",
            Self::UnsafeEntryName(_) => "unsafe_entry_name",
            Self::DuplicateEntry(_) => "duplicate_entry",
            Self::UnsafeSize(_) => "unsafe_size",
            Self::UnsupportedEncoding(_) => "unsupported_encoding",
            Self::InvalidZip(_) => "invalid_zip",
            Self::InvalidXml(_) => "invalid_xml",
            Self::InvalidRelationship(_) => "invalid_relationship",
            Self::InvalidSplice(_) => "invalid_splice",
            Self::InvalidTarget(_) => "invalid_target",
            Self::StaleRevision => "stale_revision",
            Self::StaleValue(_) => "stale_value",
            Self::AmbiguousTarget(_) => "ambiguous_target",
            Self::CrossAppOperation(_) => "cross_app_operation",
            Self::Verification(_) => "verification_failed",
            Self::MissingEvidence(_) => "missing_evidence",
            Self::Conflict(_) => "conflict",
            Self::PermissionDenied => "permission_denied",
            Self::CommitRefused(_) => "commit_refused",
            Self::ReconcileRequired => "reconcile_required",
            Self::Backend(_) => "backend_failure",
        }
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Limit {
                counter,
                limit,
                found,
            } => write!(f, "limit exceeded: {counter} {found} > {limit}"),
            Self::UnsupportedFormat(reason) => write!(f, "unsupported format: {reason}"),
            Self::TypeMismatch { declared, detected } => {
                write!(f, "type mismatch: declared {declared}, detected {detected}")
            }
            Self::InvalidEnvelope(reason) => write!(f, "invalid envelope: {reason}"),
            Self::UnsafeEntryName(reason) => write!(f, "unsafe entry name: {reason}"),
            Self::DuplicateEntry(name) => write!(f, "duplicate normalized entry: {name}"),
            Self::UnsafeSize(reason) => write!(f, "unsafe size: {reason}"),
            Self::UnsupportedEncoding(reason) => write!(f, "unsupported encoding: {reason}"),
            Self::InvalidZip(reason) => write!(f, "invalid zip: {reason}"),
            Self::InvalidXml(reason) => write!(f, "invalid xml: {reason}"),
            Self::InvalidRelationship(reason) => write!(f, "invalid relationship: {reason}"),
            Self::InvalidSplice(reason) => write!(f, "invalid splice: {reason}"),
            Self::InvalidTarget(reason) => write!(f, "invalid target: {reason}"),
            Self::StaleRevision => write!(f, "stale source revision"),
            Self::StaleValue(reason) => write!(f, "stale expected value: {reason}"),
            Self::AmbiguousTarget(reason) => write!(f, "ambiguous target: {reason}"),
            Self::CrossAppOperation(reason) => write!(f, "cross-app operation: {reason}"),
            Self::Verification(reason) => write!(f, "verification failed: {reason}"),
            Self::MissingEvidence(reason) => write!(f, "missing evidence: {reason}"),
            Self::Conflict(reason) => write!(f, "conflict: {reason}"),
            Self::PermissionDenied => write!(f, "permission denied"),
            Self::CommitRefused(reason) => write!(f, "commit refused: {reason}"),
            Self::ReconcileRequired => write!(f, "reconciliation required before another write"),
            Self::Backend(message) => write!(f, "backend failure: {message}"),
        }
    }
}

impl std::error::Error for CoreError {}
