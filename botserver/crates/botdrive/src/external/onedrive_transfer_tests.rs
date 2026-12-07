//! Unit tests for the OneDrive file surface (#3143): browse paging, search
//! escaping, shared items, import idempotency, export conflicts, credential
//! expiry, path traversal refusal and the shared transfer contract.
//!
//! The tests run without a network or a database: every decision under test is
//! the pure part the route and the job runner execute.

use super::*;
use crate::external::surface::{SurfaceCode, SurfaceError};
use crate::external::transfer_rules::{
    decide_export, import_is_duplicate, keep_both_name, safe_destination_key, ConflictPolicy,
    ExportDecision, RemoteVersion,
};
use crate::external::types::{Connection, Provider, SyncError};
use chrono::{Duration, Utc};
use serde_json::json;
use std::collections::BTreeSet;
use uuid::Uuid;

fn connection(expires_at: Option<chrono::DateTime<Utc>>) -> Connection {
    Connection {
        id: Uuid::nil(),
        branch_id: Uuid::nil(),
        provider: Provider::OneDrive,
        access_token: "eyJ0.test".to_string(),
        refresh_token: Some("refresh".to_string()),
        expires_at,
        cursor: None,
        status: "connected".to_string(),
        sync_minutes: 30,
        attempt_count: 0,
        last_sync: None,
        next_retry_at: None,
        last_error: None,
        account: None,
        scopes: Some("Files.Read.All Files.ReadWrite.AppFolder".to_string()),
    }
}

#[test]
fn browse_pages_a_folder_and_forwards_the_skiptoken() {
    let query = BrowseQuery {
        folder_id: Some("01ABC!9".to_string()),
        search: None,
        page_token: Some("abc%3D2".to_string()),
        page_size: 5000,
        folders_only: false,
    };
    let url = build_browse_url(&query);
    assert!(url.contains("$top=1000"), "page size is clamped: {url}");
    assert!(url.contains("/me/drive/items/01ABC%219/children"), "{url}");
    assert!(url.contains("$skiptoken=abc%3D2"), "{url}");
    assert!(url.contains("$select="), "the field mask is fixed: {url}");

    let root = build_browse_url(&BrowseQuery {
        folder_id: Some("root".to_string()),
        ..BrowseQuery::default()
    });
    assert!(root.contains("/me/drive/root/children"), "{root}");
    assert!(root.contains("$top=100"), "the default page size applies");
    assert!(!root.contains("$skiptoken="));

    // An unusable token is dropped, never appended.
    let unsafe_token = build_browse_url(&BrowseQuery {
        page_token: Some("a&b=c".to_string()),
        ..BrowseQuery::default()
    });
    assert!(!unsafe_token.contains("skiptoken"));
}

#[test]
fn search_doubles_the_quote_and_encodes_query_breakers() {
    let query = BrowseQuery {
        folder_id: Some("folder-9".to_string()),
        search: Some("it's a & report".to_string()),
        page_size: 50,
        ..BrowseQuery::default()
    };
    assert!(query.is_search());
    let url = build_browse_url(&query);
    assert!(
        url.contains("/me/drive/items/folder-9/search(q='it''s%20a%20%26%20report')"),
        "{url}"
    );
    // A term can never sneak a second query parameter in.
    assert!(!url.contains("?$top=50&q="));
    assert_eq!(url.matches("&$top=").count(), 0);
}

#[test]
fn a_page_parses_metadata_sorts_folders_and_extracts_paging() {
    let page = parse_page(
        &json!({
            "@odata.nextLink": "https://graph.microsoft.com/v1.0/me/drive/root/children?$top=2&$skiptoken=abc%3D2",
            "value": [
                {
                    "id": "file-b",
                    "name": "b.txt",
                    "size": 12,
                    "file": { "mimeType": "text/plain" },
                    "lastModifiedDateTime": "2026-09-30T08:00:00Z",
                    "createdDateTime": "2026-09-01T08:00:00Z",
                    "parentReference": { "id": "root" },
                    "webUrl": "https://onedrive.example/b.txt",
                    "eTag": "\"etag-b\"",
                    "cTag": "\"ctag-b\""
                },
                { "id": "folder-z", "name": "zeta", "folder": { "childCount": 2 } },
                { "id": "file-a", "name": "Alpha.txt", "file": { "mimeType": "text/plain" } },
                { "id": "gone", "name": "old.txt", "deleted": { "state": "deleted" } },
                { "id": "no-name", "name": "", "file": { "mimeType": "text/plain" } },
                { "id": "../escape", "name": "escape.txt", "file": { "mimeType": "text/plain" } }
            ]
        }),
        false,
    );
    assert_eq!(page.next_page_token.as_deref(), Some("abc%3D2"));
    let names: Vec<&str> = page.items.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(names, vec!["zeta", "Alpha.txt", "b.txt"]);
    let file = &page.items[2];
    assert_eq!(file.size_bytes, 12);
    assert_eq!(file.c_tag.as_deref(), Some("\"ctag-b\""));
    assert_eq!(file.version(), Some("\"ctag-b\""));
    assert_eq!(file.parent_id.as_deref(), Some("root"));
    assert_eq!(
        file.web_url.as_deref(),
        Some("https://onedrive.example/b.txt")
    );
    assert!(file.created_at.is_some() && file.modified_at.is_some());
    assert_eq!(file.preview, PreviewKind::Text);
    assert_eq!(page.items[0].preview, PreviewKind::None);
}

#[test]
fn shared_items_are_read_from_the_remote_item_facet() {
    let page = parse_page(
        &json!({
            "value": [{
                "id": "shared-wrapper",
                "remoteItem": {
                    "id": "remote-9",
                    "name": "Budget.xlsx",
                    "size": 99,
                    "file": { "mimeType": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" },
                    "parentReference": { "id": "remote-folder" },
                    "webUrl": "https://onedrive.example/budget"
                }
            }]
        }),
        false,
    );
    assert_eq!(page.items.len(), 1);
    let item = &page.items[0];
    assert_eq!(item.id, "remote-9");
    assert!(item.shared);
    assert!(item.is_office);
    assert_eq!(item.preview, PreviewKind::Office);

    let url = build_shared_url(Some("tok-1"), 5000);
    assert!(url.contains("/me/drive/sharedWithMe"), "{url}");
    assert!(url.contains("$top=1000"));
    assert!(url.contains("$skiptoken=tok-1"));
}

#[test]
fn folders_only_filters_and_paging_stops_at_the_last_page() {
    let page = parse_page(
        &json!({
            "value": [
                { "id": "f1", "name": "A", "folder": { "childCount": 0 } },
                { "id": "d1", "name": "doc.txt", "file": { "mimeType": "text/plain" } }
            ]
        }),
        true,
    );
    assert_eq!(page.items.len(), 1);
    assert!(page.items[0].is_folder);
    assert!(page.next_page_token.is_none());
    assert_eq!(next_skiptoken("https://graph.example/x?$top=1"), None);
    assert_eq!(
        next_skiptoken("https://graph.example/x?$skiptoken=x%2Fy#frag").as_deref(),
        Some("x%2Fy")
    );
}

#[test]
fn import_is_idempotent_for_the_same_remote_id() {
    let mut recorded = BTreeSet::new();
    assert!(!import_is_duplicate(&recorded, "01ABC!9"));
    recorded.insert("01ABC!9".to_string());
    // A rename in OneDrive does not change the id, so it is not a new item.
    assert!(import_is_duplicate(&recorded, "01ABC!9"));
    assert!(!import_is_duplicate(&recorded, "01OTHER!1"));
    assert_eq!(Provider::OneDrive.as_str(), "onedrive");
}

#[test]
fn export_conflicts_compare_the_ctag_and_keep_both_versions() {
    let remote = RemoteVersion {
        remote_id: "item-1".to_string(),
        name: "report.pdf".to_string(),
        version: Some("\"ctag-7\"".to_string()),
    };
    assert!(matches!(
        decide_export(ConflictPolicy::Skip, Some(&remote), None, "report.pdf"),
        ExportDecision::Skip { ref remote_id, .. } if remote_id == "item-1"
    ));
    assert!(matches!(
        decide_export(
            ConflictPolicy::Overwrite,
            Some(&remote),
            Some("\"ctag-7\""),
            "report.pdf"
        ),
        ExportDecision::Update { ref remote_id, ref remote_version, .. }
            if remote_id == "item-1" && remote_version.as_deref() == Some("\"ctag-7\"")
    ));
    match decide_export(
        ConflictPolicy::Overwrite,
        Some(&remote),
        Some("\"ctag-6\""),
        "report.pdf",
    ) {
        ExportDecision::Conflict {
            expected_version,
            remote_version,
            ..
        } => {
            assert_eq!(expected_version.as_deref(), Some("\"ctag-6\""));
            assert_eq!(remote_version.as_deref(), Some("\"ctag-7\""));
        }
        other => panic!("expected a conflict, got {other:?}"),
    }
    match decide_export(ConflictPolicy::KeepBoth, Some(&remote), None, "report.pdf") {
        ExportDecision::Create { name } => assert_eq!(name, "report (General Bots copy).pdf"),
        other => panic!("expected a create, got {other:?}"),
    }
    assert_eq!(
        keep_both_name("report.pdf"),
        "report (General Bots copy).pdf"
    );

    // The version guard is what the write sends.
    let guarded = build_upload(
        Some("folder-9"),
        "report.pdf",
        "application/pdf",
        b"x",
        Some("item-1"),
        Some("\"ctag-6\""),
    );
    assert_eq!(
        guarded.and_then(|upload| upload.if_match).as_deref(),
        Some("\"ctag-6\"")
    );
}

#[test]
fn expired_credentials_answer_a_typed_reconnect_without_provider_detail() {
    let now = Utc::now();
    let expired = connection(Some(now - Duration::minutes(1)));
    assert!(expired.token_expired(now));
    assert!(expired.can_write(), "a write grant is recorded on the row");

    let read_only = connection(None);
    let read_only = Connection {
        scopes: Some("Files.Read.All".to_string()),
        ..read_only
    };
    assert!(!read_only.can_write());

    let reconnect = SurfaceError::from_sync(&SyncError::Auth(
        "AADSTS70008: refresh token secret-value is expired".to_string(),
    ));
    assert_eq!(reconnect.code(), SurfaceCode::ReconnectRequired);
    assert_eq!(reconnect.status(), axum::http::StatusCode::UNAUTHORIZED);
    let body = reconnect.body();
    assert_eq!(body["reconnect"], true);
    assert_eq!(body["connect_endpoint"], "/api/external-drives/connect");
    assert_eq!(body["code"], "reconnect_required");
    let rendered = body.to_string();
    assert!(!rendered.contains("AADSTS"));
    assert!(!rendered.contains("secret-value"));
    // One vocabulary for both providers: the sentence never names a provider.
    assert!(!rendered.contains("Google"));
    assert!(!rendered.contains("OneDrive"));

    let missing = SurfaceError::new(SurfaceCode::NotConnected);
    assert_eq!(missing.status(), axum::http::StatusCode::CONFLICT);
    assert_eq!(missing.body()["code"], "not_connected");
    let read_only_error = SurfaceError::new(SurfaceCode::MissingWriteScope);
    assert_eq!(read_only_error.status(), axum::http::StatusCode::FORBIDDEN);
    assert_eq!(read_only_error.body()["reconnect"], true);
}

#[test]
fn a_traversal_attempt_is_refused_before_any_request() {
    for (prefix, relative) in [
        ("", "../etc/passwd"),
        ("", "/etc/passwd"),
        ("/docs", "a.txt"),
        ("docs", "..\\windows"),
        ("docs", "a/../../b.txt"),
        ("", "a\u{0}b.txt"),
        ("", ""),
        ("docs", "."),
    ] {
        assert!(
            safe_destination_key(prefix, relative).is_err(),
            "expected refusal for prefix={prefix:?} relative={relative:?}"
        );
    }
    assert_eq!(
        safe_destination_key("docs", "a/../../b.txt")
            .err()
            .map(|issue| issue.code()),
        Some("parent_segment")
    );
    assert_eq!(
        safe_destination_key("docs", "a//b.pdf").ok().as_deref(),
        Some("docs/a/b.pdf")
    );

    // Item ids and page tokens reach URLs, so they are validated the same way.
    for id in ["../other", "a/b", "a b", "a\u{0}", ""] {
        assert!(safe_item_id(id).is_none(), "id {id:?} must be refused");
    }
    assert!(safe_item_id("01ABC!9").is_some());
    for token in ["a&b", "a#b", "", "a b"] {
        assert!(!safe_page_token(token), "token {token:?} must be refused");
    }
    assert!(build_content_url("../x").is_none());
    assert_eq!(
        build_content_url("01ABC!9").as_deref(),
        Some("https://graph.microsoft.com/v1.0/me/drive/items/01ABC%219/content")
    );
}

#[test]
fn preview_and_office_types_come_from_the_reported_metadata() {
    assert_eq!(
        preview_kind(Some("image/png"), "photo.png"),
        PreviewKind::Image
    );
    assert_eq!(
        preview_kind(Some("application/pdf"), "a.pdf"),
        PreviewKind::Pdf
    );
    assert_eq!(
        preview_kind(Some("application/octet-stream"), "notes.txt"),
        PreviewKind::Other,
        "an unknown MIME is not previewed inline"
    );
    assert_eq!(
        preview_kind(Some("application/octet-stream"), "budget.xlsx"),
        PreviewKind::Office
    );
    assert!(is_office_name("Plan.DOCX"));
    assert!(!is_office_name("plan.zip"));
    assert!(preview_kind(Some("image/png"), "x.png").inline());
    assert!(!preview_kind(Some("application/zip"), "x.zip").inline());
}
