//! Offline tests for the goals export (#3255): envelope, flat CSV, filters and
//! permissions. No database — [`assemble_envelope`] takes records.
//!
//! The round trip through the #3214 importer lives in
//! `export_roundtrip_tests.rs`; the shared builders in
//! `export_test_fixtures.rs`.

use super::export_csv::{render_csv, CSV_COLUMNS};
use super::export_scope::{export_file_name, owner_identifier, period_matches};
use super::export_test_fixtures::*;
use super::export_types::{ExportScope, ExportScopeInfo};
use super::import_parse::parse_document;
use super::import_types::ImportFormat;
use super::org_unit_rules::OrgUnitIndex;
use super::*;
use std::collections::HashMap;

/// The export fixtures predate the unit registry, so an empty scope keeps the
/// owner/visibility rule these tests assert (#3251).
fn objective_in_export_scope(
    record: &ObjectiveRecord,
    scope: ExportScope,
    viewer_ids: &[Uuid],
    period: Option<&str>,
    include_archived: bool,
    org_id: Uuid,
    branch_id: Uuid,
) -> bool {
    let actor = ActorScope::new(
        viewer(),
        false,
        OrgUnitIndex::default(),
        Vec::new(),
        Vec::new(),
    );
    super::export_scope::objective_in_export_scope(
        record,
        scope,
        viewer_ids,
        period,
        include_archived,
        org_id,
        branch_id,
        &actor,
    )
}

#[test]
fn the_envelope_carries_schema_scope_counts_and_grading() {
    let export = sample_export(false);
    assert_eq!(export.schema_version, 1);
    assert_eq!(export.scope.org_id, org());
    assert_eq!(export.scope.branch_id, branch());
    assert_eq!(export.scope.bot_id, bot());
    assert_eq!(export.scope.visibility, "visible");
    assert_eq!(export.counts.objectives, 2);
    assert_eq!(export.counts.key_results, 2);
    assert_eq!(export.counts.check_ins, 3);
    assert_eq!(export.counts.alignment_edges, 1);
    assert_eq!(export.counts.archived_objectives, 0);
    assert_eq!(export.scores.len(), 2);

    let parent = export
        .objectives
        .iter()
        .find(|objective| objective.title == "Grow ARR")
        .expect("parent objective");
    let child = export
        .objectives
        .iter()
        .find(|objective| objective.title == "Ship faster")
        .expect("child objective");
    // Alignment: the child points at the parent's external id.
    assert_eq!(child.parent, Some(parent.external_id.clone()));
    // Scores: derived for the parent, manual for the child.
    assert_eq!(parent.score_source, "derived");
    assert!((parent.score - 0.5).abs() < 1e-6);
    assert_eq!(child.score_source, "manual");
    assert!((child.score - 0.8).abs() < 1e-6);
    assert_eq!(child.status_source, "manual");
    assert_eq!(child.effective_status, "at_risk");
    assert_eq!(child.score_override, Some(0.8));
    assert_eq!(child.status_override.as_deref(), Some("at_risk"));
    // Check-in history is complete, oldest first, values and instants intact.
    let history = &parent.key_results[0].check_ins;
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].new_value, 20.0);
    assert_eq!(history[1].previous_value, Some(20.0));
    assert_eq!(history[1].created_at, at(5));
    // Owner is the identifier the app shows, and no secret travels with it.
    assert_eq!(parent.owner.as_deref(), Some("ana"));
    let json = serde_json::to_string(&export).expect("envelope serializes");
    let lower = json.to_ascii_lowercase();
    assert!(lower.contains("\"schema_version\":1"));
    for forbidden in ["password", "api_key", "access_token", "secret"] {
        assert!(!lower.contains(forbidden), "no {forbidden} in the export");
    }
}

#[test]
fn spreadsheet_text_is_literal_without_changing_json_titles() {
    let mut export = sample_export(false);
    export.objectives[0].title = "=1".to_string();
    let csv = render_csv(&export).expect("csv renders");
    assert!(csv.contains("'=1"));
    assert_eq!(export.objectives[0].title, "=1");
}

#[test]
fn the_csv_is_one_flat_file_with_a_type_column() {
    let export = sample_export(false);
    let csv = render_csv(&export).expect("csv renders");
    let mut reader = csv::Reader::from_reader(csv.as_bytes());
    let headers = reader.headers().expect("headers").clone();
    assert_eq!(headers.len(), CSV_COLUMNS.len());
    assert_eq!(headers.get(0), Some("type"));
    let note_column = headers
        .iter()
        .position(|header| header == "check_in_note")
        .expect("note column");

    let mut kinds: HashMap<String, usize> = HashMap::new();
    let mut note_seen = false;
    for record in reader.records() {
        let record = record.expect("row parses");
        assert_eq!(record.len(), headers.len(), "every row has every column");
        let kind = record.get(0).unwrap_or_default().to_string();
        *kinds.entry(kind.clone()).or_insert(0) += 1;
        if kind == "check_in" && record.get(note_column) == Some("mid, \"quoted\"") {
            note_seen = true;
        }
    }
    assert_eq!(kinds.get("objective"), Some(&2));
    assert_eq!(kinds.get("key_result"), Some(&2));
    assert_eq!(kinds.get("check_in"), Some(&3));
    assert_eq!(kinds.get("alignment"), Some(&1));
    assert!(note_seen, "a comma/quote in a note stays one cell");

    // The same file imports its objectives and key results back (history is
    // JSON-only), and the repeated columns do not create duplicates.
    let document = parse_document(ImportFormat::Csv, &csv).expect("csv parses");
    assert!(document.issues.is_empty(), "{:?}", document.issues);
    assert_eq!(document.objectives.len(), 2);
    assert_eq!(
        document
            .objectives
            .iter()
            .map(|objective| objective.key_results.len())
            .sum::<usize>(),
        2
    );
    let child = document
        .objectives
        .iter()
        .find(|objective| objective.title == "Ship faster")
        .expect("child row");
    assert_eq!(child.parent, Some(Uuid::from_u128(0x01).to_string()));
}

#[test]
fn the_period_filter_accepts_the_canonical_and_legacy_spellings() {
    assert!(period_matches("Q4", "q4-2026"));
    assert!(period_matches("q4-2026", "Q4"));
    assert!(period_matches("q4-2026", "Q4 2026"));
    assert!(period_matches("q4-2026", "q4_2026"));
    assert!(!period_matches("q3-2026", "q4-2026"));

    let record = objective_record(
        Uuid::from_u128(0x31),
        "Grow ARR",
        viewer(),
        None,
        "team",
        None,
    );
    let visible = &[viewer()];
    assert!(objective_in_export_scope(
        &record,
        ExportScope::Visible,
        visible,
        Some("q4-2026"),
        false,
        org(),
        branch()
    ));
    assert!(!objective_in_export_scope(
        &record,
        ExportScope::Visible,
        visible,
        Some("q3-2026"),
        false,
        org(),
        branch()
    ));
}

#[test]
fn include_archived_changes_the_file() {
    let archived = objective_record(
        Uuid::from_u128(0x41),
        "Old goal",
        viewer(),
        None,
        "team",
        Some(at(7)),
    );
    let visible = &[viewer()];
    assert!(!objective_in_export_scope(
        &archived,
        ExportScope::Visible,
        visible,
        None,
        false,
        org(),
        branch()
    ));
    assert!(objective_in_export_scope(
        &archived,
        ExportScope::Visible,
        visible,
        None,
        true,
        org(),
        branch()
    ));

    let active = sample_export(false);
    let with_archived = sample_export(true);
    assert_eq!(with_archived.counts.objectives, 3);
    assert_eq!(with_archived.counts.archived_objectives, 1);
    let active_csv = render_csv(&active).expect("csv");
    let archived_csv = render_csv(&with_archived).expect("csv");
    assert_ne!(active_csv, archived_csv);
    assert!(!active_csv.contains("Old goal"));
    assert!(archived_csv.contains("Old goal"));
}

#[test]
fn a_non_admin_export_of_the_organization_is_refused_with_a_typed_code() {
    assert_eq!(
        ExportScope::from_query(None, false).ok(),
        Some(ExportScope::Visible)
    );
    assert_eq!(
        ExportScope::from_query(Some("organization"), true).ok(),
        Some(ExportScope::Organization)
    );
    assert!(matches!(
        ExportScope::from_query(Some("org"), false),
        Err(GoalsError::ExportForbidden { .. })
    ));
    assert!(ExportScope::from_query(Some("galaxy"), true).is_err());

    // A private objective of another user never enters the visible file, and a
    // row of another tenant never enters either scope.
    let foreign_private = objective_record(
        Uuid::from_u128(0x51),
        "Someone else",
        other_user(),
        None,
        "private",
        None,
    );
    let visible = &[viewer()];
    assert!(!objective_in_export_scope(
        &foreign_private,
        ExportScope::Visible,
        visible,
        None,
        false,
        org(),
        branch()
    ));
    assert!(objective_in_export_scope(
        &foreign_private,
        ExportScope::Organization,
        visible,
        None,
        false,
        org(),
        branch()
    ));
    let mut cross_tenant = foreign_private;
    cross_tenant.org_id = Uuid::from_u128(0x99);
    assert!(!objective_in_export_scope(
        &cross_tenant,
        ExportScope::Organization,
        visible,
        None,
        true,
        org(),
        branch()
    ));

    let (status, body) =
        crate::goals_types::into_response::lifecycle_refusal(&GoalsError::ExportForbidden {
            scope: "organization".to_string(),
        })
        .expect("the refusal is typed");
    assert_eq!(status, axum::http::StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "export_forbidden");
    assert_eq!(body["scope"], "organization");
}

#[test]
fn the_owner_column_is_the_identifier_the_app_already_shows() {
    assert_eq!(
        owner_identifier("ana", Some("ana@example.com")),
        Some("ana".to_string())
    );
    assert_eq!(
        owner_identifier("", Some("ana@example.com")),
        Some("ana@example.com".to_string())
    );
    assert_eq!(owner_identifier("   ", None), None);

    let scope = ExportScopeInfo {
        period: Some("../../etc/passwd".to_string()),
        ..scope_info(false)
    };
    let name = export_file_name(&scope, "json");
    assert!(name.starts_with("goals-"));
    assert!(name.ends_with(".json"));
    assert!(!name.contains('/') && !name.contains('\\'), "{name}");
}

#[test]
fn same_viewer_exports_only_the_selected_branch_and_organization() {
    let second = Uuid::from_u128(0x22);
    let first_id = Uuid::from_u128(0x101);
    let second_id = Uuid::from_u128(0x102);
    for (selected, expected) in [(branch(), first_id), (second, second_id)] {
        let mut scope = scope_info(false);
        scope.branch_id = selected;
        let rows = [
            (first_id, org(), branch()),
            (second_id, org(), second),
            (Uuid::from_u128(0x103), Uuid::from_u128(0x99), selected),
        ];
        let sources = rows.into_iter().filter_map(|(id, tenant, workspace)| {
            let mut row = objective_record(id, "Sample", viewer(), None, "private", None);
            row.org_id = tenant;
            row.branch_id = workspace;
            objective_in_export_scope(
                &row, ExportScope::Visible, &[viewer()], None, false, org(), selected,
            ).then(|| source(row, Vec::new(), Vec::new(), None))
        }).collect();
        let result = super::export::assemble_envelope(scope, at(1), today(), sources);
        assert_eq!(result.counts.objectives, 1);
        assert_eq!(result.objectives.iter().map(|row| row.id).collect::<Vec<_>>(), [expected]);
    }
}
