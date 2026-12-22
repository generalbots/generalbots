//! Typed failures for the provider file surface (#3142).
//!
//! The sync engine already classifies provider failures ([`SyncError`]) into
//! "retry" and "the user must reconnect". That vocabulary is enough for a
//! background loop, which only stores a message and a backoff, but the file
//! surface returns them to an HTTP client that must act on them: show a
//! reconnect button, stop a job, or explain that a folder id is not visible to
//! this grant.
//!
//! Two rules hold for every variant:
//!
//! * the body carries a stable machine code plus a generic sentence — never
//!   the provider's own error text, which can quote a folder name, an account
//!   address or an internal reason;
//! * the provider detail is kept in `detail` so the caller (a route or a job
//!   runner) can log it once, server-side.

use crate::external::types::SyncError;
use axum::http::StatusCode;

/// Where the Drive file surface can fail, in the caller's vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceCode {
    /// This deployment has no OAuth client for Google Drive.
    NotConfigured,
    /// No connection row for the caller's branch.
    NotConnected,
    /// The grant is gone, expired or revoked; only the user can fix it.
    ReconnectRequired,
    /// The provider asked us to slow down.
    RateLimited,
    /// The grant does not include the file or the scope it needs.
    ProviderDenied,
    /// The connection consented to read-only; export needs a write grant.
    MissingWriteScope,
    /// The item does not exist (or is not visible to this grant).
    NotFound,
    /// The request itself is wrong.
    InvalidRequest,
    /// The column mapping cannot address the list (unknown/read-only column,
    /// required column not mapped, or a CSV header that names none).
    InvalidMapping,
    /// The payload is above the transfer cap.
    TooLarge,
    /// A caller-supplied path tried to leave the destination.
    PathRefused,
    /// A versioned update found a different remote version.
    Conflict,
    /// Upstream failed; retry later.
    ProviderError,
    /// The local Drive repository is not available.
    DriveUnavailable,
    /// The organization's plan storage quota would be exceeded.
    StorageQuotaExceeded,
}

impl SurfaceCode {
    /// Stable machine code for the JSON body and the audit row.
    pub const fn code(self) -> &'static str {
        match self {
            Self::NotConfigured => "not_configured",
            Self::NotConnected => "not_connected",
            Self::ReconnectRequired => "reconnect_required",
            Self::RateLimited => "rate_limited",
            Self::ProviderDenied => "provider_denied",
            Self::MissingWriteScope => "missing_write_scope",
            Self::NotFound => "not_found",
            Self::InvalidRequest => "invalid_request",
            Self::InvalidMapping => "invalid_mapping",
            Self::TooLarge => "too_large",
            Self::PathRefused => "path_refused",
            Self::Conflict => "version_conflict",
            Self::ProviderError => "provider_error",
            Self::DriveUnavailable => "drive_unavailable",
            Self::StorageQuotaExceeded => "storage_quota_exceeded",
        }
    }

    /// HTTP status for the same condition.
    pub const fn status(self) -> StatusCode {
        match self {
            Self::NotConfigured => StatusCode::NOT_IMPLEMENTED,
            Self::NotConnected => StatusCode::CONFLICT,
            Self::ReconnectRequired => StatusCode::UNAUTHORIZED,
            Self::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::ProviderDenied | Self::MissingWriteScope => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::InvalidRequest | Self::PathRefused => StatusCode::BAD_REQUEST,
            Self::InvalidMapping => StatusCode::UNPROCESSABLE_ENTITY,
            Self::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::Conflict => StatusCode::CONFLICT,
            Self::ProviderError => StatusCode::BAD_GATEWAY,
            Self::DriveUnavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::StorageQuotaExceeded => StatusCode::INSUFFICIENT_STORAGE,
        }
    }

    /// True when the client can fix this only by starting the consent flow.
    pub const fn reconnect(self) -> bool {
        matches!(
            self,
            Self::NotConnected | Self::ReconnectRequired | Self::MissingWriteScope
        )
    }

    /// Generic sentence for the caller. No provider text, no provider name and
    /// no path: the same sentence serves every external drive (#3143), and the
    /// machine code is what the UI acts on.
    pub const fn message(self) -> &'static str {
        match self {
            Self::NotConfigured => "this deployment has no OAuth client for this provider",
            Self::NotConnected => "the external drive is not connected for this workspace",
            Self::ReconnectRequired => {
                "the provider grant expired or was revoked; reconnect the account"
            }
            Self::RateLimited => "the provider rate-limited the request; retry later",
            Self::ProviderDenied => "the grant does not cover this item",
            Self::MissingWriteScope => "the grant is read-only; reconnect and allow export",
            Self::NotFound => "the item does not exist or is not visible",
            Self::InvalidRequest => "the request is not valid for this operation",
            Self::InvalidMapping => "the column mapping does not match this list",
            Self::TooLarge => "the file is above the transfer limit",
            Self::PathRefused => "the destination path is not allowed",
            Self::Conflict => "the file changed since it was read",
            Self::ProviderError => "the provider could not complete the request",
            Self::DriveUnavailable => "the General Bots Drive repository is unavailable",
            Self::StorageQuotaExceeded => "the organization storage quota would be exceeded",
        }
    }
}

/// A typed surface failure. `detail` is for the server log only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceError {
    code: SurfaceCode,
    detail: Option<String>,
}

impl SurfaceError {
    /// A failure with no extra context.
    pub const fn new(code: SurfaceCode) -> Self {
        Self { code, detail: None }
    }

    /// A failure whose provider text is logged but never returned.
    pub fn with_detail(code: SurfaceCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: Some(detail.into()),
        }
    }

    /// The typed code.
    pub const fn code(&self) -> SurfaceCode {
        self.code
    }

    /// Server-only detail, when one was captured.
    pub fn detail(&self) -> Option<&str> {
        self.detail.as_deref()
    }

    /// HTTP status this failure maps to.
    pub const fn status(&self) -> StatusCode {
        self.code.status()
    }

    /// JSON returned to the client: code, generic message and, when the caller
    /// must act, the endpoint that starts the consent flow.
    pub fn body(&self) -> serde_json::Value {
        let mut body = serde_json::json!({
            "code": self.code.code(),
            "error": self.code.message(),
            "reconnect": self.code.reconnect(),
        });
        if self.code.reconnect() {
            body["connect_endpoint"] = serde_json::json!("/api/external-drives/connect");
        }
        body
    }

    /// Map the sync vocabulary onto the surface vocabulary. The provider text
    /// becomes `detail`; it never reaches the response body.
    pub fn from_sync(error: &SyncError) -> Self {
        match error {
            SyncError::Auth(detail) => {
                Self::with_detail(SurfaceCode::ReconnectRequired, detail.clone())
            }
            SyncError::RateLimited(_) => Self::new(SurfaceCode::RateLimited),
            SyncError::Transient(detail) | SyncError::Permanent(detail) => {
                Self::with_detail(SurfaceCode::ProviderError, detail.clone())
            }
        }
    }
}
