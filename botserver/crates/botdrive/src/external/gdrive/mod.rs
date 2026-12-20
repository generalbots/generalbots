//! Google Drive client (Drive API v3).
//!
//! Same two-phase shape as OneDrive, different vocabulary: the first sync
//! walks `files.list`, then `changes.getStartPageToken` captures a cursor and
//! every later pass is a `changes.list` replay. The page token is the only
//! state kept between runs.
//!
//! `files.list` is used only for the initial traversal. Polling it on a timer
//! is what gets a Google account rate-limited (`userRateLimitExceeded`) and
//! eventually blocked, so the delta path is the one that runs afterwards.

mod api;
mod auth;
pub(crate) mod browse;
pub(crate) mod browse_request;
pub(crate) mod formats;
mod parse;
pub(crate) mod transfer;

pub use api::{download, fetch_change_page, fetch_list_page, fetch_page, start_page_token};
pub use auth::{
    authorize_url, authorize_url_with_pkce, exchange_code, exchange_code_with_pkce, refresh_token,
    refresh_token_optional_secret, TokenSet,
};
pub use browse::{
    build_list_url, escape_query_value, parse_browse_page, parse_drive_page, query_expression,
    BrowseItem, BrowsePage, BrowseQuery, DrivePage, Owner, SharedDrive, BROWSE_FIELDS, ITEM_FIELDS,
};
pub use browse_request::{file_metadata, list_children, list_drives};
pub use formats::{
    default_export_format, export_file_name, export_formats, export_url, is_google_native,
    media_download_url, ExportFormat, GOOGLE_DOC, GOOGLE_DRAWING, GOOGLE_SHEET, GOOGLE_SLIDES,
};
pub use parse::{classify_status, parse_page};
pub(crate) use parse::{percent_encode, DRIVE_API};
#[cfg(test)]
pub(crate) use parse::FOLDER_MIME;
pub use transfer::{
    decide_export, import_is_duplicate, keep_both_name, resolve_export_format,
    safe_destination_key, ConflictPolicy, ExportDecision, PathIssue, RemoteVersion, TransferError,
    MAX_FOLDER_DEPTH, MAX_IMPORT_ITEMS, MAX_TRANSFER_BYTES,
};

#[cfg(test)]
#[path = "../gdrive_tests.rs"]
mod tests;
