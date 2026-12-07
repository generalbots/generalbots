//! Graph response parsing for the SharePoint surface (#3144).
//!
//! Split from [`super::graph`] so the URL builders stay pure and short: parsing
//! is where the ids are validated a second time (a provider can return an id the
//! caller could not have sent) and where the fixed field mask is turned into
//! typed rows, columns and libraries.

use super::graph::{next_page_token, safe_id, MAX_COLUMNS};
use super::types::{
    ColumnInfo, ColumnKind, GraphPage, Library, LibraryItem, ListInfo, ListRow, Site,
};
use serde_json::Value;
use std::collections::BTreeMap;

fn parse_ts(value: &Value) -> Option<chrono::DateTime<chrono::Utc>> {
    value
        .as_str()
        .and_then(|text| chrono::DateTime::parse_from_rfc3339(text).ok())
        .map(|at| at.with_timezone(&chrono::Utc))
}

fn next_token(json: &Value) -> Option<String> {
    json.get("@odata.nextLink")
        .and_then(Value::as_str)
        .and_then(next_page_token)
}

fn values(json: &Value) -> impl Iterator<Item = &Value> {
    json.get("value")
        .and_then(Value::as_array)
        .map(|items| items.iter())
        .into_iter()
        .flatten()
}

/// Parse a site page (both `/sites` and `getAllSites` use `value`).
pub fn parse_sites(json: &Value) -> GraphPage<Site> {
    let mut items = Vec::new();
    for raw in values(json) {
        let Some(id) = raw.get("id").and_then(Value::as_str).and_then(safe_id) else {
            continue;
        };
        let name = raw
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let display_name = raw
            .get("displayName")
            .and_then(Value::as_str)
            .unwrap_or(name.as_str())
            .to_string();
        items.push(Site {
            id: id.to_string(),
            name,
            display_name,
            web_url: raw
                .get("webUrl")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            last_modified: raw.get("lastModifiedDateTime").and_then(parse_ts),
        });
    }
    items.sort_by(|a, b| {
        a.display_name
            .to_lowercase()
            .cmp(&b.display_name.to_lowercase())
    });
    GraphPage {
        items,
        next_page_token: next_token(json),
    }
}

/// Parse a library page. Only `documentLibrary` drives are libraries; other
/// drive types are not addressable as a SharePoint library.
pub fn parse_libraries(json: &Value) -> GraphPage<Library> {
    let mut items = Vec::new();
    for raw in values(json) {
        let Some(id) = raw.get("id").and_then(Value::as_str).and_then(safe_id) else {
            continue;
        };
        let drive_type = raw
            .get("driveType")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if !drive_type.eq_ignore_ascii_case("documentLibrary") {
            continue;
        }
        items.push(Library {
            id: id.to_string(),
            name: raw
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            web_url: raw
                .get("webUrl")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            drive_type,
        });
    }
    GraphPage {
        items,
        next_page_token: next_token(json),
    }
}

/// Parse a list page.
pub fn parse_lists(json: &Value) -> GraphPage<ListInfo> {
    let mut items = Vec::new();
    for raw in values(json) {
        let Some(id) = raw.get("id").and_then(Value::as_str).and_then(safe_id) else {
            continue;
        };
        let name = raw
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let template = raw
            .get("list")
            .and_then(|list| list.get("template"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        items.push(ListInfo {
            id: id.to_string(),
            display_name: raw
                .get("displayName")
                .and_then(Value::as_str)
                .unwrap_or(name.as_str())
                .to_string(),
            name,
            description: raw
                .get("description")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(String::from),
            web_url: raw.get("webUrl").and_then(Value::as_str).map(String::from),
            template,
        });
    }
    items.sort_by(|a, b| {
        a.display_name
            .to_lowercase()
            .cmp(&b.display_name.to_lowercase())
    });
    GraphPage {
        items,
        next_page_token: next_token(json),
    }
}

/// Which column type a Graph column facet describes. Order matters: a
/// calculated column may also carry a `text` facet, but it is read-only.
pub fn column_kind(raw: &Value) -> ColumnKind {
    if raw.get("calculated").is_some() {
        return ColumnKind::Calculated;
    }
    if raw.get("choice").is_some() {
        return ColumnKind::Choice;
    }
    if raw.get("number").is_some() || raw.get("currency").is_some() {
        return ColumnKind::Number;
    }
    if raw.get("dateTime").is_some() {
        return ColumnKind::Date;
    }
    if raw.get("boolean").is_some() {
        return ColumnKind::Boolean;
    }
    if raw.get("person").is_some() {
        return ColumnKind::Person;
    }
    if raw.get("lookup").is_some() {
        return ColumnKind::Lookup;
    }
    if raw.get("term").is_some() {
        return ColumnKind::Term;
    }
    if raw.get("hyperlinkOrPicture").is_some() {
        return ColumnKind::Hyperlink;
    }
    if raw.get("text").is_some() {
        return ColumnKind::Text;
    }
    ColumnKind::Unknown
}

/// Parse a column page into typed columns.
pub fn parse_columns(json: &Value) -> Vec<ColumnInfo> {
    let mut columns = Vec::new();
    for raw in values(json) {
        let Some(internal_name) = raw.get("name").and_then(Value::as_str) else {
            continue;
        };
        if internal_name.is_empty() || internal_name.starts_with('@') {
            continue;
        }
        let kind = column_kind(raw);
        let choices = raw
            .get("choice")
            .and_then(|choice| choice.get("choices"))
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default();
        columns.push(ColumnInfo {
            internal_name: internal_name.to_string(),
            display_name: raw
                .get("displayName")
                .and_then(Value::as_str)
                .unwrap_or(internal_name)
                .to_string(),
            kind,
            required: raw
                .get("required")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            read_only: raw
                .get("readOnly")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            hidden: raw.get("hidden").and_then(Value::as_bool).unwrap_or(false),
            choices,
        });
        if columns.len() >= MAX_COLUMNS {
            break;
        }
    }
    columns
}

/// Parse a list-item page.
pub fn parse_rows(json: &Value) -> GraphPage<ListRow> {
    let mut rows = Vec::new();
    for raw in values(json) {
        if raw.get("deleted").is_some() {
            continue;
        }
        let Some(id) = raw.get("id").and_then(Value::as_str) else {
            continue;
        };
        if safe_id(id).is_none() {
            continue;
        }
        let mut fields = BTreeMap::new();
        if let Some(object) = raw.get("fields").and_then(Value::as_object) {
            for (name, value) in object {
                if name.starts_with('@') || name == "id" {
                    continue;
                }
                fields.insert(name.clone(), value.clone());
            }
        }
        rows.push(ListRow {
            id: id.to_string(),
            e_tag: raw.get("eTag").and_then(Value::as_str).map(String::from),
            modified_at: raw.get("lastModifiedDateTime").and_then(parse_ts),
            created_at: raw.get("createdDateTime").and_then(parse_ts),
            web_url: raw.get("webUrl").and_then(Value::as_str).map(String::from),
            fields,
        });
    }
    GraphPage {
        items: rows,
        next_page_token: next_token(json),
    }
}

/// Parse a library (drive) item page.
pub fn parse_library_items(json: &Value) -> GraphPage<LibraryItem> {
    let mut items = Vec::new();
    for raw in values(json) {
        if raw.get("deleted").is_some() {
            continue;
        }
        let Some(id) = raw.get("id").and_then(Value::as_str) else {
            continue;
        };
        let name = raw.get("name").and_then(Value::as_str).unwrap_or("");
        if name.is_empty() || safe_id(id).is_none() {
            continue;
        }
        let is_folder = raw.get("folder").is_some();
        items.push(LibraryItem {
            id: id.to_string(),
            name: name.to_string(),
            size_bytes: raw.get("size").and_then(Value::as_i64).unwrap_or(0),
            is_folder,
            mime_type: raw
                .get("file")
                .and_then(|file| file.get("mimeType"))
                .and_then(Value::as_str)
                .map(String::from),
            modified_at: raw.get("lastModifiedDateTime").and_then(parse_ts),
            web_url: raw.get("webUrl").and_then(Value::as_str).map(String::from),
            e_tag: raw.get("eTag").and_then(Value::as_str).map(String::from),
        });
    }
    items.sort_by(|a, b| {
        b.is_folder
            .cmp(&a.is_folder)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    GraphPage {
        items,
        next_page_token: next_token(json),
    }
}
