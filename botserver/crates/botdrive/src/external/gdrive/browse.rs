//! Browsing Google Drive: shared drives, folder children, search and paging
//! (#3142).
//!
//! The sync client mirrors a whole account through the change feed; it never
//! answers "what is inside this folder?". This module is the explicit,
//! human-driven read: `drives.list` for the shared drives the account can see,
//! and `files.list` for folder browsing or search within the selected corpus.
//! The page token is passed straight through for both operations.
//!
//! Two rules from the issue:
//!
//! * a folder or file id is only ever a filter — the connection's grant decides
//!   what the API returns, so an id from another account yields an empty page,
//!   not a read;
//! * the field mask is fixed here rather than taken from the caller, so the
//!   response cannot be redirected to leak permission or token fields.

use super::formats::{self, ExportFormat};
use super::parse::{percent_encode, DRIVE_API, FOLDER_MIME};
use serde_json::Value;

/// Page size when the caller does not send one.
pub const DEFAULT_PAGE_SIZE: u32 = 100;
/// Upper bound on one page, so a caller cannot ask for the whole account.
pub const MAX_PAGE_SIZE: u32 = 1000;

/// Fields for one `files.list` page.
pub const BROWSE_FIELDS: &str = "nextPageToken,\
files(id,name,mimeType,size,modifiedTime,version,parents,owners(displayName,emailAddress),\
shared,webViewLink,trashed)";
/// Fields for one file. No page token.
pub const ITEM_FIELDS: &str = "id,name,mimeType,size,modifiedTime,version,parents,\
owners(displayName,emailAddress),shared,webViewLink,trashed";
/// Fields for `drives.list`.
pub const DRIVES_FIELDS: &str = "nextPageToken,drives(id,name,kind)";

/// An account owner as Drive reports it. Never used for authorization.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Owner {
    /// Display name, when the account shared one.
    pub display_name: Option<String>,
    /// E-mail address, when the account shared one.
    pub email_address: Option<String>,
}

/// One file or folder with the metadata the issue asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrowseItem {
    /// Drive id.
    pub id: String,
    /// Item name.
    pub name: String,
    /// MIME type.
    pub mime_type: Option<String>,
    /// Size in bytes (0 for a Google-native item, which reports no size).
    pub size_bytes: i64,
    /// Last modification.
    pub modified_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Owners as reported by Drive.
    pub owners: Vec<Owner>,
    /// Parent folder ids.
    pub parents: Vec<String>,
    /// True when the item is shared with someone besides the caller.
    pub shared: bool,
    /// Link that opens the item in the Drive web UI.
    pub web_view_link: Option<String>,
    /// Opaque version marker; the export conflict check reads it back.
    pub version: Option<String>,
    /// True for a folder.
    pub is_folder: bool,
    /// True for Google Docs/Sheets/Slides/Drawings/Forms — items with no bytes
    /// of their own that must be exported to a concrete format.
    pub google_native: bool,
}

impl BrowseItem {
    /// Concrete formats this item can be exported to; empty for a blob.
    pub fn export_formats(&self) -> &'static [ExportFormat] {
        formats::export_formats(self.mime_type.as_deref().unwrap_or(""))
    }
}

/// A folder listing page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrowsePage {
    /// Items in this page. Folders sort first, then name.
    pub items: Vec<BrowseItem>,
    /// Token for the next page; `None` on the last page.
    pub next_page_token: Option<String>,
}

/// A shared-drive listing page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DrivePage {
    /// Shared drives visible to the grant.
    pub drives: Vec<SharedDrive>,
    /// Token for the next page.
    pub next_page_token: Option<String>,
}

/// One shared drive.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SharedDrive {
    /// Drive id; used as `driveId` and as the corpus selector.
    pub id: String,
    /// Display name.
    pub name: String,
    /// `drive` for a shared drive.
    pub kind: Option<String>,
}

/// What to list. Folder ids are filters, never authority.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrowseQuery {
    /// Parent folder id, or `root` for the account root.
    pub parent_id: Option<String>,
    /// Shared drive id; switches the corpus to that drive.
    pub drive_id: Option<String>,
    /// Name (or full-text) search term.
    pub search: Option<String>,
    /// Continue a traversal.
    pub page_token: Option<String>,
    /// Requested page size (clamped).
    pub page_size: u32,
    /// Search the whole document, not just the name.
    pub full_text: bool,
    /// Return folders only.
    pub folders_only: bool,
}

impl BrowseQuery {
    /// Clamped page size.
    pub fn limit(&self) -> u32 {
        match self.page_size {
            0 => DEFAULT_PAGE_SIZE,
            size => size.min(MAX_PAGE_SIZE),
        }
    }
}

/// Escape one value for a Drive `q` expression: a backslash and the single
/// quote that delimits the literal are the only characters that can break out.
pub fn escape_query_value(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\'', "\\'")
}

/// Build the `q` expression for a listing. The `trashed = false` clause is
/// always present: a caller asking for a folder must not see its trash.
pub fn query_expression(query: &BrowseQuery) -> String {
    let mut clauses: Vec<String> = vec!["trashed = false".to_string()];
    if let Some(parent) = query
        .parent_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        clauses.push(format!("'{}' in parents", escape_query_value(parent)));
    }
    if query.folders_only {
        clauses.push(format!("mimeType = '{FOLDER_MIME}'"));
    }
    if let Some(term) = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let field = if query.full_text { "fullText" } else { "name" };
        clauses.push(format!("{field} contains '{}'", escape_query_value(term)));
    }
    clauses.join(" and ")
}

/// Build the `files.list` URL for one page. Pure, so the query builder is
/// asserted without a network.
pub fn build_list_url(query: &BrowseQuery) -> String {
    let mut params: Vec<(String, String)> = Vec::new();
    params.push(("pageSize".to_string(), query.limit().to_string()));
    params.push(("fields".to_string(), BROWSE_FIELDS.to_string()));
    params.push(("q".to_string(), query_expression(query)));
    if let Some(token) = query
        .page_token
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        params.push(("pageToken".to_string(), token.to_string()));
    }
    if let Some(drive) = query
        .drive_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        // Without the corpus selector `files.list` searches only My Drive even
        // when the account can see the shared drive.
        params.push(("corpora".to_string(), "drive".to_string()));
        params.push(("driveId".to_string(), drive.to_string()));
        params.push(("includeItemsFromAllDrives".to_string(), "true".to_string()));
        params.push(("supportsAllDrives".to_string(), "true".to_string()));
    } else if query.parent_id.is_none() && query.search.is_some() {
        params.push(("corpora".to_string(), "user".to_string()));
        params.push(("includeItemsFromAllDrives".to_string(), "false".to_string()));
    }
    let encoded: Vec<String> = params
        .iter()
        .map(|(key, value)| format!("{key}={}", percent_encode(value)))
        .collect();
    format!("{DRIVE_API}/files?{}", encoded.join("&"))
}

/// Parse one `files.list` page. Trashed entries and entries without an id or
/// name are dropped: the UI cannot act on either.
pub fn parse_browse_page(json: &Value) -> BrowsePage {
    let items = json
        .get("files")
        .and_then(Value::as_array)
        .map(|files| files.iter().filter_map(parse_item).collect())
        .unwrap_or_default();
    BrowsePage {
        items,
        next_page_token: json
            .get("nextPageToken")
            .and_then(Value::as_str)
            .filter(|token| !token.is_empty())
            .map(String::from),
    }
}

/// Parse one `drives.list` page.
pub fn parse_drive_page(json: &Value) -> DrivePage {
    let drives = json
        .get("drives")
        .and_then(Value::as_array)
        .map(|drives| {
            drives
                .iter()
                .filter_map(|drive| {
                    let id = drive.get("id").and_then(Value::as_str)?;
                    let name = drive.get("name").and_then(Value::as_str).unwrap_or("");
                    if id.is_empty() {
                        return None;
                    }
                    Some(SharedDrive {
                        id: id.to_string(),
                        name: if name.is_empty() {
                            id.to_string()
                        } else {
                            name.to_string()
                        },
                        kind: drive.get("kind").and_then(Value::as_str).map(String::from),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    DrivePage {
        drives,
        next_page_token: json
            .get("nextPageToken")
            .and_then(Value::as_str)
            .filter(|token| !token.is_empty())
            .map(String::from),
    }
}

pub(super) fn parse_item(file: &Value) -> Option<BrowseItem> {
    if file.get("trashed").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let id = file.get("id").and_then(Value::as_str)?;
    if id.is_empty() {
        return None;
    }
    let name = file.get("name").and_then(Value::as_str).unwrap_or("");
    if name.is_empty() {
        return None;
    }
    let mime_type = file
        .get("mimeType")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(String::from);
    let is_folder = mime_type.as_deref() == Some(FOLDER_MIME);
    let owners = file
        .get("owners")
        .and_then(Value::as_array)
        .map(|owners| {
            owners
                .iter()
                .map(|owner| Owner {
                    display_name: owner
                        .get("displayName")
                        .and_then(Value::as_str)
                        .filter(|value| !value.is_empty())
                        .map(String::from),
                    email_address: owner
                        .get("emailAddress")
                        .and_then(Value::as_str)
                        .filter(|value| !value.is_empty())
                        .map(String::from),
                })
                .collect()
        })
        .unwrap_or_default();
    let parents = file
        .get("parents")
        .and_then(Value::as_array)
        .map(|parents| {
            parents
                .iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    Some(BrowseItem {
        id: id.to_string(),
        name: name.to_string(),
        size_bytes: file
            .get("size")
            .and_then(|size| match size {
                Value::String(value) => value.parse::<i64>().ok(),
                Value::Number(number) => number.as_i64(),
                _ => None,
            })
            .unwrap_or(0),
        modified_at: file
            .get("modifiedTime")
            .and_then(Value::as_str)
            .and_then(crate::external::onedrive::parse_ts),
        owners,
        parents,
        shared: file.get("shared").and_then(Value::as_bool).unwrap_or(false),
        web_view_link: file
            .get("webViewLink")
            .and_then(Value::as_str)
            .map(String::from),
        version: file
            .get("version")
            .and_then(Value::as_str)
            .map(String::from),
        is_folder,
        google_native: !is_folder
            && mime_type
                .as_deref()
                .is_some_and(|mime| mime.starts_with("application/vnd.google-apps.")),
        mime_type,
    })
}
