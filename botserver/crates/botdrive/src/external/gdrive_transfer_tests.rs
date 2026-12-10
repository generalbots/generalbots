//! Unit tests for the Google Drive file surface (#3142): paging, the export
//! MIME map, import idempotency, export conflicts, credential expiry, provider
//! error mapping and path traversal refusal.
//!
//! The tests run without a network or a database: every decision under test is
//! the pure part the route and the job runner execute.

use super::*;
use crate::external::gdrive::{
    build_list_url, export_file_name, export_url, parse_browse_page, parse_drive_page, BrowseQuery,
    GOOGLE_DOC, GOOGLE_SHEET,
};
use crate::external::surface::{SurfaceCode, SurfaceError};
use crate::external::types::{Connection, Provider, SyncError};
use chrono::{Duration, Utc};
use serde_json::json;
use std::collections::BTreeSet;
use uuid::Uuid;

fn connection(expires_at: Option<chrono::DateTime<Utc>>) -> Connection {
    Connection {
        id: Uuid::nil(),
        branch_id: Uuid::nil(),
        provider: Provider::GoogleDrive,
        access_token: "ya29.test".to_string(),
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
        scopes: Some("https://www.googleapis.com/auth/drive.readonly".to_string()),
    }
}

#[test]
fn browse_builds_a_paged_shared_drive_query_and_escapes_the_search() {
    let query = BrowseQuery {
        parent_id: Some("folder-1".to_string()),
        drive_id: Some("drive-9".to_string()),
        search: Some("it's a report".to_string()),
        page_token: Some("tok/2".to_string()),
        page_size: 5000,
        full_text: true,
        folders_only: false,
    };
    let url = build_list_url(&query);
    assert!(url.contains("pageSize=1000"), "page size is clamped: {url}");
    assert!(url.contains("pageToken=tok%2F2"), "page token is forwarded");
    assert!(url.contains("corpora=drive"));
    assert!(url.contains("driveId=drive-9"));
    assert!(url.contains("includeItemsFromAllDrives=true"));
    assert!(
        url.contains("fullText%20contains%20%27it%5C%27s%20a%20report%27"),
        "search term is escaped and encoded: {url}"
    );
    assert!(url.contains("%27folder-1%27%20in%20parents"));
    assert!(url.contains("trashed%20%3D%20false"));
}

#[test]
fn browse_without_a_page_token_and_without_a_drive_stays_in_my_drive() {
    let query = BrowseQuery {
        parent_id: Some("root".to_string()),
        ..BrowseQuery::default()
    };
    let url = build_list_url(&query);
    assert!(url.contains("pageSize=100"));
    assert!(!url.contains("pageToken="));
    assert!(!url.contains("corpora=drive"));
}

#[test]
fn browse_page_parses_paging_metadata_and_skips_unusable_entries() {
    let page = parse_browse_page(&json!({
        "nextPageToken": "p2",
        "files": [
            {
                "id": "f1",
                "name": "contract.pdf",
                "mimeType": "application/pdf",
                "size": "5120",
                "modifiedTime": "2026-09-30T08:00:00Z",
                "version": "7",
                "parents": ["root"],
                "owners": [{ "displayName": "Ada", "emailAddress": "ada@example.com" }],
                "shared": true,
                "webViewLink": "https://drive.google.com/file/d/f1"
            },
            { "id": "doc-1", "name": "Plan", "mimeType": GOOGLE_DOC },
            { "id": "folder-1", "name": "Docs", "mimeType": "application/vnd.google-apps.folder" },
            { "id": "no-name", "name": "", "mimeType": "text/plain" },
            { "id": "trashed", "name": "old.txt", "trashed": true }
        ]
    }));
    assert_eq!(page.items.len(), 3);
    assert_eq!(page.next_page_token.as_deref(), Some("p2"));
    let pdf = &page.items[0];
    assert_eq!(pdf.size_bytes, 5120);
    assert_eq!(pdf.version.as_deref(), Some("7"));
    assert!(pdf.shared);
    assert_eq!(
        pdf.owners[0].email_address.as_deref(),
        Some("ada@example.com")
    );
    assert!(!pdf.google_native);
    let doc = &page.items[1];
    assert!(doc.google_native);
    assert_eq!(doc.export_formats().first().map(|f| f.name()), Some("docx"));
    assert!(page.items[2].is_folder);
    assert!(page.items[2].export_formats().is_empty());
}

#[test]
fn shared_drive_page_is_parsed_with_paging() {
    let page = parse_drive_page(&json!({
        "nextPageToken": "d2",
        "drives": [
            { "id": "0ADrive", "name": "Finance", "kind": "drive" },
            { "id": "", "name": "broken" }
        ]
    }));
    assert_eq!(page.drives.len(), 1);
    assert_eq!(page.drives[0].id, "0ADrive");
    assert_eq!(page.next_page_token.as_deref(), Some("d2"));
}

#[test]
fn export_mime_map_defaults_and_refuses_unsupported_requests() {
    assert_eq!(
        resolve_export_format(GOOGLE_DOC, None),
        Ok(Some(ExportFormat::Docx))
    );
    assert_eq!(
        resolve_export_format(GOOGLE_SHEET, Some("pdf")),
        Ok(Some(ExportFormat::Pdf))
    );
    assert_eq!(
        resolve_export_format("application/pdf", None),
        Ok(None),
        "a blob is downloaded as-is"
    );
    assert!(matches!(
        resolve_export_format("application/pdf", Some("pdf")),
        Err(TransferError::UnsupportedFormat { .. })
    ));
    assert!(matches!(
        resolve_export_format(GOOGLE_DOC, Some("xlsx")),
        Err(TransferError::UnsupportedFormat { .. })
    ));
    assert_eq!(
        export_file_name("Quarterly Plan", ExportFormat::Docx),
        "Quarterly Plan.docx"
    );
    assert_eq!(
        export_file_name("Quarterly Plan.docx", ExportFormat::Pdf),
        "Quarterly Plan.pdf"
    );
    let url = export_url("file/1", ExportFormat::Docx);
    assert!(url.contains("files/file%2F1/export"));
    assert!(url.contains("mimeType=application%2Fvnd.openxmlformats"));
}

#[test]
fn import_is_idempotent_for_the_same_remote_id() {
    let mut recorded = BTreeSet::new();
    assert!(!import_is_duplicate(&recorded, "remote-1"));
    recorded.insert("remote-1".to_string());
    assert!(import_is_duplicate(&recorded, "remote-1"));
    assert!(!import_is_duplicate(&recorded, "remote-2"));
}

#[test]
fn export_conflict_policies_are_explicit() {
    let remote = RemoteVersion {
        remote_id: "r1".to_string(),
        name: "report.pdf".to_string(),
        version: Some("7".to_string()),
    };
    assert!(matches!(
        decide_export(ConflictPolicy::Skip, Some(&remote), None, "report.pdf"),
        ExportDecision::Skip { ref remote_id, .. } if remote_id == "r1"
    ));
    assert!(matches!(
        decide_export(
            ConflictPolicy::Overwrite,
            Some(&remote),
            Some("7"),
            "report.pdf"
        ),
        ExportDecision::Update { ref remote_id, .. } if remote_id == "r1"
    ));
    let conflict = decide_export(
        ConflictPolicy::Overwrite,
        Some(&remote),
        Some("6"),
        "report.pdf",
    );
    match conflict {
        ExportDecision::Conflict {
            expected_version,
            remote_version,
            ..
        } => {
            assert_eq!(expected_version.as_deref(), Some("6"));
            assert_eq!(remote_version.as_deref(), Some("7"));
        }
        other => panic!("expected a conflict, got {other:?}"),
    }
    match decide_export(ConflictPolicy::KeepBoth, Some(&remote), None, "report.pdf") {
        ExportDecision::Create { name } => assert_eq!(name, "report (General Bots copy).pdf"),
        other => panic!("expected a create, got {other:?}"),
    }
    assert!(matches!(
        decide_export(ConflictPolicy::Skip, None, None, "report.pdf"),
        ExportDecision::Create { .. }
    ));
    assert_eq!(
        keep_both_name("no-extension"),
        "no-extension (General Bots copy)"
    );
}

#[test]
fn destination_paths_cannot_escape_the_prefix() {
    let refused = [
        ("", "../etc/passwd"),
        ("", "/etc/passwd"),
        ("/docs", "a.txt"),
        ("docs", "..\\windows"),
        ("docs", "a/../../b.txt"),
        ("", "a\u{0}b.txt"),
        ("", ""),
        ("docs", "."),
    ];
    for (prefix, relative) in refused {
        let error = safe_destination_key(prefix, relative);
        assert!(
            error.is_err(),
            "expected refusal for prefix={prefix:?} relative={relative:?}"
        );
    }
    let issue = safe_destination_key("docs", "a/../../b.txt").err();
    assert_eq!(issue.map(|value| value.code()), Some("parent_segment"));
    assert_eq!(
        safe_destination_key("docs", "a//b.pdf").ok().as_deref(),
        Some("docs/a/b.pdf")
    );
}

#[test]
fn expired_or_missing_credentials_are_a_typed_reconnect() {
    let now = Utc::now();
    let expired = connection(Some(now - Duration::minutes(1)));
    assert!(expired.token_expired(now));
    assert!(
        !expired.can_write(),
        "a read-only grant keeps can_write false"
    );
    let live = connection(Some(now + Duration::hours(1)));
    assert!(!live.token_expired(now));

    let reconnect = SurfaceError::from_sync(&SyncError::Auth("invalid_grant secret".to_string()));
    assert_eq!(reconnect.code(), SurfaceCode::ReconnectRequired);
    assert_eq!(reconnect.status(), axum::http::StatusCode::UNAUTHORIZED);
    let body = reconnect.body();
    assert_eq!(body["reconnect"], true);
    assert_eq!(body["connect_endpoint"], "/api/external-drives/connect");
    assert!(!body.to_string().contains("invalid_grant"));

    let missing = SurfaceError::new(SurfaceCode::NotConnected);
    assert_eq!(missing.status(), axum::http::StatusCode::CONFLICT);
    assert_eq!(missing.body()["code"], "not_connected");
    let read_only = SurfaceError::new(SurfaceCode::MissingWriteScope);
    assert_eq!(read_only.status(), axum::http::StatusCode::FORBIDDEN);
    assert_eq!(read_only.body()["reconnect"], true);
}

#[test]
fn provider_errors_map_to_typed_statuses_without_echoing_the_detail() {
    let cases = [
        (
            SyncError::Auth("token-abc expired".to_string()),
            "reconnect_required",
            axum::http::StatusCode::UNAUTHORIZED,
        ),
        (
            SyncError::RateLimited(Some(30)),
            "rate_limited",
            axum::http::StatusCode::TOO_MANY_REQUESTS,
        ),
        (
            SyncError::Transient("upstream said /secret/path".to_string()),
            "provider_error",
            axum::http::StatusCode::BAD_GATEWAY,
        ),
        (
            SyncError::Permanent("no permission for folder-9".to_string()),
            "provider_error",
            axum::http::StatusCode::BAD_GATEWAY,
        ),
    ];
    for (error, code, status) in cases {
        let surface = SurfaceError::from_sync(&error);
        assert_eq!(surface.code().code(), code);
        assert_eq!(surface.status(), status);
        let rendered = surface.body().to_string();
        assert!(!rendered.contains("token-abc"));
        assert!(!rendered.contains("secret/path"));
        assert!(!rendered.contains("folder-9"));
        // A rate limit has no provider text to keep; every other variant does.
        assert_eq!(surface.detail().is_some(), code != "rate_limited");
    }
}

#[test]
fn drive_wide_search_preserves_the_selected_corpus_and_pagination() {
    use crate::external::routes_gdrive::BrowseParams;

    let params = |drive_id: Option<&str>, q: &str, drive_wide, folders_only| BrowseParams {
        folder_id: Some("nested-folder".to_string()),
        drive_id: drive_id.map(String::from),
        q: Some(q.to_string()),
        drive_wide,
        page_token: Some("next/page".to_string()),
        page_size: None,
        full_text: None,
        folders_only,
    };

    let shared = params(Some("drive-9"), "report", Some(true), None).into_query();
    let url = build_list_url(&shared);
    assert!(!url.contains("in%20parents"), "{url}");
    assert!(url.contains("q=trashed%20%3D%20false%20and%20name%20contains%20%27report%27"));
    assert!(url.contains("corpora=drive&driveId=drive-9&includeItemsFromAllDrives=true"));
    assert!(url.contains("pageToken=next%2Fpage"));

    let personal = params(None, "report", Some(true), None).into_query();
    let url = build_list_url(&personal);
    assert!(!url.contains("in%20parents"), "{url}");
    assert!(url.contains("corpora=user&includeItemsFromAllDrives=false"));
    assert!(!url.contains("driveId="), "{url}");

    for scoped in [
        params(Some("drive-9"), "report", None, None),
        params(Some("drive-9"), "  ", Some(true), None),
        params(Some("drive-9"), "report", Some(true), Some(true)),
    ] {
        assert_eq!(
            scoped.into_query().parent_id.as_deref(),
            Some("nested-folder")
        );
    }
}
