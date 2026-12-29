//! Offline regression tests for self-contained campaign `.eml` snapshots (#4659).

use chrono::{DateTime, TimeZone, Utc};
use serde_json::json;
use std::collections::HashMap;
use uuid::Uuid;

use crate::campaign_eml::assets::{
    archive_html_with_results, extract_asset_refs, ArchivePolicy, FetchedAsset,
};
use crate::campaign_eml::fixture::sample_snapshot;
use crate::campaign_eml::mime::{base64_decode, base64_encode, render_archived_html};
use crate::campaign_eml::snapshot::{
    archive_blocks_deletion, archive_retention_from_metrics, build_snapshot, CampaignEmailSnapshot,
    SnapshotInput,
};
use crate::campaign_eml::store::{
    merge_snapshot_response, snapshots_in_value, SnapshotFilter,
};

fn fixed_time() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0)
        .single()
        .unwrap_or_else(Utc::now)
}

fn ids() -> (Uuid, Uuid, Uuid, Uuid, Uuid) {
    (
        Uuid::from_u128(0x4659_0001),
        Uuid::from_u128(0x4659_0002),
        Uuid::from_u128(0x4659_0003),
        Uuid::from_u128(0x4659_0004),
        Uuid::from_u128(0x4659_0005),
    )
}

fn fixture_snapshot() -> CampaignEmailSnapshot {
    let (campaign_id, org_id, branch_id, bot_id, recipient_id) = ids();
    let template_id = Uuid::from_u128(0x4659_0006);
    let timestamp = fixed_time();
    let html = "<p>Hello Ada</p><img src=\"https://cdn.example.test/hero.png\">";
    let mut results = HashMap::new();
    results.insert(
        "https://cdn.example.test/hero.png".to_string(),
        Ok(FetchedAsset {
            bytes: b"fixture-png-bytes".to_vec(),
            content_type: "image/png".to_string(),
        }),
    );
    let archive = archive_html_with_results(&html, &ArchivePolicy::default(), &timestamp, &results);
    let input = SnapshotInput {
        org_id: Some(org_id),
        branch_id: Some(branch_id),
        bot_id: Some(bot_id),
        campaign_id: Some(campaign_id),
        run_id: "run-4659".to_string(),
        recipient_id: Some(recipient_id),
        contact_id: Some(Uuid::from_u128(0x4659_0007)),
        recipient_email: "ada@example.test".to_string(),
        template_id: Some(template_id),
        template_revision: Some(3),
        provider_message_id: Some("provider-msg-4659".to_string()),
        delivery_status: "sent".to_string(),
        timestamp,
        subject: "A snapshot subject".to_string(),
        body_html: html.to_string(),
        body_text: None,
        custom_headers: "List-Unsubscribe: <https://mail.example.test/unsubscribe/abc>\r\nList-Unsubscribe-Post: List-Unsubscribe=One-Click".to_string(),
        retention: archive_retention_from_metrics(
            Some(&json!({"retention_days": 30})),
            timestamp,
        ),
    };
    build_snapshot(&input, &archive)
}

#[test]
fn snapshot_is_valid_self_contained_mime_with_correlation_fields() {
    let snapshot = fixture_snapshot();
    assert_eq!(snapshot.schema, "campaign-eml-v1");
    assert_eq!(snapshot.campaign_id, Some(Uuid::from_u128(0x4659_0001)));
    assert_eq!(snapshot.org_id, Some(Uuid::from_u128(0x4659_0002)));
    assert_eq!(snapshot.run_id, "run-4659");
    assert_eq!(snapshot.recipient_email, "ada@example.test");
    assert_eq!(snapshot.provider_message_id.as_deref(), Some("provider-msg-4659"));
    assert_eq!(snapshot.delivery_status, "sent");
    assert_eq!(snapshot.template_revision, Some(3));
    assert!(snapshot.timestamp.starts_with("2026-12-01T09:00:00"));
    let eml = &snapshot.eml;
    assert!(eml.starts_with("From: "));
    assert!(eml.contains("\r\nTo: ada@example.test\r\n"));
    assert!(eml.contains("\r\nSubject: A snapshot subject\r\n"));
    assert!(eml.contains("\r\nMessage-ID: <"));
    assert!(eml.contains("\r\nMIME-Version: 1.0\r\n"));
    assert!(eml.contains("Content-Type: multipart/related;"));
    assert!(eml.contains("Content-Type: multipart/alternative;"));
    assert!(eml.contains("Content-Type: text/plain; charset=\"utf-8\""));
    assert!(eml.contains("Content-Type: text/html; charset=\"utf-8\""));
    assert!(eml.contains("Content-ID: <asset-1-"));
    assert!(eml.contains("Content-Disposition: inline; filename=\"hero.png\""));
    assert!(eml.contains("List-Unsubscribe: <https://mail.example.test/unsubscribe/abc>"));
    assert_eq!(snapshot.eml_sha256.len(), 64);
    assert_eq!(snapshot.eml_size_bytes, eml.len());
    assert!(snapshot.asset_manifest.len() == 1);
    assert_eq!(snapshot.asset_manifest[0].fetch_status, "archived");
    assert_eq!(snapshot.asset_manifest[0].content_type.as_deref(), Some("image/png"));
    assert_eq!(snapshot.asset_manifest[0].sha256.as_ref().map(|value| value.len()), Some(64));
    assert!(snapshot.asset_manifest[0].archived_at.is_some());
}

#[test]
fn archived_asset_renders_after_external_url_changes_or_disappears() {
    let snapshot = fixture_snapshot();
    let rendered = render_archived_html(&snapshot.eml);
    assert!(!rendered.html.contains("cid:asset-1-"));
    assert!(rendered.html.contains("src=\"data:image/png;base64,"));
    assert!(rendered.html.contains(&base64_encode(b"fixture-png-bytes")));
    let manifest = &snapshot.asset_manifest[0];
    assert_eq!(manifest.url, "https://cdn.example.test/hero.png");
    let cid = manifest.cid.as_deref().unwrap_or("");
    assert!(cid.starts_with("asset-1-"));
    assert!(cid.ends_with("@campaign.general-bots.local"));
    assert!(manifest.reason.is_none());
}

#[test]
fn missing_or_tracking_assets_are_marked_not_archived_in_manifest() {
    let timestamp = fixed_time();
    let html = "<img src=\"https://cdn.example.test/missing.png\"><img src=\"https://track.example.test/api/marketing/track/open/abc\">";
    let refs = extract_asset_refs(html);
    assert_eq!(refs.len(), 2);
    let mut results = HashMap::new();
    results.insert(
        "https://cdn.example.test/missing.png".to_string(),
        Err("http 404".to_string()),
    );
    let archive = archive_html_with_results(html, &ArchivePolicy::default(), &timestamp, &results);
    assert_eq!(archive.manifest.len(), 2);
    assert_eq!(archive.manifest[0].fetch_status, "fetch_failed");
    assert_eq!(archive.manifest[0].reason.as_deref(), Some("http 404"));
    assert_eq!(archive.manifest[1].kind, "tracking");
    assert_eq!(archive.manifest[1].fetch_status, "not_archived");
    assert_eq!(archive.manifest[1].reason.as_deref(), Some("tracking_endpoint"));
    assert!(archive.inline.is_empty());
    assert!(archive.html.contains("https://cdn.example.test/missing.png"));
    assert!(archive.html.contains("/api/marketing/track/open/abc"));
}

#[test]
fn oversized_asset_is_marked_skipped_size_and_not_embedded() {
    let timestamp = fixed_time();
    let html = "<img src=\"https://cdn.example.test/huge.png\">";
    let mut results = HashMap::new();
    results.insert(
        "https://cdn.example.test/huge.png".to_string(),
        Ok(FetchedAsset {
            bytes: vec![1u8; 64],
            content_type: "image/png".to_string(),
        }),
    );
    let policy = ArchivePolicy {
        max_asset_bytes: 16,
        max_total_bytes: 64,
        max_assets: 4,
        allow_http: true,
    };
    let archive = archive_html_with_results(html, &policy, &timestamp, &results);
    assert_eq!(archive.manifest[0].fetch_status, "skipped_size");
    assert_eq!(archive.manifest[0].reason.as_deref(), Some("asset_too_large"));
    assert!(archive.inline.is_empty());
    assert!(archive.html.contains("https://cdn.example.test/huge.png"));
}

#[test]
fn credentials_and_header_injections_never_reach_the_archived_eml() {
    let (campaign_id, _, _, _, _) = ids();
    let timestamp = fixed_time();
    let mut input = SnapshotInput::minimal(
        Some(campaign_id),
        "recipient@example.test",
        "Hello\r\nBcc: attacker@example.test",
        "<p>Body</p>",
        timestamp,
    );
    input.custom_headers = "Authorization: Bearer super-secret-token\r\nList-Unsubscribe: <https://mail.example.test/u>\r\nX-Api-Key: leaked-key".to_string();
    input.provider_message_id = Some("Bearer leaked-token".to_string());
    let archive = archive_html_with_results(
        &input.body_html,
        &ArchivePolicy::default(),
        &timestamp,
        &HashMap::new(),
    );
    let mut snapshot = build_snapshot(&input, &archive);
    crate::campaign_eml::snapshot::scrub_sensitive_metadata(&mut snapshot);
    assert!(!snapshot.eml.contains("super-secret-token"));
    assert!(!snapshot.eml.contains("leaked-key"));
    assert!(!snapshot.eml.contains("Authorization:"));
    assert!(!snapshot.eml.contains("X-Api-Key:"));
    assert!(!snapshot.eml.contains("\r\nBcc:"));
    assert!(snapshot.eml.contains("List-Unsubscribe: <https://mail.example.test/u>"));
    assert!(snapshot.provider_message_id.is_none());
}

#[test]
fn retention_and_legal_hold_rules_apply_to_the_archive() {
    let now = fixed_time();
    let retention = archive_retention_from_metrics(
        Some(&json!({"archive": {"retention_days": 7, "legal_hold": true}})),
        now,
    );
    assert_eq!(retention.retention_days, Some(7));
    assert!(retention.legal_hold);
    assert!(retention.expires_at.is_some());
    assert!(!retention.is_expired(now + chrono::Duration::days(365)));
    assert!(!retention.allows_deletion());
    assert!(archive_blocks_deletion(Some(&json!({"archive": {"legal_hold": true}}))));
    assert!(!archive_blocks_deletion(Some(&json!({"legal_hold": false}))));

    let expiring = archive_retention_from_metrics(Some(&json!({"retention_days": 7})), now);
    assert!(!expiring.is_expired(now + chrono::Duration::days(6)));
    assert!(expiring.is_expired(now + chrono::Duration::days(8)));
    assert!(expiring.allows_deletion());
}

#[test]
fn response_merge_preserves_existing_keys_and_supports_correlation_filters() {
    let snapshot = fixture_snapshot();
    let merged = match merge_snapshot_response(Some(json!({"type": "reply", "attempts": 1})), &snapshot) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "merge failed: {error}");
            json!({})
        }
    };
    assert_eq!(merged["type"], "reply");
    assert_eq!(merged["attempts"], 1);
    let parsed = snapshots_in_value(Some(&merged));
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].eml_sha256, snapshot.eml_sha256);

    let all = SnapshotFilter::default();
    assert!(all.matches(&snapshot));
    assert!(SnapshotFilter { recipient_id: Some(Uuid::from_u128(0x4659_0004)), ..Default::default() }.matches(&snapshot));
    assert!(!SnapshotFilter { recipient_id: Some(Uuid::from_u128(0x9999)), ..Default::default() }.matches(&snapshot));
    assert!(SnapshotFilter { email: Some("ADA@example.test".to_string()), ..Default::default() }.matches(&snapshot));
    assert!(SnapshotFilter { message_id: Some("provider-msg-4659".to_string()), ..Default::default() }.matches(&snapshot));
    assert!(SnapshotFilter { run_id: Some("run-4659".to_string()), ..Default::default() }.matches(&snapshot));
    assert!(!SnapshotFilter { message_id: Some("other".to_string()), ..Default::default() }.matches(&snapshot));

    let summary = snapshot.summary();
    let summary_json = match serde_json::to_value(&summary) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "summary serialization failed: {error}");
            json!({})
        }
    };
    assert!(summary_json.get("eml").is_none());
    assert_eq!(summary_json["eml_sha256"].as_str(), Some(snapshot.eml_sha256.as_str()));
}

#[test]
fn fixture_snapshot_is_deterministic_and_self_contained() {
    let (campaign_id, org_id, branch_id, bot_id, recipient_id) = ids();
    let first = sample_snapshot(
        campaign_id,
        Some(org_id),
        Some(branch_id),
        Some(bot_id),
        None,
        recipient_id,
        Some(Uuid::from_u128(0x4659_0007)),
        "sample.contact01@example.com",
        "Sample Contact 01",
        0,
    );
    let second = sample_snapshot(
        campaign_id,
        Some(org_id),
        Some(branch_id),
        Some(bot_id),
        None,
        recipient_id,
        Some(Uuid::from_u128(0x4659_0007)),
        "sample.contact01@example.com",
        "Sample Contact 01",
        0,
    );
    assert_eq!(first.eml_sha256, second.eml_sha256);
    assert_eq!(first.eml, second.eml);
    assert_eq!(first.asset_manifest[0].fetch_status, "archived");
    assert!(first.eml.contains("cid:asset-1-"));
    let rendered = render_archived_html(&first.eml);
    assert!(rendered.html.contains("data:image/png;base64,"));
}

#[test]
fn stylesheet_and_font_assets_archive_and_unsupported_types_are_skipped() {
    let timestamp = fixed_time();
    let html = "<script src=\"https://cdn.example.test/app.js\"></script>\
        <link rel=\"stylesheet\" href=\"https://cdn.example.test/app.css\">\
        <div style=\"background:url(https://cdn.example.test/font.woff2)\"></div>";
    let mut results = HashMap::new();
    results.insert(
        "https://cdn.example.test/app.css".to_string(),
        Ok(FetchedAsset {
            bytes: b"body{color:inherit}".to_vec(),
            content_type: "text/css; charset=utf-8".to_string(),
        }),
    );
    results.insert(
        "https://cdn.example.test/font.woff2".to_string(),
        Ok(FetchedAsset {
            bytes: b"wOF2-font".to_vec(),
            content_type: "font/woff2".to_string(),
        }),
    );
    results.insert(
        "https://cdn.example.test/app.js".to_string(),
        Ok(FetchedAsset {
            bytes: b"alert(1)".to_vec(),
            content_type: "application/javascript".to_string(),
        }),
    );
    let archive = archive_html_with_results(html, &ArchivePolicy::default(), &timestamp, &results);
    assert_eq!(archive.manifest.len(), 3);
    let css = match archive.manifest.iter().find(|entry| entry.url.ends_with("app.css")) {
        Some(entry) => entry,
        None => {
            assert!(false, "stylesheet entry missing from manifest");
            return;
        }
    };
    assert_eq!(css.fetch_status, "archived");
    assert_eq!(css.content_type.as_deref(), Some("text/css"));
    assert!(css.cid.is_some());
    let font = match archive.manifest.iter().find(|entry| entry.url.ends_with("font.woff2")) {
        Some(entry) => entry,
        None => {
            assert!(false, "font entry missing from manifest");
            return;
        }
    };
    assert_eq!(font.fetch_status, "archived");
    assert_eq!(font.content_type.as_deref(), Some("font/woff2"));
    assert!(font.cid.is_some());
    let script = match archive.manifest.iter().find(|entry| entry.url.ends_with("app.js")) {
        Some(entry) => entry,
        None => {
            assert!(false, "script entry missing from manifest");
            return;
        }
    };
    assert_eq!(script.fetch_status, "skipped_policy");
    assert_eq!(script.reason.as_deref(), Some("unsupported_content_type"));
    assert_eq!(archive.inline.len(), 2);
}

#[test]
fn base64_roundtrip_and_mime_line_lengths_stay_valid() {
    let bytes = b"campaign eml snapshot \x00\xff fixture";
    let encoded = base64_encode(bytes);
    assert_eq!(base64_decode(&encoded).as_deref(), Some(&bytes[..]));
    assert!(base64_decode("not*base64").is_none());
    let snapshot = fixture_snapshot();
    for line in snapshot.eml.split("\r\n") {
        assert!(line.len() <= 998, "MIME line exceeds RFC limit: {}", line.len());
    }
}
