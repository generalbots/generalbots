//! Graph URL builders for SharePoint sites, libraries and lists (#3144).
//!
//! Pure by construction: every URL can be asserted without a network. Two rules
//! carry over from the OneDrive surface (#3143):
//!
//! * ids are only selectors — the stored grant decides what Graph returns, so an
//!   id from another tenant yields `404`/`403`, never a cross-tenant read;
//! * field masks (`$select`) are fixed here, never taken from the caller, so a
//!   response cannot be redirected at permission or token fields.
//!
//! Paging is Graph's `@odata.nextLink`. Only its opaque `$skiptoken` is kept and
//! returned to the client; the server rebuilds the URL, so a caller can never
//! point the request at another host. Response parsing lives in
//! [`super::parse`].

use super::types::PageQuery;
use crate::external::onedrive::GRAPH_BASE;

/// Page size when the caller does not send one.
pub const DEFAULT_PAGE_SIZE: u32 = 100;
/// Upper bound on one page; Graph refuses a larger `$top` for list items.
pub const MAX_PAGE_SIZE: u32 = 500;
/// Longest search term accepted.
pub const MAX_SEARCH_CHARS: usize = 200;
/// Longest opaque page token accepted.
pub const MAX_PAGE_TOKEN_CHARS: usize = 2048;
/// Longest id accepted (a site id already packs a host and two GUIDs).
pub const MAX_ID_CHARS: usize = 400;
/// Columns one list may expose; a list beyond this is not a business table.
pub const MAX_COLUMNS: usize = 500;

/// Fields a site page carries.
pub const SITE_SELECT: &str = "id,name,displayName,webUrl,lastModifiedDateTime,root";
/// Fields a list page carries.
pub const LIST_SELECT: &str =
    "id,name,displayName,description,webUrl,list,system,lastModifiedDateTime";
/// Fields a library (drive) page carries.
pub const LIBRARY_SELECT: &str = "id,name,description,webUrl,driveType";
/// Fields a library item page carries.
pub const LIBRARY_ITEM_SELECT: &str = "id,name,size,file,folder,lastModifiedDateTime,\
createdDateTime,parentReference,webUrl,eTag,cTag,deleted";
/// Column facets needed to type a column and validate a mapping.
pub const COLUMN_SELECT: &str = "id,name,displayName,description,required,hidden,readOnly,\
text,choice,number,dateTime,boolean,person,lookup,calculated,hyperlinkOrPicture,term,currency,\
contentApprovalStatus,thumbnail,indexed";

/// Clamp a requested page size.
pub fn page_limit(query: &PageQuery) -> u32 {
    match query.page_size {
        0 => DEFAULT_PAGE_SIZE,
        size => size.min(MAX_PAGE_SIZE),
    }
}

/// True when an id is safe to place in a Graph path segment. Graph ids are
/// opaque (`host,guid,guid`, `b!…`, a decimal item id); anything carrying a
/// separator, a control character or a relative segment is refused rather than
/// encoded into a different resource.
pub fn safe_id(id: &str) -> Option<&str> {
    let id = id.trim();
    if id.is_empty() || id.chars().count() > MAX_ID_CHARS {
        return None;
    }
    if id.contains('/') || id.contains('\\') || id.contains("..") {
        return None;
    }
    if id.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    if id.contains(['?', '#', '&', '"', '\'']) {
        return None;
    }
    if !id.chars().all(|c| {
        c.is_ascii_alphanumeric()
            || matches!(
                c,
                '!' | '-' | '_' | '.' | '=' | '+' | ':' | ',' | '%' | '@' | '~'
            )
    }) {
        return None;
    }
    Some(id)
}

/// Percent-encode a query value so it cannot split the URL.
fn encode(value: &str) -> String {
    value
        .chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' | '~' => c.to_string(),
            other => other
                .to_string()
                .bytes()
                .map(|b| format!("%{b:02X}"))
                .collect::<String>(),
        })
        .collect()
}

fn with_params(base: String, params: Vec<String>) -> String {
    if params.is_empty() {
        return base;
    }
    let separator = if base.contains('?') { '&' } else { '?' };
    format!("{base}{separator}{}", params.join("&"))
}

fn paging_params(query: &PageQuery, select: &str) -> Vec<String> {
    let mut params = vec![
        format!("$top={}", page_limit(query)),
        format!("$select={}", encode(select)),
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
    params
}

/// True when an opaque skiptoken can be appended to a URL unchanged.
pub fn safe_page_token(token: &str) -> bool {
    let token = token.trim();
    if token.is_empty() || token.chars().count() > MAX_PAGE_TOKEN_CHARS {
        return false;
    }
    token.chars().all(|c| {
        c.is_ascii_alphanumeric()
            || matches!(c, '%' | '-' | '_' | '.' | '~' | ':' | '+' | '/' | '=')
    })
}

/// Extract the `$skiptoken` from an `@odata.nextLink`, or `None` when the page
/// closes the listing.
pub fn next_page_token(next_link: &str) -> Option<String> {
    let lowered = next_link.to_ascii_lowercase();
    let (at, len) = ["$skiptoken=", "%24skiptoken="]
        .iter()
        .find_map(|marker| lowered.find(marker).map(|at| (at, marker.len())))?;
    let tail = &next_link[at + len..];
    let end = tail.find(['&', '#']).unwrap_or(tail.len());
    let token = &tail[..end];
    if safe_page_token(token) {
        Some(token.to_string())
    } else {
        None
    }
}

/// Normalize a site search term. Empty means "every site this grant sees",
/// which Graph serves from `getAllSites`.
pub fn normalize_search(term: &str) -> Option<String> {
    let cleaned: String = term
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_SEARCH_CHARS)
        .collect();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

/// `GET /sites` (search) or `GET /sites/getAllSites` (no term).
pub fn build_sites_url(query: &PageQuery, search: Option<&str>) -> String {
    match normalize_search(search.unwrap_or_default()) {
        Some(term) => {
            let mut params = vec![
                format!("search={}", encode(&term)),
                format!("$select={}", encode(SITE_SELECT)),
            ];
            params.extend(paging_params(query, SITE_SELECT));
            with_params(format!("{GRAPH_BASE}/sites"), params)
        }
        // `getAllSites` is Graph's own collection: it accepts no field mask or
        // page size, only the continuation token it returned.
        None => {
            let base = format!("{GRAPH_BASE}/sites/getAllSites");
            match query
                .page_token
                .as_deref()
                .map(str::trim)
                .filter(|token| safe_page_token(token))
            {
                Some(token) => with_params(base, vec![format!("$skiptoken={token}")]),
                None => base,
            }
        }
    }
}

fn site_path(site_id: &str) -> Option<String> {
    safe_id(site_id).map(|id| format!("{GRAPH_BASE}/sites/{id}"))
}

/// `GET /sites/{id}/lists` — every list of a site, libraries included.
pub fn build_lists_url(site_id: &str, query: &PageQuery) -> Option<String> {
    let base = format!("{}/lists", site_path(site_id)?);
    Some(with_params(base, paging_params(query, LIST_SELECT)))
}

/// `GET /sites/{id}/drives` — the document libraries of a site.
pub fn build_libraries_url(site_id: &str, query: &PageQuery) -> Option<String> {
    let base = format!("{}/drives", site_path(site_id)?);
    Some(with_params(base, paging_params(query, LIBRARY_SELECT)))
}

/// `GET /drives/{id}/root/children` or `items/{item}/children`.
pub fn build_library_url(
    drive_id: &str,
    folder_id: Option<&str>,
    query: &PageQuery,
) -> Option<String> {
    let drive = safe_id(drive_id)?;
    let base = match folder_id
        .and_then(safe_id)
        .filter(|id| !id.eq_ignore_ascii_case("root"))
    {
        Some(item) => format!("{GRAPH_BASE}/drives/{drive}/items/{item}/children"),
        None => format!("{GRAPH_BASE}/drives/{drive}/root/children"),
    };
    Some(with_params(base, paging_params(query, LIBRARY_ITEM_SELECT)))
}

/// `GET /sites/{site}/lists/{list}/columns`.
pub fn build_columns_url(site_id: &str, list_id: &str) -> Option<String> {
    let site = site_path(site_id)?;
    let list = safe_id(list_id)?;
    Some(with_params(
        format!("{site}/lists/{list}/columns"),
        vec![format!("$select={}", encode(COLUMN_SELECT))],
    ))
}

/// `GET /sites/{site}/lists/{list}/items?expand=fields`.
pub fn build_items_url(site_id: &str, list_id: &str, query: &PageQuery) -> Option<String> {
    let site = site_path(site_id)?;
    let list = safe_id(list_id)?;
    let mut params = vec!["expand=fields".to_string()];
    params.extend(paging_params(
        query,
        "id,eTag,lastModifiedDateTime,createdDateTime,webUrl",
    ));
    Some(with_params(format!("{site}/lists/{list}/items"), params))
}

/// `POST /sites/{site}/lists/{list}/items`.
pub fn build_create_item_url(site_id: &str, list_id: &str) -> Option<String> {
    let site = site_path(site_id)?;
    let list = safe_id(list_id)?;
    Some(format!("{site}/lists/{list}/items"))
}

/// `PATCH /sites/{site}/lists/{list}/items/{item}/fields`.
pub fn build_item_fields_url(site_id: &str, list_id: &str, item_id: &str) -> Option<String> {
    let site = site_path(site_id)?;
    let list = safe_id(list_id)?;
    let item = safe_id(item_id)?;
    Some(format!("{site}/lists/{list}/items/{item}/fields"))
}
