//! A03 (#4669) — MPP refusal, duplicate-UID and capability evidence offline.
//!
//! Renamed XML, protected or truncated MPP, duplicate task UIDs and the
//! unsupported legacy generation must never advertise native `.mpp` write
//! support. The MPP14 fixtures must be classified read-only by the existing
//! reader with explicit disclosure that baselines are not imported from MPP.

use crate::export::{
    capabilities_json, export_mpp_copy, is_native_mpp_payload, mpp_save_preflight,
    read_native_mpp_independently,
};
use crate::import::{ImportFormat, ImportOptions, ImportResult, ProjectImportService};
use crate::revision::preview_import;
use serde_json::json;

const BASELINE_PROJECT_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Baseline Preflight</Name>
  <StartDate>2026-02-02T09:00:00</StartDate>
  <Tasks>
    <Task><UID>7</UID><Name>Parent</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel>
      <Start>2026-02-02T09:00:00</Start><Finish>2026-02-02T17:00:00</Finish>
      <Duration>PT8H0M0S</Duration>
      <Baseline><Number>0</Number><Start>2026-02-02T09:00:00</Start>
        <Finish>2026-02-02T17:00:00</Finish><Work>PT8H0M0S</Work><Duration>PT8H0M0S</Duration></Baseline>
    </Task>
  </Tasks>
</Project>"#;

const DUPLICATE_UID_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Duplicate UID Probe</Name>
  <Tasks>
    <Task><UID>7</UID><Name>First seven</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel>
      <Start>2026-02-02T09:00:00</Start><Finish>2026-02-02T17:00:00</Finish><Duration>PT8H0M0S</Duration></Task>
    <Task><UID>7</UID><Name>Second seven</Name><WBS>2</WBS><OutlineLevel>1</OutlineLevel>
      <Start>2026-02-03T09:00:00</Start><Finish>2026-02-03T17:00:00</Finish><Duration>PT8H0M0S</Duration></Task>
  </Tasks>
</Project>"#;

const MPP14_NESTED: &[u8] = include_bytes!("../../tests/fixtures/mpp/mpp14-nested.mpp");
const MPP14_DESKTOP: &[u8] = include_bytes!("../../tests/fixtures/mpp/mpp14-desktop-delivery.mpp");
const RENAMED_XML_MPP: &[u8] = include_bytes!("../../tests/fixtures/mpp/renamed-xml-mpp.mpp");
const PROTECTED_MPP14: &[u8] = include_bytes!("../../tests/fixtures/mpp/protected-mpp14.mpp");
const TRUNCATED_MPP14: &[u8] = include_bytes!("../../tests/fixtures/mpp/truncated-mpp14.mpp");
const LEGACY_MPP12: &[u8] = include_bytes!("../../tests/fixtures/mpp/legacy-mpp12.mpp");

fn try_xml(xml: &str) -> Result<ImportResult, String> {
    ProjectImportService::new().import(
        xml.as_bytes(),
        ImportOptions {
            format: ImportFormat::MsProjectXml,
            ..ImportOptions::default()
        },
    )
}

fn try_mpp(bytes: &[u8]) -> Result<ImportResult, String> {
    ProjectImportService::new().import(
        bytes,
        ImportOptions {
            format: ImportFormat::MsProjectMpp,
            ..ImportOptions::default()
        },
    )
}

fn assert_read_only_capabilities() {
    let capabilities = capabilities_json();
    assert_eq!(capabilities["import"]["xml"]["read"], json!(true));
    assert_eq!(capabilities["import"]["xml"]["write"], json!(true));
    assert_eq!(capabilities["import"]["mpp"]["read"], json!(true));
    assert_eq!(capabilities["import"]["mpp"]["write"], json!(false));
    assert_eq!(capabilities["export"]["xml"]["write"], json!(true));
    assert_eq!(capabilities["export"]["mpp"]["write"], json!(false));
    assert_eq!(capabilities["export"]["mpp"]["write_verified"], json!(false));
    assert_eq!(capabilities["export"]["mpp"]["write_versions"], json!([]));
    assert_eq!(capabilities["writer"]["verified"], json!(false));
    assert!(!crate::export::mpp::MPP_NATIVE_WRITE_VERIFIED);
    assert!(super::MPP_SUPPORT_MATRIX.iter().all(|entry| !entry.write));
    let readable: Vec<&str> = super::MPP_SUPPORT_MATRIX
        .iter()
        .filter(|entry| entry.read)
        .map(|entry| entry.id)
        .collect();
    assert_eq!(readable, vec!["MPP14"]);
}

#[test]
fn a03_refusals_duplicate_uids_and_unsupported_versions_never_claim_native_write() {
    assert_read_only_capabilities();
    let Ok(imported) = try_xml(BASELINE_PROJECT_XML) else {
        assert!(false, "baseline preflight fixture must import");
        return;
    };
    let preflight = mpp_save_preflight(
        &imported.project,
        &imported.tasks,
        &imported.resources,
        true,
    );
    assert!(!preflight.native_write_available);
    assert!(!preflight.destructive_overwrite_allowed);
    assert!(preflight
        .unsupported_fields
        .iter()
        .any(|field| field.field == "baselines" && field.affected_count == 1));
    match export_mpp_copy(
        imported.project.id,
        &imported.project,
        &imported.tasks,
        &imported.resources,
        &imported.assignments,
    ) {
        Ok(_) => assert!(false, "native MPP write must remain refused"),
        Err(error) => {
            assert_eq!(error.error, "unsupported_format");
            assert!(!error.write_supported);
            assert!(error.message.contains("XML"));
        }
    }
    assert!(!is_native_mpp_payload(RENAMED_XML_MPP));

    let refusal_cases: [(&[u8], &str, &str); 4] = [
        (RENAMED_XML_MPP, "not a Microsoft Project", "XML"),
        (PROTECTED_MPP14, "password protected", "XML"),
        (TRUNCATED_MPP14, "truncated", "XML"),
        (LEGACY_MPP12, "MPP12 (Project 2007)", "MPP14"),
    ];
    for (bytes, expected, route) in refusal_cases {
        match try_mpp(bytes) {
            Ok(_) => assert!(
                false,
                "refused input must not produce an import: {expected}"
            ),
            Err(error) => {
                let lower = error.to_lowercase();
                assert!(
                    lower.contains(&expected.to_lowercase()),
                    "{expected}: {error}"
                );
                assert!(lower.contains(&route.to_lowercase()), "{route}: {error}");
                assert!(error.contains("No project was created"), "{error}");
            }
        }
        assert_read_only_capabilities();
    }

    let Ok(duplicate) = try_xml(DUPLICATE_UID_XML) else {
        assert!(false, "duplicate UID fixture must import with disclosure");
        return;
    };
    assert_eq!(duplicate.tasks.len(), 1);
    assert_eq!(duplicate.stats.tasks_skipped, 1);
    assert_eq!(duplicate.tasks[0].name, "First seven");
    assert!(duplicate
        .warnings
        .iter()
        .any(|warning| warning.code == "DUPLICATE_TASK_UID"));
    let preview = preview_import(None, &[], &[], &[], &duplicate);
    assert!(preview
        .duplicate_uids
        .iter()
        .any(|issue| issue.code == "DUPLICATE_TASK_UID"));
    assert!(preview
        .pending_decisions
        .iter()
        .any(|decision| decision.code == "DUPLICATE_SOURCE_UID"));
    assert!(!preview.can_apply_without_decisions);
    let duplicate_preflight = mpp_save_preflight(
        &duplicate.project,
        &duplicate.tasks,
        &duplicate.resources,
        false,
    );
    assert!(!duplicate_preflight.native_write_available);
    assert!(!duplicate_preflight.destructive_overwrite_allowed);
    assert_read_only_capabilities();
}

#[test]
fn a03_mpp14_fixtures_are_classified_read_only_and_disclose_unimported_baselines() {
    assert_read_only_capabilities();
    for bytes in [MPP14_NESTED, MPP14_DESKTOP] {
        let report = match read_native_mpp_independently(bytes) {
            Ok(report) => report,
            Err(error) => {
                assert!(false, "MPP14 fixture must be a native container: {error}");
                continue;
            }
        };
        assert!(report.native_cfb);
        assert!(report.has_project_stream);
        let imported = match try_mpp(bytes) {
            Ok(result) => result,
            Err(error) => {
                assert!(
                    false,
                    "MPP14 fixture must be read by the existing reader: {error}"
                );
                continue;
            }
        };
        assert_eq!(
            imported.project.settings.source_kind.as_deref(),
            Some("ms_project_mpp")
        );
        assert_eq!(imported.tasks.len(), 4);
        assert!(imported
            .warnings
            .iter()
            .any(|warning| warning.code == "MPP_UNSUPPORTED_FIELDS"
                && warning.message.contains("Baselines")));
        assert!(imported
            .warnings
            .iter()
            .any(|warning| warning.code == "MPP_LOSSY_FIELDS"));
        assert!(imported
            .tasks
            .iter()
            .all(|task| task.meta.source.source_uid.is_some()));
        let preflight =
            mpp_save_preflight(&imported.project, &imported.tasks, &imported.resources, true);
        assert!(!preflight.native_write_available);
        assert!(!preflight.destructive_overwrite_allowed);
        assert_read_only_capabilities();
    }
}
