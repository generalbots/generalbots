//! #4545 — Public and internal contract types for the Drive archive bucket.
//!
//! Active Drive objects stay under `{org}.gborg/{branch}.gbai/{bot}.gbdrive/`.
//! Archiving mirrors the same key path inside the branch sibling
//! `{branch}.gbarchive` bucket. Metadata and audit records are stored as
//! bounded JSON objects under the reserved `.gbarchive/` prefix of that bucket,
//! so no schema migration is required and the active Drive listing never sees
//! them.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::drive_types::FileScope;

/// Reserved prefix for archive metadata and audit records (hidden from lists).
pub const ARCHIVE_INTERNAL_PREFIX: &str = ".gbarchive/";
pub const ARCHIVE_METADATA_PREFIX: &str = ".gbarchive/metadata/";
pub const ARCHIVE_AUDIT_PREFIX: &str = ".gbarchive/audit/";
pub const ARCHIVE_METADATA_SCHEMA: &str = "gb.drive.archive-metadata.v1";
pub const ARCHIVE_AUDIT_SCHEMA: &str = "gb.drive.archive-audit.v1";
pub const ARCHIVE_LIST_PAGE_DEFAULT: u32 = 100;
pub const ARCHIVE_LIST_PAGE_MAX: u32 = 200;
pub const ARCHIVE_AUDIT_LIMIT_DEFAULT: usize = 100;
pub const ARCHIVE_AUDIT_LIMIT_MAX: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveError {
    BadRequest(String),
    Forbidden(String),
    NotFound(String),
    Conflict(String),
    Unavailable(String),
    Storage(String),
}

impl ArchiveError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::BadRequest(_) => "invalid_request",
            Self::Forbidden(_) => "forbidden",
            Self::NotFound(_) => "not_found",
            Self::Conflict(_) => "conflict",
            Self::Unavailable(_) => "unavailable",
            Self::Storage(_) => "storage_error",
        }
    }

    pub fn public_message(&self) -> &str {
        match self {
            Self::BadRequest(message)
            | Self::Forbidden(message)
            | Self::NotFound(message)
            | Self::Conflict(message) => message.as_str(),
            Self::Unavailable(_) => "Drive archive storage is not available",
            Self::Storage(_) => "The Drive archive operation failed",
        }
    }

    pub fn detail(&self) -> &str {
        match self {
            Self::BadRequest(message)
            | Self::Forbidden(message)
            | Self::NotFound(message)
            | Self::Conflict(message)
            | Self::Unavailable(message)
            | Self::Storage(message) => message.as_str(),
        }
    }
}

impl std::fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code(), self.detail())
    }
}

impl std::error::Error for ArchiveError {}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArchiveActor {
    pub id: Option<String>,
    pub email: Option<String>,
}

impl ArchiveActor {
    pub fn label(&self) -> String {
        self.email
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .or_else(|| {
                self.id
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
            })
            .unwrap_or("unknown")
            .to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveMetadata {
    pub schema: String,
    pub archive_bucket: String,
    pub archive_key: String,
    pub original_bucket: String,
    pub original_key: String,
    pub original_path: String,
    pub archived_by: String,
    pub archived_at: String,
    pub reason: Option<String>,
    pub record_link: Option<String>,
    pub checksum_sha256: String,
    pub etag: Option<String>,
    pub size: u64,
    pub retention_until: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveAuditEvent {
    pub schema: String,
    pub id: String,
    pub action: String,
    pub outcome: String,
    pub actor_id: Option<String>,
    pub actor_email: Option<String>,
    pub at: String,
    pub reason: Option<String>,
    pub record_link: Option<String>,
    pub source_bucket: String,
    pub source_key: String,
    pub source_path: String,
    pub destination_bucket: String,
    pub destination_key: String,
    pub destination_path: String,
    pub checksum_sha256: String,
    pub etag: Option<String>,
    pub size: u64,
    pub detail: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ArchiveMoveInput {
    pub active_bucket: String,
    pub active_key: String,
    pub relative_path: String,
    pub archive_bucket: String,
    pub archive_key: String,
    pub actor: ArchiveActor,
    pub reason: Option<String>,
    pub record_link: Option<String>,
    pub retention_until: Option<String>,
    pub dry_run: bool,
}

#[derive(Debug, Clone)]
pub struct ArchiveRestoreInput {
    pub active_bucket: String,
    pub active_key: String,
    pub relative_path: String,
    pub archive_bucket: String,
    pub archive_key: String,
    pub actor: ArchiveActor,
    pub reason: Option<String>,
    pub record_link: Option<String>,
    pub overwrite: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone)]
pub struct ArchiveOperationOutcome {
    pub metadata: ArchiveMetadata,
    pub audit: Option<ArchiveAuditEvent>,
    pub audit_id: Option<String>,
    pub audit_key: Option<String>,
    pub metadata_key: Option<String>,
    pub dry_run: bool,
    pub conflict: bool,
    pub etag: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveListItem {
    pub name: String,
    pub path: String,
    pub key: String,
    pub bucket: String,
    pub size: u64,
    pub etag: Option<String>,
    pub modified: Option<String>,
    pub archived_by: Option<String>,
    pub archived_at: Option<String>,
    pub reason: Option<String>,
    pub record_link: Option<String>,
    pub checksum_sha256: Option<String>,
    pub original_bucket: Option<String>,
    pub original_key: Option<String>,
    pub original_path: Option<String>,
    pub retention_until: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ArchiveListData {
    pub items: Vec<ArchiveListItem>,
    pub total: usize,
    pub page: u32,
    pub page_size: u32,
    pub has_more: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ArchiveMoveBody {
    pub bucket: Option<String>,
    pub path: String,
    pub scope: Option<FileScope>,
    pub user_id: Option<String>,
    pub bot: Option<String>,
    pub reason: Option<String>,
    pub record_link: Option<String>,
    pub retention_until: Option<String>,
    pub dry_run: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ArchiveRestoreBody {
    pub bucket: Option<String>,
    pub path: String,
    pub scope: Option<FileScope>,
    pub user_id: Option<String>,
    pub bot: Option<String>,
    pub reason: Option<String>,
    pub record_link: Option<String>,
    pub overwrite: Option<bool>,
    pub dry_run: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ArchiveListQuery {
    pub bucket: Option<String>,
    pub bot: Option<String>,
    pub scope: Option<FileScope>,
    pub user_id: Option<String>,
    pub path: Option<String>,
    pub query: Option<String>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ArchiveLocationQuery {
    pub bucket: Option<String>,
    pub bot: Option<String>,
    pub scope: Option<FileScope>,
    pub user_id: Option<String>,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ArchiveAuditQuery {
    pub bucket: Option<String>,
    pub bot: Option<String>,
    pub scope: Option<FileScope>,
    pub user_id: Option<String>,
    pub path: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveLocationResponse {
    pub success: bool,
    pub active_bucket: String,
    pub archive_bucket: String,
    pub workspace: String,
    pub active_prefix: String,
    pub archive_prefix: String,
    pub bot: Option<String>,
    pub is_org: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveMoveResponse {
    pub success: bool,
    pub dry_run: bool,
    pub conflict: bool,
    pub action: String,
    pub source_bucket: String,
    pub source_key: String,
    pub archive_bucket: String,
    pub archive_key: String,
    pub original_path: String,
    pub archive_path: String,
    pub size: u64,
    pub checksum_sha256: String,
    pub etag: Option<String>,
    pub metadata_key: Option<String>,
    pub audit_id: Option<String>,
    pub audit_key: Option<String>,
    pub retention_until: Option<String>,
    pub xrm_links_updated: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveRestoreResponse {
    pub success: bool,
    pub dry_run: bool,
    pub conflict: bool,
    pub action: String,
    pub archive_bucket: String,
    pub archive_key: String,
    pub restored_bucket: String,
    pub restored_key: String,
    pub restored_path: String,
    pub original_path: String,
    pub size: u64,
    pub checksum_sha256: String,
    pub etag: Option<String>,
    pub metadata_key: Option<String>,
    pub audit_id: Option<String>,
    pub audit_key: Option<String>,
    pub xrm_links_updated: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveListItemResponse {
    pub name: String,
    pub path: String,
    pub key: String,
    pub bucket: String,
    pub size: u64,
    pub etag: Option<String>,
    pub modified: Option<String>,
    pub archived_by: Option<String>,
    pub archived_at: Option<String>,
    pub reason: Option<String>,
    pub record_link: Option<String>,
    pub checksum_sha256: Option<String>,
    pub original_bucket: Option<String>,
    pub original_key: Option<String>,
    pub original_path: Option<String>,
    pub retention_until: Option<String>,
}

impl From<ArchiveListItem> for ArchiveListItemResponse {
    fn from(item: ArchiveListItem) -> Self {
        Self {
            name: item.name,
            path: item.path,
            key: item.key,
            bucket: item.bucket,
            size: item.size,
            etag: item.etag,
            modified: item.modified,
            archived_by: item.archived_by,
            archived_at: item.archived_at,
            reason: item.reason,
            record_link: item.record_link,
            checksum_sha256: item.checksum_sha256,
            original_bucket: item.original_bucket,
            original_key: item.original_key,
            original_path: item.original_path,
            retention_until: item.retention_until,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveListResponse {
    pub success: bool,
    pub active_bucket: String,
    pub archive_bucket: String,
    pub workspace: String,
    pub active_prefix: String,
    pub archive_prefix: String,
    pub path: Option<String>,
    pub query: Option<String>,
    pub page: u32,
    pub page_size: u32,
    pub total: usize,
    pub has_more: bool,
    pub items: Vec<ArchiveListItemResponse>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveAuditResponse {
    pub success: bool,
    pub archive_bucket: String,
    pub count: usize,
    pub items: Vec<ArchiveAuditEvent>,
}

pub(crate) fn format_timestamp(now: DateTime<Utc>) -> String {
    now.to_rfc3339()
}
