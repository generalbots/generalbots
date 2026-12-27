use super::*;
use chrono::{TimeZone, Utc};
use serde_json::json;

fn at(hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 13, hour, 0, 0)
        .single()
        .unwrap_or_else(Utc::now)
}

fn record(provider: &str, status: Option<&str>) -> ConnectionRecord {
    ConnectionRecord {
        id: Uuid::from_u128(7),
        provider_slug: provider.to_string(),
        display_name: "Example".to_string(),
        auth_kind: "oauth2".to_string(),
        status: "active".to_string(),
        granted_scopes: vec!["files.read".to_string()],
        configuration: json!({}),
        vault_ref: None,
        vault_item_id: None,
        provider_account_id: None,
        credential_version: 1,
        expires_at: None,
        last_refreshed_at: None,
        last_tested_at: status.map(|_| at(9)),
        last_test_status: status.map(str::to_string),
        revoked_at: None,
        created_at: at(8),
        updated_at: at(9),
    }
}

fn event(kind: &str, outcome: &str, metadata: serde_json::Value) -> ConnectionEvent {
    ConnectionEvent {
        id: Uuid::new_v4(),
        connection_id: Some(Uuid::from_u128(7)),
        event_type: kind.to_string(),
        outcome: outcome.to_string(),
        risk_level: "low".to_string(),
        metadata,
        created_at: at(10),
    }
}

fn job(status: &str, dry_run: bool) -> JobFacts {
    JobFacts {
        id: Uuid::from_u128(42),
        status: status.to_string(),
        destination: "bot.gbai/imports".to_string(),
        total: 10,
        imported: 8,
        skipped: 2,
        failed: 0,
        dry_run,
        updated_at: at(11),
    }
}

#[test]
fn a_new_connection_starts_with_an_actionable_permission_and_test_step() {
    let status = derive(&record("hubspot", None), &[], None);
    assert!(!status.permissions.reviewed);
    assert_eq!(
        status.steps.iter().map(|step| step.id).collect::<Vec<_>>(),
        vec!["permissions", "test"]
    );
    assert_eq!(status.steps[0].state, "action");
    assert_eq!(status.steps[1].state, "action");
    assert_eq!(status.first_sync.state, "not_applicable");
}

#[test]
fn reviewing_permissions_and_testing_the_envelope_updates_both_steps() {
    let events = vec![event(PERMISSIONS_REVIEWED_EVENT, "ok", json!({}))];
    let status = derive(&record("drive", Some("ready")), &events, None);
    assert!(status.permissions.reviewed);
    assert!(status.test.passed);
    assert_eq!(status.steps[0].state, "done");
    assert_eq!(status.steps[2].state, "done");
}

#[test]
fn a_failed_test_is_visible_and_does_not_count_as_verified() {
    let status = derive(&record("drive", Some("failed")), &[], None);
    assert!(!status.test.passed);
    assert_eq!(status.steps[2].state, "failed");
    assert_ne!(status.first_sync.state, "verified");
}

#[test]
fn a_finished_dry_run_is_a_preview_not_a_verified_import() {
    let mut facts = job("completed", true);
    facts.imported = 0;
    facts.skipped = 0;
    let status = derive(&record("drive", Some("ready")), &[], Some(&facts));
    assert_eq!(status.first_sync.state, "preview_ready");
    assert!(status.first_sync.dry_run);
    assert_eq!(status.first_sync.total, 10);
    assert_eq!(status.first_sync.imported, 0);
    assert!(!status.first_sync.can_retry);
    assert_eq!(status.steps[3].state, "action");
}

#[test]
fn a_finished_import_verifies_the_target_and_reports_each_count() {
    let facts = job("completed", false);
    let status = derive(&record("drive", Some("ready")), &[], Some(&facts));
    assert_eq!(status.first_sync.state, "verified");
    assert_eq!(status.first_sync.imported, 8);
    assert_eq!(status.first_sync.failed, 0);
    assert_eq!(status.steps[3].state, "done");
    assert_eq!(status.target.as_deref(), Some("bot.gbai/imports"));
}

#[test]
fn a_completed_status_with_failed_items_is_still_partial() {
    let mut facts = job("completed", false);
    facts.failed = 1;
    let status = derive(&record("drive", Some("ready")), &[], Some(&facts));
    assert_eq!(status.first_sync.state, "partial");
    assert!(status.first_sync.can_retry);
}

#[test]
fn a_partial_sync_offers_a_retry_that_replays_the_same_request() {
    let mut facts = job("partial", false);
    facts.imported = 7;
    facts.skipped = 1;
    facts.failed = 2;
    let status = derive(&record("drive", Some("ready")), &[], Some(&facts));
    assert_eq!(status.first_sync.state, "partial");
    assert_eq!(status.first_sync.unresolved, 2);
    assert!(status.first_sync.can_retry);
    assert_eq!(
        status.first_sync.retry_url.as_deref(),
        Some("/api/transfers/00000000-0000-0000-0000-00000000002a/retry")
    );
    assert_eq!(status.steps[3].state, "action");
}

#[test]
fn a_provider_without_a_file_sync_never_claims_one() {
    for provider in ["hubspot", "slack", "notion"] {
        assert!(transfer_provider(provider).is_none());
        let status = derive(&record(provider, None), &[], None);
        assert_eq!(status.first_sync.state, "not_applicable");
        assert!(status
            .steps
            .iter()
            .all(|step| step.id != "first_sync" && step.id != "target"));
    }
}

#[test]
fn a_configured_target_is_used_until_a_transfer_job_has_one() {
    let mut connection = record("drive", None);
    connection.configuration =
        json!({ "destination_bucket": "bot.gbai", "destination_prefix": "imports" });
    let status = derive(&connection, &[], None);
    assert_eq!(status.target.as_deref(), Some("bot.gbai/imports"));
    assert_eq!(status.steps[1].state, "done");
}

#[test]
fn the_latest_error_is_reported_without_credential_material() {
    let events = vec![
        event("connection.created", "ok", json!({})),
        event(
            "connection.tested",
            "failed",
            json!({ "outcome_detail": "credential store unavailable" }),
        ),
    ];
    let status = derive(&record("drive", Some("failed")), &events, None);
    let latest = status.latest_error.expect("a failed event is present");
    assert!(latest.message.contains("credential store unavailable"));
    assert!(!latest.message.to_lowercase().contains("token"));
}
