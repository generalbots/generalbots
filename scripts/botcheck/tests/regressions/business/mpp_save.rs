//! Offline Rust botcheck contract for #4266: honest native MPP save-copy
//! capability, host requirements, preflight disclosure, destructive overwrite
//! refusal, and output acceptance checks.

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
fn capabilities_and_host_requirements_never_advertise_unverified_write() {
    let mpp = read("botserver/crates/botproject/src/export/mpp.rs");
    let host = read("botserver/crates/botproject/src/export/mpp_host.rs");
    let export = read("botserver/crates/botproject/src/export.rs");

    assert!(export.contains("pub mod mpp_host;"));
    assert!(mpp.contains("pub const MPP_NATIVE_WRITE_VERIFIED: bool = false"));
    assert!(mpp.contains("MPP_SUPPORTED_WRITE_VERSIONS: &[&str] = &[]"));
    assert!(mpp.contains("\"write_verified\": MPP_NATIVE_WRITE_VERIFIED"));
    assert!(mpp.contains("\"verified_round_trips\": []"));
    assert!(mpp.contains("\"unverified_write_versions\": MPP_UNVERIFIED_WRITE_VERSIONS"));
    assert!(mpp.contains("\"host_requirements\": host_support_json()"));
    assert!(mpp.contains("\"verification_checks\": MPP_DESKTOP_ROUND_TRIP_CHECKS"));
    assert!(mpp.contains("\"writer\":"));
    assert!(mpp.contains("\"read\": true"));
    assert!(mpp.contains("\"write\": true"));
    assert!(mpp.contains("legacy_xml_consumers"));
    assert!(mpp.contains("mpp-legacy-xml"));

    assert!(host.contains("platform: \"windows\""));
    assert!(host.contains("platform: \"linux\""));
    assert!(host.contains("platform: \"macos\""));
    assert!(host.contains("supports_native_write: false"));
    assert!(host.contains("microsoft_project_desktop"));
    assert!(host.contains("licensed_local_writer"));
    assert!(host.contains("create_and_reopen_in_microsoft_project_without_repair_or_conversion"));
    assert!(host.contains("compare_unique_id_renamed_task_duration_signed_lag_hierarchy_shifts_assignments_actuals_baselines_custom_fields"));
    assert!(host.contains("recalculate_with_matching_options_and_same_driving_path_and_finish"));
    assert!(host.contains("independent_reader_confirms_native_ole_cfb_not_renamed_xml_or_original_bytes_after_edits"));
    assert!(host.contains("missing_host_requirement"));
    assert!(host.contains("unsupported_platform"));
    assert!(host.contains("unverified_desktop_round_trip"));
}

#[test]
fn round_trip_verification_seam_and_version_results_are_wired() {
    let mpp = read("botserver/crates/botproject/src/export/mpp.rs");
    let export = read("botserver/crates/botproject/src/export.rs");
    let roundtrip = read("botserver/crates/botproject/src/export/mpp_roundtrip.rs");
    let handler = format!(
        "{}\n{}",
        read("botserver/crates/botproject/src/handlers/export_project.rs"),
        read("botserver/crates/botproject/src/handlers/export_project_mpp.rs")
    );

    assert!(export.contains("pub mod mpp_roundtrip;"));
    assert!(export.contains("pub use mpp_roundtrip::*;"));
    assert!(mpp.contains("\"version_results\": version_results_json()"));
    assert!(roundtrip.contains("pub fn read_native_mpp_independently"));
    assert!(roundtrip.contains("pub fn compare_mpp_round_trip"));
    assert!(roundtrip.contains("pub fn verify_mpp_round_trip"));
    assert!(roundtrip.contains("pub fn deliver_mpp_copy"));
    assert!(roundtrip.contains("pub fn version_results_json"));
    assert!(roundtrip.contains("signed_lag"));
    assert!(roundtrip.contains("custom_fields"));
    assert!(roundtrip.contains("driving_path"));
    assert!(handler.contains("read_native_mpp_independently"));
}

#[test]
fn native_mpp_save_requires_save_copy_preflight_and_rejects_fake_outputs() {
    let mpp = read("botserver/crates/botproject/src/export/mpp.rs");
    let query = read("botserver/crates/botproject/src/handlers/mod.rs");
    let handler = format!(
        "{}\n{}",
        read("botserver/crates/botproject/src/handlers/export_project.rs"),
        read("botserver/crates/botproject/src/handlers/export_project_mpp.rs")
    );

    assert!(query.contains("pub save_mode: Option<String>"));
    assert!(query.contains("pub source_present: Option<bool>"));
    assert!(handler.contains("\"mpp-preflight\" | \"mpp_preflight\" =>"));
    assert!(handler.contains("query.source_present.unwrap_or(false)"));
    assert!(handler.contains("\"mpp\" =>"));
    assert!(handler.contains("save_mode"));
    assert!(handler.contains("\"copy\""));
    assert!(handler.contains("\"overwrite\""));
    assert!(handler.contains("destructive_overwrite_refused"));
    assert!(handler.contains("ensure_destructive_overwrite_allowed"));
    assert!(handler.contains("native_write_verified"));
    assert!(handler.contains("export_mpp_copy"));
    assert!(handler.contains("validate_mpp_copy_output"));
    assert!(handler.contains("download_bytes_response"));
    assert!(handler.contains("application/vnd.ms-project"));
    assert!(handler.contains("ms-project-native-mpp"));
    assert!(handler.contains("source_bytes_preserved"));
    assert!(handler.contains("unsupported_fields"));
    assert!(handler.contains("affected_total"));
    assert!(handler.contains("MppWriteError::unsupported"));
    assert!(handler.contains("StatusCode::NOT_IMPLEMENTED"));
    assert!(handler.contains("\"mpp-legacy-xml\" | \"mpp_xml_v1\" =>"));
    assert!(handler.contains("ms-project-xml-legacy-v1"));

    assert!(mpp.contains("pub fn validate_mpp_copy_output"));
    assert!(mpp.contains("pub fn native_write_verified"));
    assert!(mpp.contains("\"not_native_mpp\""));
    assert!(mpp.contains("\"unchanged_source_bytes\""));
    assert!(mpp.contains("source_modified"));
    assert!(mpp.contains("original == generated_bytes"));
    assert!(mpp.contains("is_native_mpp_payload"));
    assert!(mpp.contains("ensure_destructive_overwrite_allowed"));
    assert!(mpp.contains("preflight.source_bytes_preserved"));
    assert!(mpp.contains("BTreeSet"));
    assert!(mpp.contains("\"calendar_exceptions\""));
    assert!(mpp.contains("\"calendars\""));
    assert!(mpp.contains("\"working_windows\""));
    assert!(!mpp.contains("settings.holidays.len()"));
}

#[test]
fn frontend_save_copy_notice_and_capability_gating_are_wired() {
    let html = read("botui/ui/suite/project/project.html");
    let frontend = read("botui/ui/suite/project/project-import.js");
    let mobile = read("botui/ui/suite/project/project-mobile.js");

    assert!(html.contains("id=\"project-export-notice\""));
    assert!(html.contains("id=\"project-export-mpp-menu-btn\""));
    assert!(html.contains("hidden disabled"));
    assert!(html.contains("data-i18n=\"project-export-mpp-action\""));
    assert!(mobile.contains("project-export-mpp-menu-btn"));
    assert!(mobile.contains("window.exportProject(\"mpp\")"));
    assert!(mobile.contains("refreshProjectExportMppAction"));

    assert!(frontend.contains("function refreshProjectExportMppAction"));
    assert!(frontend.contains("mpp.write === true && mpp.write_verified === true"));
    assert!(frontend.contains("format=capabilities"));
    assert!(frontend.contains("format=mpp-preflight"));
    assert!(frontend.contains("save_mode=copy"));
    assert!(frontend.contains("project-export-mpp-unavailable"));
    assert!(frontend.contains("project-export-overwrite-refused"));
    assert!(frontend.contains("project-export-save-copy-anyway"));
    assert!(frontend.contains("project-export-unsupported-fields"));
    assert!(frontend.contains("project-export-xml-action"));
    assert!(frontend.contains("destructive_overwrite_refused"));
    assert!(frontend.contains("projectExportTaskLabel"));
    assert!(!frontend.contains("fmt === 'mpp' ? 'xml' : fmt"));
}

#[test]
fn new_save_copy_strings_exist_in_every_locale_and_docs_cover_hosts() {
    for locale in [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ] {
        let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        for key in [
            "project-export-mpp-action",
            "project-export-save-copy-anyway",
            "project-export-overwrite-refused",
            "project-export-mpp-unavailable",
            "project-export-xml-action",
            "project-export-unsupported-fields",
        ] {
            assert!(
                catalog.contains(&format!("{key} =")),
                "{locale} missing {key}"
            );
        }
    }

    let project_doc = read("botbook/src/07-user-interface/apps/project.md");
    assert!(project_doc.contains("format=capabilities"));
    assert!(project_doc.contains("format=mpp-preflight"));
    assert!(project_doc.contains("mpp-legacy-xml"));
    assert!(project_doc.contains("Windows"));
    assert!(project_doc.contains("Linux"));
    assert!(project_doc.contains("macOS"));
    assert!(project_doc.contains("save a copy"));
    assert!(project_doc.contains("round trip"));
    let limitations = read("botbook/src/14-office/current-limitations.md");
    assert!(limitations.contains("unsupported_format"));
    assert!(limitations.contains("Windows, Linux and macOS"));
}
