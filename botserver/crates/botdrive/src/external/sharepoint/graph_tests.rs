//! SharePoint browse contract tests (#3144): URL safety, paging, column
//! typing, row parsing and the bounded retry policy. Every decision is pure, so
//! no Graph server and no database are involved.

use super::graph::*;
use super::parse::{parse_columns, parse_libraries, parse_library_items, parse_lists, parse_rows};
use super::request::{classify, retry_delay, MAX_ATTEMPTS, MAX_BACKOFF_SECS};
use super::types::{ColumnKind, PageQuery};
use crate::external::surface::SurfaceCode;
use chrono::Timelike;
use serde_json::json;

fn page(token: Option<&str>, size: u32) -> PageQuery {
    PageQuery {
        page_token: token.map(String::from),
        page_size: size,
    }
}

#[test]
fn library_paging_clamps_the_page_and_forwards_the_skiptoken() {
    let url = build_libraries_url(
        "contoso.sharepoint.com,2c0b7a1f,9e2e4a10",
        &page(Some("abc%3D2"), 9999),
    )
    .expect("valid site id");
    assert!(url.contains("$top=500"), "page size is clamped: {url}");
    assert!(url.contains("$skiptoken=abc%3D2"), "{url}");
    assert!(url.contains("/sites/contoso.sharepoint.com,2c0b7a1f,9e2e4a10/drives"));

    let root = build_library_url("b!abc-123", None, &PageQuery::default()).expect("valid drive");
    assert!(root.contains("/drives/b!abc-123/root/children"), "{root}");
    assert!(
        root.contains("$top=100"),
        "default page size applies: {root}"
    );
    assert!(!root.contains("$skiptoken="));

    let folder =
        build_library_url("b!abc-123", Some("01ABC9"), &page(None, 50)).expect("valid folder");
    assert!(folder.contains("/items/01ABC9/children"), "{folder}");

    let unsafe_token =
        build_library_url("b!abc-123", None, &page(Some("a&b=c"), 10)).expect("valid drive");
    assert!(!unsafe_token.contains("skiptoken"), "{unsafe_token}");
}

#[test]
fn sites_url_searches_or_lists_every_accessible_site() {
    let all = build_sites_url(&PageQuery::default(), None);
    assert!(all.contains("/sites/getAllSites"), "{all}");
    assert!(
        !all.contains("$select="),
        "getAllSites takes no field mask: {all}"
    );

    let continued = build_sites_url(&page(Some("tok%3D1"), 0), None);
    assert!(continued.contains("$skiptoken=tok%3D1"), "{continued}");

    let search = build_sites_url(&PageQuery::default(), Some("contoso legal"));
    assert!(search.contains("/sites?"), "{search}");
    assert!(search.contains("search=contoso%20legal"), "{search}");
    assert!(search.contains("$select="), "the mask is fixed: {search}");
}

#[test]
fn ids_refuse_traversal_but_accept_graph_shapes() {
    assert_eq!(
        safe_id("contoso.sharepoint.com,g1,g2"),
        Some("contoso.sharepoint.com,g1,g2")
    );
    assert_eq!(safe_id("b!abc-123_4"), Some("b!abc-123_4"));
    assert!(safe_id("../other-site").is_none());
    assert!(safe_id("sites/other").is_none());
    assert!(safe_id("site id").is_none());
    assert!(safe_id("site?id=1").is_none());
    assert!(safe_id("").is_none());
}

#[test]
fn next_page_token_is_extracted_and_never_injects_query_parts() {
    let link = "https://graph.microsoft.com/v1.0/sites?$skiptoken=abcDEF%3d2&$top=100";
    assert_eq!(next_page_token(link).as_deref(), Some("abcDEF%3d2"));
    let injected = "https://graph.microsoft.com/v1.0/sites?$skiptoken=abc&evil=1";
    assert_eq!(next_page_token(injected).as_deref(), Some("abc"));
    assert!(next_page_token("https://graph.microsoft.com/v1.0/sites").is_none());
    assert!(next_page_token("https://graph.microsoft.com/v1.0/sites?$skiptoken=").is_none());
}

#[test]
fn libraries_page_keeps_only_document_libraries() {
    let fixture = json!({
        "value": [
            { "id": "b!docs", "name": "Documents", "webUrl": "https://x/Documents",
              "driveType": "documentLibrary" },
            { "id": "b!personal", "name": "Alice", "webUrl": "https://x/Alice",
              "driveType": "business" }
        ],
        "@odata.nextLink": "https://graph.microsoft.com/v1.0/sites/x/drives?$skiptoken=next1"
    });
    let page = parse_libraries(&fixture);
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].name, "Documents");
    assert_eq!(page.next_page_token.as_deref(), Some("next1"));
}

#[test]
fn lists_carry_their_template_and_library_flag() {
    let fixture = json!({
        "value": [
            { "id": "11111111-1111-1111-1111-111111111111", "name": "Documents",
              "displayName": "Documents", "list": { "template": "documentLibrary" } },
            { "id": "22222222-2222-2222-2222-222222222222", "name": "Contacts",
              "displayName": "Contacts", "list": { "template": "genericList" },
              "description": "People" }
        ]
    });
    let page = parse_lists(&fixture);
    assert_eq!(page.items.len(), 2);
    let documents = page
        .items
        .iter()
        .find(|list| list.name == "Documents")
        .expect("documents list");
    let contacts = page
        .items
        .iter()
        .find(|list| list.name == "Contacts")
        .expect("contacts list");
    assert!(documents.is_library());
    assert!(!contacts.is_library());
    assert_eq!(contacts.description.as_deref(), Some("People"));
}

#[test]
fn columns_are_typed_by_their_facet() {
    let fixture = json!({
        "value": [
            { "name": "Title", "displayName": "Title", "required": true, "text": {} },
            { "name": "Amount", "displayName": "Amount", "number": {} },
            { "name": "Due", "displayName": "Due", "dateTime": {} },
            { "name": "Done", "displayName": "Done", "boolean": {} },
            { "name": "Status", "displayName": "Status", "choice": { "choices": ["Open", "Closed"] } },
            { "name": "Owner", "displayName": "Owner", "person": {} },
            { "name": "Total", "displayName": "Total", "calculated": {}, "text": {} },
            { "name": "Link", "displayName": "Link", "hyperlinkOrPicture": {} }
        ]
    });
    let columns = parse_columns(&fixture);
    let kinds: Vec<ColumnKind> = columns.iter().map(|column| column.kind).collect();
    assert_eq!(
        kinds,
        vec![
            ColumnKind::Text,
            ColumnKind::Number,
            ColumnKind::Date,
            ColumnKind::Boolean,
            ColumnKind::Choice,
            ColumnKind::Person,
            ColumnKind::Calculated,
            ColumnKind::Hyperlink,
        ]
    );
    assert!(columns[0].required);
    assert_eq!(columns[4].choices, vec!["Open", "Closed"]);
}

#[test]
fn rows_read_fields_and_skip_odata_noise() {
    let fixture = json!({
        "value": [
            { "id": "7", "eTag": "\"v1\"", "lastModifiedDateTime": "2026-01-02T03:04:05Z",
              "fields": { "@odata.etag": "\"v1\"", "id": "7", "Title": "Asset", "Amount": 12.5 } }
        ]
    });
    let page = parse_rows(&fixture);
    assert_eq!(page.items.len(), 1);
    let row = &page.items[0];
    assert_eq!(row.id, "7");
    assert_eq!(row.e_tag.as_deref(), Some("\"v1\""));
    assert_eq!(row.version(), Some("\"v1\""));
    assert_eq!(
        row.fields.get("Title").and_then(|v| v.as_str()),
        Some("Asset")
    );
    assert!(!row.fields.contains_key("@odata.etag"));
    assert!(!row.fields.contains_key("id"));
    let at = row.modified_at.expect("timestamp parsed");
    assert_eq!(at.second(), 5);
}

#[test]
fn library_items_sort_folders_first() {
    let fixture = json!({
        "value": [
            { "id": "f1", "name": "b.txt", "size": 3, "file": {} },
            { "id": "d1", "name": "zeta", "folder": {}, "size": 0 },
            { "id": "d2", "name": "alpha", "folder": {}, "size": 0 }
        ]
    });
    let page = parse_library_items(&fixture);
    let names: Vec<&str> = page.items.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(names, vec!["alpha", "zeta", "b.txt"]);
}

#[test]
fn retry_policy_is_bounded_and_honours_the_provider_hint() {
    assert_eq!(
        retry_delay(0, None),
        Some(std::time::Duration::from_secs(1))
    );
    assert_eq!(
        retry_delay(0, Some(120)),
        Some(std::time::Duration::from_secs(MAX_BACKOFF_SECS)),
        "a provider hint is capped, never followed literally"
    );
    assert_eq!(retry_delay(MAX_ATTEMPTS - 1, Some(1)), None);
    assert_eq!(retry_delay(MAX_ATTEMPTS, Some(1)), None);
}

#[test]
fn status_classification_keeps_403_out_of_the_reconnect_loop() {
    let denied = classify(403, None, "Access denied");
    assert_eq!(denied.code(), SurfaceCode::ProviderDenied);
    assert_eq!(denied.status().as_u16(), 403);
    assert_eq!(denied.code().code(), "provider_denied");

    let expired = classify(401, None, "InvalidAuthenticationToken");
    assert_eq!(expired.code(), SurfaceCode::ReconnectRequired);
    assert!(expired.code().reconnect());

    let throttled = classify(429, Some(5), "Too many requests");
    assert_eq!(throttled.code(), SurfaceCode::RateLimited);

    let missing = classify(404, None, "ItemNotFound");
    assert_eq!(missing.code(), SurfaceCode::NotFound);
}
