//! Offline Rust botcheck contract for #4267: the native Microsoft Project
//! (.mpp) reader is compiled, wired through the real upload handler and
//! release-gated in CI while every unreadable input stays a named refusal.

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

fn slice_between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let begin = source
        .find(start)
        .unwrap_or_else(|| panic!("missing function start {start}"));
    let rest = &source[begin..];
    let finish = rest
        .find(end)
        .unwrap_or_else(|| panic!("missing function end {end}"));
    &rest[..finish]
}

#[test]
fn the_five_reader_release_checks_are_enforced() {
    let workspace = read("Cargo.toml");
    let manifest = read("botserver/crates/botproject/Cargo.toml");
    let lock = read("Cargo.lock");
    let dispatch = read("botserver/crates/botproject/src/import/import.rs");
    let import_mod = read("botserver/crates/botproject/src/import/mod.rs");
    let importer = read("botserver/crates/botproject/src/import/import_ms_project_mpp.rs");
    let plan = read("botserver/crates/botproject/src/import/mpp_plan.rs");
    let matrix = read("botserver/crates/botproject/src/import/mpp_support.rs");
    let html = read("botui/ui/suite/project/project.html");
    let frontend = read("botui/ui/suite/project/project-import.js");
    let port = read("scripts/botcheck/tests/regressions/business/batch_37/folder_root.rs");

    // 1. A license-compatible local decoder is declared and locked.
    assert!(workspace.contains(r#"alterion-mpp-parser = { path = "3rdparty/alterion-mpp-parser" }"#));
    assert!(manifest.contains("alterion-mpp-parser = { workspace = true }"));
    assert!(lock.contains("name = \"alterion-mpp-parser\""));
    assert!(lock.contains("version = \"0.2.0\""));
    assert!(lock.contains("\"cfb 0.14.0\""));

    // 2. The importer validates the container and calls the real decoder.
    assert!(import_mod.contains("mod mpp_plan;"));
    assert!(dispatch.contains("ImportFormat::MsProjectMpp => self.import_ms_project_mpp"));
    assert!(importer.contains("alterion_mpp_parser::read_from"));
    assert!(importer.contains("CFB_SIGNATURE"));
    assert!(importer.contains("0xD0, 0xCF, 0x11, 0xE0"));
    assert!(importer.contains("CFB_HEADER_BYTES"));
    assert!(importer.contains("bytes.len() < CFB_HEADER_BYTES"));
    assert!(importer.contains("UnsupportedGeneration { found }"));
    assert!(importer.contains("PasswordProtected"));
    assert!(importer.contains("mpp_plan::plan_to_import_result"));
    assert!(importer.contains("Err(MPP_UNSUPPORTED_MESSAGE.to_string())"));

    let body = slice_between(&importer, "fn import_ms_project_mpp", "fn import_json");
    assert!(!body.contains("Project {"), "no project before decode");
    assert!(!body.contains("import_data"), "importer never persists");

    // 3. The supported-version matrix names MPP14 read-only support.
    assert!(plan.contains(
        "MPP_SUPPORTED_VERSIONS: &str = \"MPP14 (Microsoft Project 2010 and later)\""
    ));
    assert!(matrix.contains("MPP_SUPPORT_MATRIX"));
    assert_eq!(matrix.matches("status: \"unsupported\"").count(), 6);
    assert!(matrix.contains("id: \"MPP14\""));
    assert!(matrix.contains("status: \"supported\""));
    assert!(matrix.contains("write: false"));
    assert!(matrix.contains("Save as Project XML"));
    assert!(importer.contains("MPP_SUPPORT_MATRIX"));

    // 4. The desktop and mobile entry points are discoverable and localized.
    assert!(html.contains("id=\"project-import-mpp-menu-btn\""));
    assert!(html.contains("id=\"project-import-mpp-btn\""));
    assert!(html.contains("data-i18n=\"project-import-mpp-action\""));
    assert!(html.contains("data-i18n-title=\"project-import-mpp-help\""));
    assert!(html.contains("accept=\".xml,.csv,.json\""));
    assert!(!html.contains("accept=\".xml,.csv,.json,.mpp\""));
    assert!(frontend.contains("function triggerMppImportPicker()"));
    assert!(frontend.contains("data-allow-mpp"));
    assert!(frontend.contains("projectImportMppVersion"));

    // 5. Both the refusal guard and the reader contract are ported to Rust.
    assert!(port.contains("issue_3698_project_guard"));
    assert!(port.contains("issue_3699_project_reader"));
}

#[test]
fn the_reader_is_wired_through_handler_normalization_and_limits() {
    let handler = read("botserver/crates/botproject/src/handlers/get_timeline.rs");
    let policy = read("botserver/crates/botsecurity-core/src/upload_policy.rs");
    let helpers = read("botserver/crates/botsecurity-core/src/upload_policy_helpers.rs");
    let tables = read("botserver/crates/botsecurity-core/src/upload_tables.rs");
    let plan = read("botserver/crates/botproject/src/import/mpp_plan.rs");
    let importer = read("botserver/crates/botproject/src/import/import_ms_project_mpp.rs");

    assert!(handler.contains("UploadClass::ProjectImport"));
    assert!(handler.contains("upload_policy::validate_upload("));
    assert!(handler.contains("Some(\"mpp\") | Some(\"ms_project_mpp\") => ImportFormat::MsProjectMpp"));
    assert!(handler.contains(".import(&bytes[..], options)"));
    let limit_at = handler
        .find("crate::import::enforce_import_limits(&result)")
        .unwrap_or_else(|| panic!("handler must enforce import limits"));
    let commit_at = handler
        .find("import_data_durable_with_source(result")
        .unwrap_or_else(|| panic!("handler must persist only after limits"));
    assert!(limit_at < commit_at, "limits run before storage");
    assert!(
        handler.contains("RetainedSourceInput {"),
        "handler must bind retained original source bytes to the stored project"
    );

    assert!(policy.contains("extensions: &[\"xml\", \"mpp\", \"csv\", \"json\"]"));
    assert!(helpers.contains("\"application/vnd.ms-project\""));
    assert!(tables.contains("\"mpp\" => \"application/vnd.ms-project\""));
    assert!(plan.contains("limits::enforce_counts"));
    assert!(plan.contains("MAX_IMPORT_WARNINGS"));
    assert!(plan.contains("task_uid_map"));
    assert!(plan.contains("resource_uid_map"));
    assert!(plan.contains("predecessor_id: *predecessor_id"));
    assert!(plan.contains("lag_working_ticks: Some(ticks)"));
    assert!(plan.contains("booking.units"));
    assert!(plan.contains("is_milestone") && plan.contains("is_summary"));
    assert!(plan.contains("options.owner_id"));
    assert!(read("botserver/crates/botproject/src/import/mpp_plan_tests.rs")
        .contains("uids_carry_relationships_and_hierarchy_independent_of_row_numbers"));
    assert!(importer.contains("a_damaged_compound_container_is_refused_without_a_project"));
}

#[test]
fn both_mpp_suites_are_normal_ci_release_blockers() {
    let ci = read(".github/workflows/ci.yml");
    let package_path = root().join("botui/package.json");
    let scheduled = read("scripts/botcheck/offline-inventory/00_scheduled.tsv");
    let pending = read("scripts/botcheck/offline-inventory/01_pending.tsv");
    let guard = "botui/ui/suite/tests/issue_3698_project_mpp_guard_offline.js";
    let reader = "botui/ui/suite/tests/issue_3699_project_mpp_reader_offline.js";

    // The migration folds the old numbered UI test binaries into the normal
    // `business` integration suite. Keep this a CI blocker check without
    // relying on the removed `ui-tests-batch-*.rs` target naming.
    assert!(ci.contains("--test business") && ci.contains("cargo test"));
    assert!(!package_path.exists(), "botui/package.json is retired");
    assert!(!scheduled.contains(guard));
    assert!(!scheduled.contains(reader));
    assert!(!pending.contains(guard));
    assert!(!pending.contains(reader));
    assert!(root()
        .join("scripts/botcheck/tests/regressions/business/batch_37/issue_3698_project_guard.rs")
        .is_file());
    assert!(root()
        .join("scripts/botcheck/tests/regressions/business/batch_37/issue_3699_project_reader.rs")
        .is_file());
}

#[test]
fn unreadable_inputs_stay_named_refusals_and_mapping_is_disclosed() {
    let importer = read("botserver/crates/botproject/src/import/import_ms_project_mpp.rs");
    let plan = read("botserver/crates/botproject/src/import/mpp_plan.rs");
    let production = plan.split("#[cfg(test)]").next().unwrap_or("");

    for (message, recovery) in [
        ("MPP_UNSUPPORTED_MESSAGE", "File > Save As > XML"),
        ("MPP_PASSWORD_MESSAGE", "save it as XML"),
        ("MPP_NOT_COMPOUND_MESSAGE", "File > Save As > XML"),
        ("MPP_TRUNCATED_MESSAGE", "File > Save As > XML"),
        ("MPP_PARSE_FAILED_MESSAGE", "File > Save As > XML"),
    ] {
        let line = importer
            .lines()
            .find(|line| line.contains(message))
            .unwrap_or_else(|| panic!("missing {message}"));
        assert!(line.contains("No project was created"), "{message}");
        assert!(line.contains(recovery), "{message}");
    }
    assert!(importer.contains("Err(MppError::Malformed(_)) | Err(MppError::MissingStream(_))"));

    for code in [
        "MPP_UNSUPPORTED_FIELDS",
        "MPP_LOSSY_FIELDS",
        "MPP_PREDECESSOR_MISSING",
        "MPP_ASSIGNMENT_REF_MISSING",
        "MPP_TASK_NO_NAME",
        "MPP_TASK_NO_START",
    ] {
        assert!(plan.contains(code), "missing {code}");
    }
    assert!(production.contains("File > Save As > XML"));
    assert!(production.contains("no project was created"));
    assert!(!production.contains(".unwrap()"));
    assert!(!production.contains(".expect("));
    assert!(!production.contains("panic!"));
    assert!(!production.contains("todo!"));
    assert!(!production.contains("unimplemented!"));
}

#[test]
fn every_locale_ships_the_mpp_import_and_recovery_labels() {
    for locale in [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ] {
        let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        for key in [
            "project-import-mpp-action",
            "project-import-mpp-help",
            "project-import-mpp-unsupported",
            "project-import-mpp-version-unsupported",
            "project-import-mpp-password",
            "project-import-choose-xml",
            "project-import-preview-new-title",
            "project-import-preview-dates",
            "project-import-preview-counts",
            "project-import-preview-create",
            "project-import-preview-hierarchy-detail",
            "project-import-preview-milestone-detail",
            "project-import-preview-unsupported",
        ] {
            let has_value = catalog.lines().any(|line| {
                line.strip_prefix(key)
                    .and_then(|rest| rest.trim_start().strip_prefix('='))
                    .is_some_and(|value| !value.trim().is_empty())
            });
            assert!(has_value, "{locale} missing {key}");
        }
    }
}

#[test]
fn mpp14_fixtures_license_matrix_preview_drive_and_integration_are_present() {
    let fixture_dir = root().join("botserver/crates/botproject/tests/fixtures/mpp");
    for name in [
        "mpp14-nested.mpp",
        "mpp14-nested.reference.xml",
        "manifest.json",
        "legacy-mpp12.mpp",
        "protected-mpp14.mpp",
        "malformed-mpp14.mpp",
        "truncated-mpp14.mpp",
        "not-compound.mpp",
        "renamed-xml-mpp.mpp",
    ] {
        assert!(fixture_dir.join(name).is_file(), "missing fixture {name}");
    }
    let mpp = fs::read(fixture_dir.join("mpp14-nested.mpp")).expect("fixture bytes");
    assert_eq!(&mpp[..8], &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);

    let manifest = read("botserver/crates/botproject/tests/fixtures/mpp/manifest.json");
    assert!(manifest.contains("\"authoring_matrix\""));
    assert!(manifest.contains("synthetic-unverified-provenance"));
    assert!(manifest.contains("mpp14-desktop-delivery.mpp"));
    assert!(manifest.contains("EvotecIT/OfficeIMO"));
    assert!(manifest.contains("mpp14-nested.reference.xml"));
    let notices = read("botserver/crates/botproject/THIRD-PARTY-NOTICES.md");
    assert!(notices.contains("alterion-mpp-parser"));
    assert!(notices.contains("Apache-2.0"));
    assert!(notices.contains("bbcd93fab4ab9ac959884cd39735ecfdb1fa7914"));
    let support = read("botserver/crates/botproject/src/import/mpp_support.rs");
    assert!(support.contains("MPP_AUTHORING_BUILD_MATRIX"));
    assert!(support.contains("tests/fixtures/mpp/mpp14-nested.mpp"));

    let integration = read("botserver/crates/botproject/tests/mpp_reader_integration.rs");
    for needle in [
        "include_bytes!(\"fixtures/mpp/mpp14-nested.mpp\")",
        "include_str!(\"fixtures/mpp/mpp14-nested.reference.xml\")",
        "export_snapshot_json",
        "load_snapshot_json",
        "preview_import(None,",
        "enforce_import_limits",
        "task_uid_by_id",
    ] {
        assert!(integration.contains(needle), "integration test missing {needle}");
    }
    let ci = read(".github/workflows/ci.yml");
    assert!(ci.contains("mpp_reader_integration"));
    assert!(ci.contains("project-mpp-reader-4267-test-log"));

    let types = read("botserver/crates/botproject/src/revision/types.rs");
    for needle in [
        "pub project_start_date",
        "pub project_finish_date",
        "pub project_name",
        "pub task_count",
        "pub resource_count",
        "pub assignment_count",
        "pub calendar_count",
        "pub parent_source_uid",
        "pub outline_level",
        "pub is_milestone",
    ] {
        assert!(types.contains(needle), "preview types missing {needle}");
    }
    let handler = read("botserver/crates/botproject/src/handlers/get_timeline.rs");
    assert!(handler.contains("pub(crate) async fn import_project_upload_durable"));
    assert!(root()
        .join("botserver/crates/botproject/src/handlers/get_timeline_mpp_tests.rs")
        .is_file());

    let revision = read("botui/ui/suite/project/project-import-revision.js");
    assert!(revision.contains("\"new\""));
    assert!(revision.contains("project-import-revision-create"));
    assert!(revision.contains("confirmNewImport"));
    assert!(revision.contains("project-import-preview-dates"));
    assert!(revision.contains("preview.warnings"));
    let drive_api = read("botui/ui/suite/drive/modules/02_api.js");
    assert!(drive_api.contains("app === \"project\""));
    let drive_open = read("botserver/crates/botdrive/src/drive_handlers/open_file.rs");
    assert!(drive_open.contains("\"mpp\""));
    assert!(drive_open.contains("/suite/project/project.html?drive_bucket"));
    assert!(drive_open.contains("project"));
    let capability = read("botui/ui/suite/js/project-mpp-capability.js");
    assert!(capability.contains("canOpen"));
    let drive_page = read("botui/ui/suite/drive/modules/98_actions_extra.js");
    assert!(drive_page.contains("openMicrosoftProjectFromDrive"));
    let project_html = read("botui/ui/suite/project/project.html");
    assert!(project_html.contains("project-mpp-capability.js"));
    assert!(project_html.contains("project-drive-import.js"));
}
