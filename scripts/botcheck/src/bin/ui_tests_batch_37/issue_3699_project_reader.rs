use super::project_import::{ImportFile, ImportMode, ProjectImportApp};
use super::support::{
    matches, package_test_script, read, regex, require_absent, require_locale_keys, require_match,
    require_text, slice_between, suite,
};

#[test]
fn mpp_reader_client_picker_upload_legacy_and_protected_flows() {
    let mut app = ProjectImportApp::new();

    app.trigger_import_picker(None);
    assert_eq!(app.input.accept, ".xml,.csv,.json");
    assert_eq!(app.input.data_allow_mpp, None);
    app.input.files = vec![ImportFile::mpp()];
    app.handle_import_file();
    assert_eq!(app.fetch_calls.len(), 0, "no upload from the default picker");
    assert!(app.notice.visible(), "the inline notice is visible");
    require_match(
        &app.notice.text,
        r"Microsoft Project \(\.mpp\)",
        "default refusal names mpp",
    );
    require_match(
        &app.notice.text,
        r"File > Save As > XML",
        "default refusal names XML route",
    );
    assert_eq!(app.input.value, "", "the input is reset");

    app.picker_clicks = 0;
    app.trigger_mpp_import_picker();
    assert_eq!(app.input.accept, ".mpp");
    assert_eq!(app.input.data_allow_mpp.as_deref(), Some("1"));
    assert_eq!(app.picker_clicks, 1, "the picker opened once");

    app.mode = ImportMode::MppOk;
    app.fetch_calls.clear();
    app.select_calls.clear();
    app.list_calls = 0;
    app.input.files = vec![ImportFile::mpp()];
    app.handle_import_file();
    assert_eq!(app.fetch_calls.len(), 1, "one upload");
    assert_eq!(app.fetch_calls[0].url, "/api/projects/import");
    assert_eq!(
        app.fetch_calls[0].form_entry_name.as_deref(),
        Some("file"),
        "the upload is multipart form data"
    );
    assert_eq!(app.select_calls[0], "p-mpp", "the imported project is selected");
    assert_eq!(app.list_calls, 1, "the list reloads on success");
    assert!(!app.notice.visible(), "the notice is cleared");
    assert_eq!(app.input.value, "", "the input is reset");

    app.trigger_mpp_import_picker();
    app.mode = ImportMode::Legacy;
    app.fetch_calls.clear();
    app.select_calls.clear();
    app.list_calls = 0;
    app.input.files = vec![ImportFile::mpp()];
    app.handle_import_file();
    assert_eq!(app.fetch_calls.len(), 1, "the file reached the server");
    require_match(
        &app.notice.text,
        r"MPP12 \(Project 2007\)",
        "legacy generation names itself",
    );
    require_match(&app.notice.text, r"File > Save As > XML", "legacy refusal names XML");
    require_match(&app.notice.text, r"No project was created", "legacy refusal states no project");
    assert_eq!(app.current_project_id, "p-valid");
    assert_eq!(app.current_tasks.len(), 1);
    assert_eq!(app.list_calls, 0, "the list was not reloaded");
    assert!(app.select_calls.is_empty(), "the selection did not move");
    assert_eq!(app.input.value, "", "the input was reset for retry");

    app.trigger_mpp_import_picker();
    app.mode = ImportMode::Protected;
    app.input.files = vec![ImportFile::mpp()];
    app.handle_import_file();
    require_match(
        &app.notice.text,
        r"password protected",
        "protected plan is explained",
    );
    require_match(&app.notice.text, r"No project was created", "protected states no project");
    assert_eq!(app.current_project_id, "p-valid");
    assert!(app.select_calls.is_empty());
}

#[test]
fn mpp_reader_dependency_and_importer_source_contracts() {
    let cargo = read("botserver/crates/botproject/Cargo.toml");
    let workspace_cargo = read("Cargo.toml");
    let lock = read("Cargo.lock");
    let importer = read("botserver/crates/botproject/src/import/import_ms_project_mpp.rs");
    let plan = read("botserver/crates/botproject/src/import/mpp_plan.rs");
    let dispatch = read("botserver/crates/botproject/src/import/import.rs");

    require_match(
        &workspace_cargo,
        r#"alterion-mpp-parser\s*=\s*"0\.1\.1""#,
        "the workspace declares the reader",
    );
    require_match(
        &cargo,
        r"alterion-mpp-parser\s*=\s*\{\s*workspace\s*=\s*true\s*\}",
        "botproject consumes the workspace dependency",
    );
    require_match(&lock, r#"name = "alterion-mpp-parser""#, "Cargo.lock pins the reader");
    require_match(
        &lock,
        r#"checksum = "040109c4fed35c6d8e7cb8cb4160933fa2927b8f21631266853cd2377a67adfe""#,
        "the lock checksum matches the published crate",
    );
    require_text(&lock, "\"cfb 0.14.0\"", "the reader uses the already-locked CFB crate");

    require_match(&importer, r"alterion_mpp_parser::read_from", "the decoder is invoked");
    assert!(
        matches(&importer, r"CFB_SIGNATURE") && matches(&importer, r"0xD0, 0xCF, 0x11, 0xE0"),
        "the OLE/CFB signature is validated"
    );
    assert!(
        matches(&importer, r"CFB_HEADER_BYTES")
            && matches(&importer, r"bytes\.len\(\) < CFB_HEADER_BYTES"),
        "a truncated container is refused"
    );
    require_match(&importer, r"UnsupportedGeneration \{ found \}", "legacy generations are named");
    require_text(&importer, "PasswordProtected", "password protection is handled");
    require_text(
        &importer,
        "mpp_plan::plan_to_import_result",
        "decoded data is normalized",
    );
    require_match(
        &dispatch,
        r"ImportFormat::MsProjectMpp => self\.import_ms_project_mpp",
        "the MPP format still dispatches to this importer",
    );

    let body = slice_between(&importer, "fn import_ms_project_mpp", "fn import_json");
    assert!(!body.is_empty(), "the importer function is present");
    require_absent(body, r"\bProject\s*\{", "no Project literal in the guard function");
    require_absent(body, r"import_data", "the importer never persists");
    require_match(
        body,
        r"Err\(MPP_UNSUPPORTED_MESSAGE\.to_string\(\)\)",
        "an unreadable file is refused",
    );

    require_match(
        &plan,
        r#"MPP_SUPPORTED_VERSIONS: &str = "MPP14 \(Microsoft Project 2010 and later\)""#,
        "the supported generation is explicit",
    );
    require_match(&importer, r"MPP12|MPP9|MPP8|UnsupportedGeneration", "older generations are recognised by the decoder path");
    require_text(&plan, "File > Save As > XML", "the refusal names the XML route");
    require_text(&plan, "No project was created", "the refusal states no project was created");
    assert!(
        matches(&plan, r"hours_per_day") && matches(&plan, r"minutes_per_day"),
        "the project's working hours are carried over"
    );
}

#[test]
fn mpp_reader_mapping_warnings_limits_and_panic_free_contracts() {
    let plan = read("botserver/crates/botproject/src/import/mpp_plan.rs");
    let support_matrix = read("botserver/crates/botproject/src/import/mpp_support.rs");
    let importer = read("botserver/crates/botproject/src/import/import_ms_project_mpp.rs");
    let html = suite("project/project.html");
    let frontend = suite("project/project-import.js");

    assert!(
        matches(&plan, r"task_uid_map") && matches(&plan, r"resource_uid_map"),
        "UID maps are kept for tasks and resources"
    );
    require_match(&plan, r"predecessor_id: \*predecessor_id", "the edge points at the UID's task");
    require_match(&plan, r"lag_working_ticks: Some\(ticks\)", "exact lag keeps source ticks");
    assert!(
        matches(&plan, r"DependencyType::StartToStart")
            && matches(&plan, r"DependencyType::FinishToFinish")
            && matches(&plan, r"DependencyType::StartToFinish"),
        "all four dependency kinds are mapped"
    );
    require_text(&plan, "booking.units", "allocation units are mapped");
    assert!(
        matches(&plan, r"is_milestone") && matches(&plan, r"is_summary"),
        "milestone and summary rows survive"
    );

    require_text(&plan, "MPP_UNSUPPORTED_FIELDS", "unsupported constructs are disclosed");
    require_text(&plan, "MPP_LOSSY_FIELDS", "lossy scalar fields are disclosed");
    require_text(&plan, "MPP_PREDECESSOR_MISSING", "a missing predecessor is named");
    require_text(&plan, "MPP_ASSIGNMENT_REF_MISSING", "a missing assignment row is named");
    assert!(
        matches(&plan, r"MPP_TASK_NO_NAME") && matches(&plan, r"MPP_TASK_NO_START"),
        "unnamed/undated rows are skipped by UID"
    );
    require_text(&plan, "options.owner_id", "the owner is the authenticated caller, not the file");

    require_text(&plan, "limits::enforce_counts", "tasks/resources/assignments/warnings are bounded");
    require_text(&plan, "MAX_IMPORT_WARNINGS", "the warning cap is applied");

    let production = plan.split("#[cfg(test)]").next().unwrap_or("");
    require_absent(production, r"\.unwrap\(\)", "no unwrap in production code");
    require_absent(production, r"\.expect\(", "no expect in production code");
    require_absent(production, r"panic!|todo!|unimplemented!", "no panic macros");

    require_text(&html, "id=\"project-import-mpp-menu-btn\"", "the menu entry exists");
    require_text(
        &html,
        "data-i18n=\"project-import-mpp-action\"",
        "the entry is localized",
    );
    require_text(
        &html,
        "data-i18n-title=\"project-import-mpp-help\"",
        "the supported versions are named in help",
    );
    require_match(&html, r#"accept="\.xml,\.csv,\.json""#, "the default picker still excludes .mpp");
    require_text(
        &frontend,
        "function triggerMppImportPicker()",
        "the dedicated picker function exists",
    );
    require_text(&frontend, "data-allow-mpp", "the upload path is gated by the explicit entry");
    require_text(&frontend, "projectImportMppVersion", "a server-reported generation is shown");

    require_text(&support_matrix, "MPP_SUPPORT_MATRIX", "the importer has a version matrix");
    let status_count = regex(r#"status: "unsupported""#)
        .find_iter(&support_matrix)
        .count();
    assert_eq!(
        status_count, 6,
        "older and unverified MPP generations remain explicitly unsupported"
    );
    assert!(
        matches(&support_matrix, r#"id: "MPP14""#)
            && matches(&support_matrix, r#"status: "supported""#),
        "MPP14 is the tested readable generation"
    );
    assert!(
        !matches(&support_matrix, r#"write: true"#),
        "the reader does not advertise native write support"
    );
    require_text(
        &support_matrix,
        "Save as Project XML",
        "the safe alternative is recorded",
    );
    assert!(
        matches(&importer, r"MPP_SUPPORT_MATRIX") || matches(&importer, r"mpp_support"),
        "the importer module is adjacent to the matrix"
    );

    require_locale_keys(
        "ui-apps-runtime.ftl",
        &[
            "project-import-mpp-action",
            "project-import-mpp-help",
            "project-import-mpp-version-unsupported",
            "project-import-mpp-password",
        ],
    );
    assert!(
        package_test_script().contains("issue_3699_project_mpp_reader_offline.js"),
        "npm test runs the #3699 contract"
    );
}
