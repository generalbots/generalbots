//! Microsoft Graph client for OneDrive.
//!
//! Sync uses the `delta` endpoint, not `children`: the first call walks the
//! tree (`@odata.nextLink` until exhausted) and hands back an
//! `@odata.deltaLink`; every later call replays just the changes since that
//! link. That is what makes this affordable — a `files.list` poll is O(corpus)
//! and burns the org's Graph quota.
//!
//! The explicit file surface (#3143) is the other half: [`browse`] answers
//! "what is in this folder?", [`browse_request`] performs the paged GETs and
//! [`write`] prepares a folder-addressed upload with the `If-Match` guard. The
//! import/export jobs and the HTTP routes live one level up.
//!
//! Parsing is separated from the HTTP calls so it can be unit-tested without a
//! network.

mod auth;
pub(crate) mod browse;
pub(crate) mod browse_request;
mod delta;
pub(crate) mod preview;
pub(crate) mod write;

pub use auth::{
    authorize_url, authorize_url_with_pkce, authorize_url_with_scopes, exchange_code,
    exchange_code_with_pkce, exchange_code_with_scope, refresh_token,
    refresh_token_optional_secret, refresh_token_with_scope, CodeExchange, TokenSet,
    ONEDRIVE_SCOPES,
};
pub use browse::{
    build_browse_url, build_content_url, build_item_url, build_shared_url, escape_search_term,
    next_skiptoken, parse_page, safe_item_id, safe_page_token, BrowseItem, BrowsePage, BrowseQuery,
    DEFAULT_PAGE_SIZE, ITEM_SELECT, MAX_PAGE_SIZE,
};
pub use browse_request::{item_metadata, list_items, list_shared};
pub use delta::{classify_status, download, fetch_page, parse_delta};
pub use preview::{is_office_name, preview_kind, PreviewKind};
pub use write::{build_upload, send, FolderUpload};

/// The shared transfer contract, re-exported so both provider surfaces are
/// consumed through one vocabulary (#3143).
pub mod transfer {
    pub use crate::external::transfer_rules::{
        decide_export, import_is_duplicate, keep_both_name, safe_destination_key, ConflictPolicy,
        ExportDecision, PathIssue, RemoteVersion, MAX_FOLDER_DEPTH, MAX_IMPORT_ITEMS,
        MAX_TRANSFER_BYTES,
    };
}

pub(crate) use delta::{parse_ts, percent_encode, GRAPH_BASE};

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

/// The file-surface contract tests (#3143), shared with the transfer rules.
#[cfg(test)]
#[path = "../onedrive_transfer_tests.rs"]
mod transfer_tests;
