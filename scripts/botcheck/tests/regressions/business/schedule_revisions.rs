//! Offline Rust botcheck contract for #4275: preserve source plan lineage and
//! typed UIDs across contractor schedule revisions, reconstruct parent/sibling
//! hierarchy, preview/apply changes with explicit conflict decisions, retain
//! local IDs/actuals/assignments/baselines and keep reimport/rollback safe.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("../.."))
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn source_identity_and_rollback_model_is_persisted_instead_of_row_positions() {
    let types = read("botserver/crates/botproject/src/types.rs");
    for needle in [
        "pub struct SourceIdentity",
        "pub source_plan_id: Option<String>",
        "pub source_uid: Option<i64>",
        "pub sibling_order: Option<u32>",
        "pub source_plan_uid: Option<i64>",
        "pub applied_revision_keys: Vec<String>",
        "pub struct ProjectRevisionRollback",
        "pub previous_project: Box<Project>",
        "pub previous_tasks: Vec<ProjectTask>",
        "pub revision_rollbacks: Vec<ProjectRevisionRollback>",
    ] {
        assert!(types.contains(needle), "types missing {needle}");
    }
    let calendar = read("botserver/crates/botproject/src/import/ms_project_calendar.rs");
    assert!(calendar.contains("source_plan_id: Option<&str>"));
    assert!(calendar.contains("source: SourceIdentity {"));
    assert!(calendar.contains("source_uid: Some(i64::from(calendar.uid))"));
}

#[test]
fn readers_store_unique_ids_handle_uid_zero_and_flag_duplicates_or_unresolved_refs() {
    let xml = read("botserver/crates/botproject/src/import/import_ms_project_xml.rs");
    let import = read("botserver/crates/botproject/src/import/import.rs");
    let mpp = read("botserver/crates/botproject/src/import/mpp_plan.rs");
    let json = read("botserver/crates/botproject/src/import/import_ms_project_mpp.rs");
    let csv = read("botserver/crates/botproject/src/import/import_csv.rs");
    let import_mod = read("botserver/crates/botproject/src/import/mod.rs");

    assert!(import_mod.contains("SourcePlanId"));
    assert!(import_mod.contains("SourcePlanUID"));
    assert!(import_mod.contains("source_plan_uid: Option<i64>"));
    assert!(xml.contains("SUMMARY_TASK_UID_ZERO"));
    assert!(xml.contains("ms_task.uid == 0"));
    assert!(xml.contains("DUPLICATE_TASK_UID"));
    assert!(xml.contains("DUPLICATE_RESOURCE_UID"));
    assert!(xml.contains("DUPLICATE_ASSIGNMENT_UID"));
    assert!(xml.contains("UNRESOLVED_PARENT"));
    assert!(xml.contains("source_uid: Some(i64::from(ms_task.uid))"));
    assert!(xml.contains("source_uid: Some(i64::from(ms_resource.uid))"));
    assert!(xml.contains("source_uid: Some(i64::from(ms_assignment.uid))"));
    assert!(xml.contains("ms-project-guid:"));
    assert!(xml.contains("ms-project-uid:"));
    assert!(import.contains("resolve_task_hierarchy"));
    assert!(import.contains("assign_sibling_order"));
    assert!(import.contains("task.meta.source.sibling_order = Some(*next_order)"));
    assert!(import.contains("let parent = match task.parent_id"));
    assert!(mpp.contains("MPP_SUMMARY_TASK_UID_ZERO"));
    assert!(mpp.contains("MPP_DUPLICATE_TASK_UID"));
    assert!(mpp.contains("MPP_DUPLICATE_RESOURCE_UID"));
    assert!(mpp.contains("source_uid: Some(i64::from(source.uid))"));
    assert!(json.contains("source_uid: json_task"));
    assert!(json.contains("UNRESOLVED_PREDECESSOR"));
    assert!(json.contains("old_id_map"));
    assert!(csv.contains("source_uid: Some(source_uid)"));
    assert!(csv.contains("sibling_order: Some((source_uid - 1) as u32)"));
}

#[test]
fn xml_map_and_json_round_trip_plan_identity_typed_uids_hierarchy_and_actuals() {
    let export = read("botserver/crates/botproject/src/export.rs");
    for needle in [
        "<SourcePlanId>",
        "<SourcePlanUID>",
        "build_source_uid_map",
        "ordered_tasks_for_export",
        "compare_wbs_codes",
        "source_uid: t.meta.source.source_uid",
        "sibling_order: t.meta.source.sibling_order",
        "parent_id: t.parent_id",
        "assignment_uid.get(&assignment.id)",
        "resource.meta.source.source_uid",
        "task.meta.source.source_uid",
    ] {
        assert!(export.contains(needle), "export missing {needle}");
    }
    let pool = read("botserver/crates/botproject/src/service/with_pool.rs");
    assert!(pool.contains("compare_wbs"));
    assert!(pool.contains("(Ok(left_number), Ok(right_number)) => left_number.cmp(&right_number)"));
    assert!(!pool.contains("a.wbs.cmp(&b.wbs)"));
}

#[test]
fn revision_preview_matches_by_lineage_and_uid_and_names_all_change_kinds() {
    let identity = read("botserver/crates/botproject/src/revision/identity.rs");
    let preview = read("botserver/crates/botproject/src/revision/preview.rs");
    let helpers = read("botserver/crates/botproject/src/revision/preview_helpers.rs");
    let entities = read("botserver/crates/botproject/src/revision/preview_entities.rs");
    let types = read("botserver/crates/botproject/src/revision/types.rs");

    assert!(identity.contains("pub(super) fn verify_lineage"));
    assert!(identity.contains("LineageStatus::Verified"));
    assert!(identity.contains("LineageStatus::Mismatch"));
    assert!(identity.contains("LineageStatus::Uncertain"));
    assert!(identity.contains("pub fn plan_fingerprint"));
    assert!(identity.contains("revision_apply_key"));
    assert!(types.contains("pub lineage_status: LineageStatus"));
    assert!(types.contains("pub pending_decisions: Vec<PendingDecision>"));
    assert!(types.contains("pub dependency_effects: Vec<String>"));
    assert!(types.contains("pub milestone_effect: Option<String>"));
    assert!(types.contains("pub duplicate_uids: Vec<RevisionIssue>"));
    assert!(types.contains("pub unresolved_references: Vec<RevisionIssue>"));
    for needle in [
        "UNCERTAIN_LINEAGE",
        "LINEAGE_MISMATCH",
        "DUPLICATE_SOURCE_UID",
        "CONFLICTING_LOCAL_ACTUALS",
        "REMOVED_APPROVED_WORK",
        "MISSING_SOURCE_UID",
        "UNRESOLVED_PREDECESSOR",
        "UNRESOLVED_ASSIGNMENT_REFERENCE",
        "milestone_renamed_identity_preserved",
        "deleted_milestone_evidence_not_reassigned",
        "dependency_added",
        "dependency_removed",
        "requires_decision",
    ] {
        let haystack = format!("{preview}\n{helpers}\n{entities}");
        assert!(haystack.contains(needle), "revision preview missing {needle}");
    }
    assert!(helpers.contains("actuals_conflict"));
    assert!(helpers.contains("task_is_approved"));
    assert!(entities.contains("entity: \"resource\""));
    assert!(entities.contains("entity: \"assignment\""));
    assert!(entities.contains("entity: \"calendar\""));
    assert!(!helpers.contains("current.name == incoming.name"));
    assert!(!preview.contains("matched(by_name"));
}

#[test]
fn apply_is_atomic_decision_gated_idempotent_and_keeps_rollback_history() {
    let apply = read("botserver/crates/botproject/src/revision/apply.rs");
    let entities = read("botserver/crates/botproject/src/revision/apply_entities.rs");
    let durable = read("botserver/crates/botproject/src/service/durable.rs");
    let handlers = read("botserver/crates/botproject/src/handlers/import_revision.rs");
    let lib = read("botserver/crates/botproject/src/lib.rs");

    for needle in [
        "validate_decisions",
        "Decision is required for",
        "LineageMismatch",
        "actuals_conflict",
        "REMOVED_APPROVED_WORK",
        "copy_local_actuals",
        "task_kept_on_removal",
        "current_tasks_by_uid",
        "merged_project.baselines",
        "merged_project.reporting_publications",
        "merged_project.revision_rollbacks",
        "incoming_duplicate_uids",
    ] {
        assert!(apply.contains(needle), "apply missing {needle}");
    }
    assert!(entities.contains("current_resources_by_uid"));
    assert!(entities.contains("current_assignments_by_uid"));
    assert!(entities.contains("matched_assignment_ids"));
    assert!(entities.contains("next_assignment.id = current.id"));
    assert!(entities.contains("Source-managed resources missing"));

    for needle in [
        "pub async fn apply_revision_durable",
        "ProjectRevisionRollback",
        "previous_project.revision_rollbacks.clear()",
        "merged.revision_rollbacks.push(rollback)",
        "idempotent: true",
        "applied_revision_keys.push(apply_key)",
        "pub async fn restore_revision_rollback_durable",
        "record.id != rollback_id",
        "let (value, changed) = apply(&mut staged)?",
    ] {
        assert!(durable.contains(needle), "durable service missing {needle}");
    }
    for needle in [
        "preview_project_import",
        "compare_project_import",
        "restore_project_revision",
        "decision_required",
        "lineage_mismatch",
        "requires_decision",
        "/api/projects/import/preview",
        "/api/projects/import/compare",
        "revisions/:rollback_id/restore",
    ] {
        let haystack = format!("{handlers}\n{lib}");
        assert!(haystack.contains(needle), "API surface missing {needle}");
    }
    assert!(!handlers.contains("import_data_durable"));
}

#[test]
fn ui_offers_new_or_compare_cancel_is_noop_and_strings_exist_in_every_locale() {
    let html = read("botui/ui/suite/project/project.html");
    let import = read("botui/ui/suite/project/project-import.js");
    let revision = read("botui/ui/suite/project/project-import-revision.js");

    assert!(html.contains("project-import-revision.js"));
    assert!(import.contains("ProjectImportRevision.offerMode"));
    assert!(import.contains("performImportFile"));
    assert!(revision.contains("/api/projects/import/preview"));
    assert!(revision.contains("/api/projects/import/compare"));
    assert!(revision.contains("project_id"));
    assert!(revision.contains("base_revision"));
    assert!(revision.contains("decisions"));
    assert!(revision.contains("project-import-as-new"));
    assert!(revision.contains("project-import-compare"));
    assert!(revision.contains("function cancel()"));
    assert!(revision.contains("closeModal()"));
    assert!(!revision.contains("localStorage"));
    assert!(revision.contains("data-decision-code"));

    let required = [
        "project-import-revision-title",
        "project-import-compare-help",
        "project-import-as-new",
        "project-import-compare",
        "project-import-preview-loading",
        "project-import-preview-failed",
        "project-import-lineage-verified",
        "project-import-lineage-uncertain",
        "project-import-lineage-mismatch",
        "project-import-changes-summary",
        "project-import-already-applied",
        "project-import-duplicate-uids",
        "project-import-unresolved-references",
        "project-import-entity",
        "project-import-source-uid",
        "project-import-row",
        "project-import-details",
        "project-import-change-added",
        "project-import-change-moved",
        "project-import-change-changed",
        "project-import-change-deleted",
        "project-import-change-conflicting",
        "project-import-change-unchanged",
        "project-import-pending-decisions",
        "project-import-choose-decision",
        "project-import-apply-revision",
        "project-import-decision-required",
        "project-import-applied",
        "project-import-decision-accept-uncertain-lineage",
        "project-import-decision-import-as-new",
        "project-import-decision-skip-duplicates",
        "project-import-decision-keep-local",
        "project-import-decision-use-incoming",
        "project-import-decision-remove",
        "project-import-decision-keep",
    ];
    for locale in [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ] {
        let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        for key in required {
            assert!(
                catalog.contains(&format!("{key} =")),
                "{locale} missing {key}"
            );
        }
    }
    let pt = read("botlib/locales/pt-BR/ui-apps-runtime.ftl");
    assert!(pt.contains("project-import-compare = Comparar com o projeto atual"));
}

#[test]
fn committed_fixture_and_runtime_regression_cover_issue_scenario() {
    let fixture_a = read("botui/ui/suite/tests/fixtures/project/issue_4275_revision_a.xml");
    let fixture_b = read("botui/ui/suite/tests/fixtures/project/issue_4275_revision_b.xml");
    let other = read("botui/ui/suite/tests/fixtures/project/issue_4275_other_plan.xml");
    assert!(fixture_a.contains("<SourcePlanId>plan-4275-alpha</SourcePlanId>"));
    assert!(fixture_b.contains("<SourcePlanId>plan-4275-alpha</SourcePlanId>"));
    assert!(other.contains("<SourcePlanId>plan-4275-beta</SourcePlanId>"));
    assert_eq!(fixture_a.matches("<ParentUID>100</ParentUID>").count(), 12);
    for uid in ["<UID>17</UID>", "<UID>402</UID>", "<UID>9001</UID>"] {
        assert!(fixture_a.contains(uid), "fixture A missing {uid}");
        assert!(fixture_b.contains(uid), "fixture B missing {uid}");
    }
    assert!(fixture_a.contains("<WBS>1.2</WBS>"));
    assert!(fixture_a.contains("<WBS>1.10</WBS>"));
    assert!(fixture_a.matches("<Name>Inspection</Name>").count() >= 2);
    assert!(fixture_b.contains("<Name>Inspection revised</Name>"));
    assert!(fixture_b.contains("<WBS>1.10</WBS>"));
    assert!(fixture_b.contains("<ParentUID>403</ParentUID>"));
    assert!(fixture_b.contains("<ActualWork>PT2H</ActualWork>"));
    assert!(!fixture_b.contains("<UID>411</UID>"));

    let fixture_tests = read(
        "botserver/crates/botproject/src/revision/revision_4275_fixture_tests.rs",
    );
    let roundtrip_tests = read(
        "botserver/crates/botproject/src/revision/revision_4275_roundtrip_tests.rs",
    );
    let apply_tests =
        read("botserver/crates/botproject/src/revision/revision_4275_apply_tests.rs");
    assert!(fixture_tests.contains("issue_4275_revision_a.xml"));
    assert!(fixture_tests.contains("issue_4275_revision_b.xml"));
    assert!(fixture_tests.contains("issue_4275_other_plan.xml"));
    assert!(fixture_tests.contains("SUMMARY_TASK_UID_ZERO"));
    assert!(roundtrip_tests.contains("simulate_restart"));
    assert!(roundtrip_tests.contains("export_ms_project_xml"));
    assert!(roundtrip_tests.contains("export_json"));
    assert!(roundtrip_tests.contains("export_csv"));
    assert!(roundtrip_tests.contains("export_mpp_copy"));
    assert!(roundtrip_tests.contains("numeric WBS fallback"));
    assert!(apply_tests.contains("preview_import"));
    assert!(apply_tests.contains("apply_import"));
    assert!(apply_tests.contains("CONFLICTING_LOCAL_ACTUALS"));
    assert!(apply_tests.contains("REMOVED_APPROVED_WORK"));
    assert!(apply_tests.contains("LineageStatus::Mismatch"));
    assert!(apply_tests.contains("DUPLICATE_TASK_UID"));
    let revision_mod = read("botserver/crates/botproject/src/revision/mod.rs");
    assert!(revision_mod.contains("revision_4275_fixture_tests"));
    assert!(revision_mod.contains("revision_4275_roundtrip_tests"));
    assert!(revision_mod.contains("revision_4275_apply_tests"));
    let mpp_tests = read("botserver/crates/botproject/src/import/mpp_plan_tests.rs");
    assert!(mpp_tests.contains("fixture_uids_uid_zero_and_duplicate_names_survive_mpp_normalization"));
}

#[test]
fn p08_honest_original_and_export_errors_stay_wired() {
    let revision = read("botui/ui/suite/project/project-import-revision.js");
    let preview_meta = read("botui/ui/suite/project/project-import-preview-meta.js");
    let export = read("botui/ui/suite/project/project-import.js");
    assert!(revision.contains("projectImportMppVersion(detail)"));
    assert!(revision.contains("/password protected|mpp_unsupported/i.test(detail)"));
    assert!(!revision.contains("projectImportLooksUnsupportedMpp(message)"));
    for needle in [
        "source_kind",
        "schedule_precision",
        "internal_save_status",
        "output_filename",
        "affected_tasks",
    ] {
        assert!(preview_meta.contains(needle), "preview metadata missing {needle}");
    }
    assert!(export.contains("format=original-info"));
    assert!(export.contains("downloadProjectExport('preserved')"));
    assert!(export.contains("projectExportFilenameFromResponse"));
    assert!(export.contains("format=capabilities"));
    assert!(export.contains("mpp.write === true && mpp.write_verified === true"));
    let preflight = read("botserver/crates/botproject/src/export/mpp_preflight.rs");
    assert!(preflight.contains("source_bytes_preserved: source_bytes_present"));
    assert!(!preflight.contains("source_bytes_preserved: true"));
    let export_rs = read("botserver/crates/botproject/src/export_download_filename.rs");
    assert!(export_rs.contains("download.{extension}"));
    let offline = read("botui/ui/tests/project_import_revision_offline.js");
    assert!(offline.contains("exportChoices"));
    assert!(offline.contains("mobileSafePreviewRendering"));
}

#[test]
fn revision_production_files_stay_panic_free_and_bounded() {
    for rel in [
        "botserver/crates/botproject/src/revision/mod.rs",
        "botserver/crates/botproject/src/revision/types.rs",
        "botserver/crates/botproject/src/revision/identity.rs",
        "botserver/crates/botproject/src/revision/preview.rs",
        "botserver/crates/botproject/src/revision/preview_entities.rs",
        "botserver/crates/botproject/src/revision/preview_helpers.rs",
        "botserver/crates/botproject/src/revision/apply.rs",
        "botserver/crates/botproject/src/revision/apply_entities.rs",
        "botserver/crates/botproject/src/handlers/import_revision.rs",
    ] {
        let source = read(rel);
        assert!(!source.contains(".unwrap()"), "{rel} uses unwrap");
        assert!(!source.contains(".expect("), "{rel} uses expect");
        assert!(!source.contains("panic!("), "{rel} uses panic");
        assert!(!source.contains("todo!"), "{rel} uses todo");
        assert!(!source.contains("unimplemented!"), "{rel} uses unimplemented");
        assert!(!source.contains("#[allow"), "{rel} uses #[allow]");
        assert!(
            source.lines().count() <= 450,
            "{rel} exceeds the 450-line limit: {}",
            source.lines().count()
        );
    }
    let ui = read("botui/ui/suite/project/project-import-revision.js");
    assert!(ui.lines().count() <= 450, "revision UI script exceeds 450 lines");
}
