// Drive HTTP handlers — Issue #589 per-user file scoping

pub(crate) use crate::drive_types::*;
pub(crate) use crate::user_scope;
pub(crate) use axum::{
    extract::{Extension, Path, Query, State},
    http::StatusCode,
    response::Json,
};
pub(crate) use base64::Engine;
pub(crate) use botcore::shared::state::AppState;
pub(crate) use botsecurity_auth::auth_api::types::AuthenticatedUser;
pub(crate) use diesel::prelude::*;
pub(crate) use diesel::sql_types::{BigInt, Bool, Nullable, Text, Timestamptz};
pub(crate) use log::warn;
pub(crate) use std::collections::HashMap;
pub(crate) use std::sync::Arc;
pub(crate) use std::sync::OnceLock;
pub(crate) use std::time::{Duration, Instant};

/// How long a computed quota snapshot is reused.
///
/// The quota is now a single indexed aggregate over `drive_files.file_size`
/// plus one bounded bucket LIST. The cache keeps the Drive header cheap on
/// repeated navigation even when the drive monitor is catching up.
const QUOTA_TTL: Duration = Duration::from_secs(300);

static QUOTA_CACHE: OnceLock<std::sync::Mutex<Option<(Instant, QuotaResponse)>>> = OnceLock::new();

// ====== Handlers ======

#[derive(serde::Deserialize)]
pub struct AIChatBody {
    pub message: String,
    pub file_path: Option<String>,
    pub bucket: Option<String>,
    pub scope: Option<FileScope>,
    pub user_id: Option<String>,
}

#[derive(serde::Serialize)]
pub struct AIChatResponse {
    pub reply: String,
}

#[derive(QueryableByName)]
struct PublicLinkRow {
    #[diesel(sql_type = Text)]
    bucket: String,
    #[diesel(sql_type = Text)]
    key: String,
    #[diesel(sql_type = Text)]
    path: String,
    #[diesel(sql_type = Text)]
    share_token: String,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    expires_at: Option<chrono::DateTime<chrono::Utc>>,
    #[diesel(sql_type = Bool)]
    revoked: bool,
}

mod ai_chat_handler;
mod archive_ar;
mod archive_common;
mod archive_compress;
mod archive_compress_handler;
mod archive_cpio;
mod archive_extract_handler;
mod archive_format;
mod archive_list_handler;
mod archive_safe;
mod archive_service;
mod archive_tar;
mod archive_types;
mod archive_unsupported;
mod archive_zip;
mod bucket_scope;
mod cached_quota;
mod delete_bot;
mod export_admission;
mod export_archive;
mod file_metadata;
mod folder_delete;
mod list_files;
mod list_page;
mod list_trash;
mod move_file;
mod open_file;
mod public_link_url;
mod read_scope;
mod search_files;
mod search_folders;
mod share_email;
mod share_email_send;
mod share_guard;
mod share_paths;
mod share_recipients;
mod transfer;
mod trash_empty;
mod trash_folder;
mod trash_preview;
mod upload_binary;
mod version_list_body;

#[cfg(test)]
#[path = "archive_tests.rs"]
mod archive_tests;
#[cfg(test)]
#[path = "archive_unsupported_tests.rs"]
mod archive_unsupported_tests;
#[cfg(test)]
#[path = "bucket_scope_tests.rs"]
mod bucket_scope_tests;
#[cfg(test)]
#[path = "delete_bot_tests.rs"]
mod delete_bot_tests;
#[cfg(test)]
#[path = "keys_tests.rs"]
mod keys_tests;
#[cfg(test)]
#[path = "public_link_tests.rs"]
mod public_link_tests;
#[cfg(test)]
#[path = "quota_cache_tests.rs"]
mod quota_cache_tests;
#[cfg(test)]
#[path = "read_scope_tests.rs"]
mod read_scope_tests;

pub use ai_chat_handler::*;
pub use archive_compress_handler::*;
pub use archive_extract_handler::*;
pub use archive_list_handler::*;
pub use bucket_scope::*;
use cached_quota::*;
pub use delete_bot::*;
pub use export_archive::*;
pub use file_metadata::*;
pub use list_files::*;
pub use list_trash::*;
pub use move_file::*;
pub use open_file::*;
pub use public_link_url::*;
use read_scope::*;
pub use search_files::*;
pub use share_email::*;
pub use share_guard::*;
pub use share_paths::*;
pub use share_recipients::*;
pub use transfer::*;
pub use trash_empty::*;
pub use trash_preview::*;
pub use upload_binary::*;
pub use version_list_body::*;
