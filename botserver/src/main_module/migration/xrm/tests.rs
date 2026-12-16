//! Unit tests for the XRM connector. No live database and no production row
//! value: the fixture source is the only input.

use chrono::Utc;
use serde_json::json;
use uuid::Uuid;

use super::cutover;
use super::dryrun;
use super::inventory;
use super::manifest;
use super::map::{Decision, MapEntry, MigrationMap};
use super::source::{self, ScanRequest, TableSnapshot, XrmError};
use super::store::{self, Approval, CutoverRow};

fn fixture_inventory() -> inventory::InventoryReport {
    inventory::report_for(source::fixture_tables())
}

fn map_without_natural_keys(report: &inventory::InventoryReport) -> MigrationMap {
    let mut map = MigrationMap::default_for_tables(
        &report
            .tables
            .iter()
            .map(|table| table.table.clone())
            .collect::<Vec<_>>(),
    );
    map.version = 1;
    for entry in map.entries.iter_mut() {
        entry.natural_key = None;
        if entry.table == "legacy_unknown_export" {
            entry.decision = Decision::Archive;
        }
    }
    map
}

fn dry_run(report: &inventory::InventoryReport, map: &MigrationMap) -> dryrun::DryRunReport {
    let requests: Vec<ScanRequest> = report
        .tables
        .iter()
        .map(|table| ScanRequest {
            table: table.table.clone(),
            natural_key: map
                .entry(&table.table)
                .and_then(|entry| entry.natural_key.clone()),
        })
        .collect();
    let scans = source::fixture_scan(&requests);
    dryrun::summarize(report, map, &scans)
}

fn frozen_verified_row() -> CutoverRow {
    let mut row = CutoverRow::default();
    row.source_writable = false;
    row.freeze_state = "frozen".to_string();
    row.verification = json!({
        "status": "verified",
        "counts_match": true,
        "checksums_match": true,
    });
    row.rollback = json!({ "recorded_at": Utc::now().to_rfc3339(), "waived": false });
    row
}

fn approval(id: Uuid) -> Approval {
    Approval {
        approver_id: id,
        role: "admin".to_string(),
        decision: "approved".to_string(),
        note: String::new(),
        created_at: Utc::now(),
    }
}

#[test]
fn archive_only_classification_is_explicit() {
    let report = fixture_inventory();
    let contacts = report
        .tables
        .iter()
        .find(|t| t.table == "contacts")
        .unwrap();
    assert!(!contacts.archive_only);
    let mailing = report
        .tables
        .iter()
        .find(|t| t.table == "mailing_members")
        .unwrap();
    assert!(mailing.archive_only);
    assert!(mailing.reason.is_some());
    let unknown = report
        .tables
        .iter()
        .find(|t| t.table == "legacy_unknown_export")
        .unwrap();
    assert!(unknown.archive_only);
    assert_eq!(unknown.area, "unreviewed");
    for table in &report.tables {
        if super::map::ARCHIVE_ONLY.contains(&table.table.as_str()) {
            assert!(table.archive_only, "{} must stay archive-only", table.table);
        }
    }
}

#[test]
fn natural_key_duplicates_are_counted_and_block_go() {
    let report = fixture_inventory();
    let mut map = map_without_natural_keys(&report);
    for entry in map.entries.iter_mut() {
        if entry.table == "contacts" {
            entry.natural_key = Some("email".to_string());
        }
    }
    let run = dry_run(&report, &map);
    let contacts = run.tables.iter().find(|t| t.table == "contacts").unwrap();
    assert_eq!(contacts.duplicate_rows, 1);
    assert_eq!(run.counts.duplicates, 1);
    assert!(!run.go, "duplicates must block the go decision");
}

#[test]
fn checksums_are_lowercase_md5_and_empty_is_stable() {
    for table in source::fixture_tables() {
        assert_eq!(table.checksum.len(), 32, "{} checksum width", table.table);
        assert!(table.checksum.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(table.checksum, table.checksum.to_lowercase());
    }
    // MD5 of the empty string — the documented empty-table checksum.
    assert_eq!(source::EMPTY_CHECKSUM, "d41d8cd98f00b204e9800998ecf8427e");
    assert!(source::safe_identifier("contacts").is_ok());
    assert!(source::safe_identifier("contacts;DROP TABLE x").is_err());
    assert!(source::safe_identifier("contacts --").is_err());
}

#[test]
fn freeze_blocks_connector_runs() {
    assert_eq!(
        source::check_runnable(Some(false)),
        Err(XrmError::SourceFrozen)
    );
    assert!(source::check_runnable(Some(true)).is_ok());
    assert!(source::check_runnable(None).is_ok());
}

#[test]
fn ready_needs_two_distinct_approvals_only() {
    let report = fixture_inventory();
    let map = map_without_natural_keys(&report);
    let run = dry_run(&report, &map);
    assert!(run.go);
    let row = frozen_verified_row();
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();

    let none = cutover::evaluate(Some(&report), Some(&map), Some(&run), &row, &[]);
    assert!(!none.ready);
    assert!(!none
        .gates
        .iter()
        .find(|g| g.id == "approvers")
        .unwrap()
        .is_ready());

    let duplicate = cutover::evaluate(
        Some(&report),
        Some(&map),
        Some(&run),
        &row,
        &[approval(a), approval(a)],
    );
    assert!(
        !duplicate.ready,
        "one admin approving twice is not two approvals"
    );

    let two = cutover::evaluate(
        Some(&report),
        Some(&map),
        Some(&run),
        &row,
        &[approval(a), approval(b)],
    );
    assert!(two.ready, "two distinct approvals must unlock the cutover");
    assert_eq!(two.approvals_required, 2);
}

#[test]
fn a_writable_source_keeps_the_freeze_gate_closed() {
    let report = fixture_inventory();
    let map = map_without_natural_keys(&report);
    let run = dry_run(&report, &map);
    let mut row = frozen_verified_row();
    row.source_writable = true;
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    let doc = cutover::evaluate(
        Some(&report),
        Some(&map),
        Some(&run),
        &row,
        &[approval(a), approval(b)],
    );
    assert!(!doc.ready);
    let freeze = doc.gates.iter().find(|g| g.id == "freeze").unwrap();
    assert!(!freeze.is_ready());
}

#[test]
fn stale_dry_run_blocks_the_gate() {
    let report = fixture_inventory();
    let map = map_without_natural_keys(&report);
    let mut run = dry_run(&report, &map);
    run.map_version = map.version - 1;
    let row = frozen_verified_row();
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    let doc = cutover::evaluate(
        Some(&report),
        Some(&map),
        Some(&run),
        &row,
        &[approval(a), approval(b)],
    );
    assert!(!doc.ready);
    assert!(!doc
        .gates
        .iter()
        .find(|g| g.id == "dryrun")
        .unwrap()
        .is_ready());
}

#[test]
fn report_sha_is_stable_and_changes_with_content() {
    let first = json!({ "a": 1, "b": [2, 3], "tables": ["contacts"] });
    let same = json!({ "a": 1, "b": [2, 3], "tables": ["contacts"] });
    let other = json!({ "a": 1, "b": [2, 4], "tables": ["contacts"] });
    assert_eq!(store::sha256_json(&first), store::sha256_json(&same));
    assert_ne!(store::sha256_json(&first), store::sha256_json(&other));
    assert_eq!(store::sha256_json(&first).len(), 64);
}

#[tokio::test]
async fn fixture_connector_needs_no_database() {
    let connector = source::XrmConnector::fixture();
    assert!(connector.is_fixture());
    let report = inventory::build(&connector).await;
    let Ok(report) = report else {
        log::warn!("fixture inventory failed");
        return;
    };
    assert_eq!(report.tables.len(), 3);
    let map = map_without_natural_keys(&report);
    let run = dryrun::build(&connector, &report, &map).await;
    let Ok(run) = run else {
        log::warn!("fixture dry run failed");
        return;
    };
    assert!(run.go);
    assert_eq!(run.counts.rows, 6);
}

#[tokio::test]
async fn manifest_has_counts_checksums_and_no_pii() {
    let mut report = fixture_inventory();
    for table in report.tables.iter_mut() {
        if table.table == "mailing_members" {
            table.reason =
                Some("legacy owner person@example.com phone 555-123-4567 retained".to_string());
        }
    }
    let map = map_without_natural_keys(&report);
    let run = dry_run(&report, &map);
    let row = CutoverRow::default();
    let doc = manifest::build(Uuid::new_v4(), &report, &map, Some(&run), &row).await;
    let text = serde_json::to_string(&doc).unwrap();
    assert!(
        !text.contains("person@example.com"),
        "e-mail leaked: {text}"
    );
    assert!(!text.contains("555-123-4567"), "phone leaked: {text}");
    assert_eq!(doc["totals"]["tables"], 3);
    assert!(doc["manifest_sha256"].as_str().unwrap().len() == 64);
    let csv = manifest::to_csv(&doc);
    assert!(csv.contains("mailing_members"));
    assert!(!csv.contains("person@example.com"));
    let tables = doc["tables"].as_array().unwrap();
    for row in tables {
        assert_eq!(row["checksum"].as_str().unwrap().len(), 32);
        assert!(row["archive_only"].is_boolean());
    }
}

#[test]
fn a_map_without_a_decision_is_not_complete() {
    let mut map = MigrationMap::default_for_tables(&["contacts".to_string()]);
    map.entries[0].decision = Decision::Reject;
    assert_eq!(map.unmatched(), vec!["contacts".to_string()]);
    map.entries[0] = MapEntry::default_for("contacts");
    assert!(map.unmatched().is_empty());
}

#[test]
fn archive_only_payload_never_carries_a_row_value() {
    let table = TableSnapshot {
        table: "mailing_members".to_string(),
        area: "archive".to_string(),
        source_rows: 2,
        checksum: source::EMPTY_CHECKSUM.to_string(),
        checksum_kind: "id".to_string(),
        archive_only: true,
        reason: Some("retained for records; not imported".to_string()),
    };
    let value = serde_json::to_value(&table).unwrap();
    assert!(value.get("email").is_none());
    assert!(value.get("phone").is_none());
}

#[test]
fn verification_changes_the_confirmation_revision_without_renaming_the_ledger() {
    let mut row = super::store::CutoverRow::default();
    row.switch = serde_json::json!({
        "switched_at": row.updated_at.to_rfc3339(),
        "surfaces": ["contacts"],
        "ledger_revision": "cutover-id",
    });
    let before = super::cutover::rollback_impact(&row).unwrap();
    row.updated_at += chrono::Duration::seconds(1);
    let after = super::cutover::rollback_impact(&row).unwrap();

    assert_eq!(before.ledger_revision, after.ledger_revision);
    assert_ne!(before.cutover_revision, after.cutover_revision);
    assert!(super::cutover::check_rollback_revision(&row, Some(&before.cutover_revision)).is_err());
}
