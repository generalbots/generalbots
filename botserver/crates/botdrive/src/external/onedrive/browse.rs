//! Browsing OneDrive: folder children, search, shared items and paging (#3143).
//!
//! The sync client replays Graph's `delta` feed and never answers "what is
//! inside this folder?" ([`super::delta`]). This module is the explicit,
//! human-driven read:
//!
//! * `root/children` or `items/{id}/children` for the selected folder;
//! * `root/search(q='…')` or `items/{id}/search(q='…')` for a name search;
//! * `sharedWithMe` for the items other accounts shared with this one.
//!
//! Two rules follow the Google Drive surface (#3142):
//!
//! * a folder or item id is only a filter — the stored grant decides what Graph
//!   returns, so an id from another account yields an empty page, not a read;
//! * the field mask (`$select`) is fixed here, never taken from the caller, so
//!   the response cannot be redirected at permission or token fields.
//!
//! Paging is Graph's own `@odata.nextLink`. Only its `$skiptoken` is kept: the
//! UI receives an opaque token and the server rebuilds the URL, so a caller can
//! never point the request at another host.

use super::delta::{percent_encode, GRAPH_BASE};
use super::parse_ts;
use super::preview::{is_office_name, preview_kind, PreviewKind};
use chrono::{DateTime, Utc};
use serde_json::Value;

/// Page size when the caller does not send one.
pub const DEFAULT_PAGE_SIZE: u32 = 100;
/// Upper bound on one page, so a caller cannot ask for the whole account.
pub const MAX_PAGE_SIZE: u32 = 1000;
/// Longest search term accepted; longer input is truncated, not rejected.
pub const MAX_SEARCH_CHARS: usize = 200;
/// Longest opaque page token accepted.
pub const MAX_PAGE_TOKEN_CHARS: usize = 2048;
/// Longest item id accepted.
pub const MAX_ITEM_ID_CHARS: usize = 200;

/// The Graph fields one page carries. Fixed: no permission or token fields.
pub const ITEM_SELECT: &str = "id,name,size,file,folder,lastModifiedDateTime,createdDateTime,\
parentReference,webUrl,eTag,cTag,shared,remoteItem,deleted";

/// One file or folder with the metadata the issue asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrowseItem {
    /// Graph item id.
    pub id: String,
    /// Item name.
    pub name: String,
    /// Size in bytes; 0 for a folder.
    pub size_bytes: i64,
    /// MIME type when Graph reports one.
    pub mime_type: Option<String>,
    /// True for a folder.
    pub is_folder: bool,
    /// True for a Word/Excel/PowerPoint/Visio/OneNote document.
    pub is_office: bool,
    /// What the window can preview.
    pub preview: PreviewKind,
    /// Last modification.
    pub modified_at: Option<DateTime<Utc>>,
    /// Creation time.
    pub created_at: Option<DateTime<Utc>>,
    /// Parent folder id.
    pub parent_id: Option<String>,
    /// Link that opens the item in the OneDrive web UI.
    pub web_url: Option<String>,
    /// Entity tag: changes when the item or its metadata changes.
    pub e_tag: Option<String>,
    /// Content tag: changes only when the content changes — the export
    /// conflict check compares this one.
    pub c_tag: Option<String>,
    /// True when the item was shared with this account by someone else.
    pub shared: bool,
}

impl BrowseItem {
    /// Version marker the conflict check compares. `cTag` wins because a
    /// metadata-only edit must not look like a content conflict.
    pub fn version(&self) -> Option<&str> {
        self.c_tag.as_deref().or(self.e_tag.as_deref())
    }
}

/// A folder listing page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrowsePage {
    /// Items in this page. Folders sort first, then name.
    pub items: Vec<BrowseItem>,
    /// Opaque `$skiptoken` for the next page; `None` on the last page.
    pub next_page_token: Option<String>,
}

/// What to list. Folder ids are filters, never authority.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrowseQuery {
    /// Folder id; `None` or `root` means the drive root.
    pub folder_id: Option<String>,
    /// Name search term.
    pub search: Option<String>,
    /// Continue a traversal with the token a previous page returned.
    pub page_token: Option<String>,
    /// Requested page size (clamped).
    pub page_size: u32,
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

    /// True when this query searches instead of listing a folder.
    pub fn is_search(&self) -> bool {
        self.search
            .as_deref()
            .map(str::trim)
            .is_some_and(|term| !term.is_empty())
    }
}

/// True when an id can be placed in a Graph URL path. Graph ids are opaque but
/// never contain a separator, whitespace or a control character; anything that
/// does is refused rather than encoded into a different resource.
pub fn safe_item_id(id: &str) -> Option<&str> {
    let id = id.trim();
    if id.is_empty() || id.chars().count() > MAX_ITEM_ID_CHARS {
        return None;
    }
    if id.contains('/') || id.contains('\\') || id.contains("..") {
        return None;
    }
    if id.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '!' | '-' | '_' | '.' | '=' | '+' | ':'))
    {
        return None;
    }
    Some(id)
}

/// True when an opaque skiptoken can be appended to a URL unchanged: it may not
/// contain a separator, a fragment or whitespace.
pub fn safe_page_token(token: &str) -> bool {
    let token = token.trim();
    if token.is_empty() || token.chars().count() > MAX_PAGE_TOKEN_CHARS {
        return false;
    }
    token.chars().all(|c| {
        c.is_ascii_alphanumeric() || matches!(c, '%' | '-' | '_' | '.' | '~' | ':' | '+' | '/')
    })
}

/// Normalize a search term into the `q='…'` literal.
///
/// Two things must survive the URL: the OData literal quote (doubled, so a term
/// can never close the literal) and every character that would split or alter
/// the query string (`&`, `#`, `+`, `%`, `?`, space). So the term is
/// percent-encoded first and only the doubled quote is restored — Graph decodes
/// the parameter and parses the literal from the decoded value.
pub fn escape_search_term(term: &str) -> String {
    let cleaned: String = term
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_SEARCH_CHARS)
        .collect();
    let doubled = cleaned.replace('\'', "''");
    super::delta::percent_encode(&doubled).replace("%27", "'")
}

fn with_params(base: String, query: &BrowseQuery) -> String {
    let mut params: Vec<String> = vec![
        format!("$top={}", query.limit()),
        format!("$select={}", percent_encode(ITEM_SELECT)),
    ];
    if let Some(token) = query
        .page_token
        .as_deref()
        .map(str::trim)
        .filter(|token| safe_page_token(token))
    {
        // Already URL-encoded by Graph; appended verbatim on purpose.
        params.push(format!("$skiptoken={token}"));
    }
    format!("{base}?{}", params.join("&"))
}

fn folder_base(folder_id: Option<&str>) -> String {
    match folder_id
        .and_then(safe_item_id)
        .filter(|id| !id.eq_ignore_ascii_case("root"))
    {
        Some(id) => format!(
            "{GRAPH_BASE}/me/drive/items/{}/children",
            percent_encode(id)
        ),
        None => format!("{GRAPH_BASE}/me/drive/root/children"),
    }
}

/// Build the listing URL for one page. Pure, so the query builder is asserted
/// without a network.
pub fn build_browse_url(query: &BrowseQuery) -> String {
    let base = if query.is_search() {
        let term = escape_search_term(query.search.as_deref().unwrap_or_default());
        match query
            .folder_id
            .as_deref()
            .and_then(safe_item_id)
            .filter(|id| !id.eq_ignore_ascii_case("root"))
        {
            Some(id) => format!(
                "{GRAPH_BASE}/me/drive/items/{}/search(q='{term}')",
                percent_encode(id)
            ),
            None => format!("{GRAPH_BASE}/me/drive/root/search(q='{term}')"),
        }
    } else {
        folder_base(query.folder_id.as_deref())
    };
    with_params(base, query)
}

/// Build the URL for `sharedWithMe` pages.
pub fn build_shared_url(page_token: Option<&str>, page_size: u32) -> String {
    let query = BrowseQuery {
        page_token: page_token.map(String::from),
        page_size,
        ..BrowseQuery::default()
    };
    with_params(format!("{GRAPH_BASE}/me/drive/sharedWithMe"), &query)
}

/// Build the URL for one item's metadata (no paging). `root` addresses the
/// drive itself, which Graph serves from a different path than a real item.
pub fn build_item_url(item_id: &str) -> Option<String> {
    let id = safe_item_id(item_id)?;
    if id.eq_ignore_ascii_case("root") {
        return Some(format!(
            "{GRAPH_BASE}/me/drive/root?$select={}",
            percent_encode(ITEM_SELECT)
        ));
    }
    Some(format!(
        "{GRAPH_BASE}/me/drive/items/{}?$select={}",
        percent_encode(id),
        percent_encode(ITEM_SELECT)
    ))
}

/// The item's content URL. Graph redirects to a short-lived pre-authenticated
/// URL; `reqwest` drops the bearer token on that cross-host hop.
pub fn build_content_url(item_id: &str) -> Option<String> {
    let id = safe_item_id(item_id)?;
    Some(format!(
        "{GRAPH_BASE}/me/drive/items/{}/content",
        percent_encode(id)
    ))
}

/// Extract the `$skiptoken` from an `@odata.nextLink`, or `None` when the page
/// closes the listing. The returned value is still encoded and safe to append.
pub fn next_skiptoken(next_link: &str) -> Option<String> {
    let lowered = next_link.to_ascii_lowercase();
    let marker = ["$skiptoken=", "%24skiptoken="]
        .iter()
        .find_map(|marker| lowered.find(marker).map(|at| (at, marker.len())))?;
    let tail = &next_link[marker.0 + marker.1..];
    let end = tail.find(['&', '#']).unwrap_or(tail.len());
    let token = &tail[..end];
    if safe_page_token(token) {
        Some(token.to_string())
    } else {
        None
    }
}

/// Parse one `children`/`search`/`sharedWithMe` page.
pub fn parse_page(json: &Value, folders_only: bool) -> BrowsePage {
    let mut items: Vec<BrowseItem> = json
        .get("value")
        .and_then(Value::as_array)
        .map(|values| values.iter().filter_map(parse_item).collect())
        .unwrap_or_default();
    if folders_only {
        items.retain(|item| item.is_folder);
    }
    items.sort_by(|a, b| {
        b.is_folder
            .cmp(&a.is_folder)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    BrowsePage {
        items,
        next_page_token: json
            .get("@odata.nextLink")
            .and_then(Value::as_str)
            .and_then(next_skiptoken),
    }
}

pub(super) fn parse_item(raw: &Value) -> Option<BrowseItem> {
    if raw.get("deleted").is_some() {
        return None;
    }
    // A shared item arrives wrapped in `remoteItem`; the wrapper carries no
    // name or type of its own.
    let (item, shared) = match raw.get("remoteItem") {
        Some(remote) if remote.is_object() => (remote, true),
        _ => (
            raw,
            raw.get("shared").and_then(Value::as_bool).unwrap_or(false),
        ),
    };
    let id = item.get("id").and_then(Value::as_str)?;
    if safe_item_id(id).is_none() {
        return None;
    }
    let name = item.get("name").and_then(Value::as_str).unwrap_or("");
    if name.is_empty() {
        return None;
    }
    let is_folder = item.get("folder").is_some();
    let mime_type = item
        .get("file")
        .and_then(|file| file.get("mimeType"))
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(String::from);
    let is_office = !is_folder && is_office_name(name);
    Some(BrowseItem {
        id: id.to_string(),
        name: name.to_string(),
        size_bytes: item.get("size").and_then(Value::as_i64).unwrap_or(0),
        mime_type: mime_type.clone(),
        is_folder,
        is_office,
        preview: if is_folder {
            PreviewKind::None
        } else {
            preview_kind(mime_type.as_deref(), name)
        },
        modified_at: item
            .get("lastModifiedDateTime")
            .and_then(Value::as_str)
            .and_then(parse_ts),
        created_at: item
            .get("createdDateTime")
            .and_then(Value::as_str)
            .and_then(parse_ts),
        parent_id: item
            .get("parentReference")
            .and_then(|parent| parent.get("id"))
            .and_then(Value::as_str)
            .map(String::from),
        web_url: item.get("webUrl").and_then(Value::as_str).map(String::from),
        e_tag: item.get("eTag").and_then(Value::as_str).map(String::from),
        c_tag: item.get("cTag").and_then(Value::as_str).map(String::from),
        shared,
    })
}
