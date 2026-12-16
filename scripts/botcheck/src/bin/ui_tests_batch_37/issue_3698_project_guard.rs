use super::project_import::{ImportFile, ImportMode, ProjectImportApp};
use super::support::{
    package_test_script, read, require_absent, require_locale_keys, require_match, require_text,
    slice_between, suite,
};

#[test]
fn mpp_guard_refuses_binary_mpp_inline_and_imports_xml() {
    let mut app = ProjectImportApp::new();
    app.input.files = vec![ImportFile::mpp()];

    assert_eq!(app.current_project_id, "p-valid");
    assert_eq!(app.current_project_data_name, "Alpha");
    assert_eq!(app.current_tasks.len(), 1);

    app.handle_import_file();
    assert_eq!(app.fetch_calls.len(), 0, "no /api/projects/import request");
    assert_eq!(app.list_calls, 0, "the project list was not reloaded");
    assert!(app.select_calls.is_empty(), "no project was selected");
    assert!(app.modal_alerts.is_empty(), "no blocking alert");
    assert_eq!(app.input.value, "", "the file input was reset for retry");

    assert!(app.notice.visible(), "the inline notice is visible");
    assert_eq!(app.notice.role.as_deref(), Some("alert"));
    assert_eq!(app.notice.tone.as_deref(), Some("error"));
    let text = app.notice.text.clone();
    require_match(&text, r"Microsoft Project \(\.mpp\)", "notice names mpp");
    require_match(&text, r"File > Save As > XML", "notice names XML alternative");
    require_match(&text, r"No project was created", "notice states no project created");
    assert!(!text.contains("boom"), "no raw technical detail");
    assert_eq!(
        app.button_label("xml").as_deref(),
        Some("Choose XML"),
        "Choose XML is offered"
    );
    assert_eq!(
        app.button_label("cancel").as_deref(),
        Some("Cancel"),
        "Cancel is offered"
    );

    assert_eq!(app.current_project_id, "p-valid");
    assert_eq!(app.current_project_data_name, "Alpha");
    assert_eq!(app.current_tasks.len(), 1);
    assert_eq!(app.current_tasks[0].id, "task-1");

    app.click_notice_action("xml");
    assert_eq!(app.input.accept, ".xml");
    assert_eq!(app.picker_clicks, 1, "the file picker was opened once");
    assert!(!app.notice.visible(), "the notice is dismissed");
    assert_eq!(app.fetch_calls.len(), 0, "still no upload");

    app.input.files = vec![ImportFile::mpp()];
    app.handle_import_file();
    app.click_notice_action("cancel");
    assert!(!app.notice.visible(), "the notice is dismissed");
    assert_eq!(app.current_project_id, "p-valid");
    assert_eq!(app.list_calls, 0);
    assert!(app.select_calls.is_empty());
    assert_eq!(app.input.value, "");

    app.input.files = vec![ImportFile::mpp()];
    app.handle_import_file();
    assert!(app.notice.visible(), "the explanation returns");
    assert_eq!(app.fetch_calls.len(), 0, "the retry is still refused client-side");
    assert_eq!(app.input.value, "", "the input is reset again");

    app.mode = ImportMode::Unsupported;
    app.fetch_calls.clear();
    app.input.files = vec![ImportFile::xml(4)];
    app.handle_import_file();
    assert_eq!(app.fetch_calls.len(), 1, "the XML-looking file reached the server");
    assert!(app.notice.visible(), "the same safe explanation is shown");
    require_match(
        &app.notice.text,
        r"File > Save As > XML",
        "server refusal names XML alternative",
    );
    assert_eq!(app.current_project_id, "p-valid");
    assert_eq!(app.list_calls, 0, "the list was not reloaded");
    assert!(app.select_calls.is_empty(), "the selection did not move");
    assert_eq!(app.input.value, "", "the input was reset");

    app.mode = ImportMode::XmlOk;
    app.fetch_calls.clear();
    app.input.files = vec![ImportFile::xml(12)];
    app.handle_import_file();
    assert_eq!(app.fetch_calls.len(), 1, "one upload");
    assert_eq!(app.fetch_calls[0].url, "/api/projects/import");
    assert_eq!(app.list_calls, 1, "the list reloads on success");
    assert_eq!(app.select_calls, vec!["p-imported".to_string()]);
    assert!(!app.notice.visible(), "the refusal notice is cleared");
    assert_eq!(app.input.value, "", "the input is reset");
}

#[test]
fn mpp_guard_source_contracts_and_locale_labels() {
    let html = suite("project/project.html");
    let rust = read("botserver/crates/botproject/src/import/import_ms_project_mpp.rs");
    require_match(&html, r#"accept="\.xml,\.csv,\.json""#, "accept excludes .mpp");
    require_absent(&html, r#"accept="[^"]*\.mpp"#, "no .mpp in default accept");
    require_text(
        &html,
        "id=\"project-import-mpp-menu-btn\"",
        "the dedicated .mpp entry exists",
    );
    require_text(
        &html,
        "data-i18n=\"project-import-mpp-action\"",
        "the .mpp entry is localized",
    );
    require_text(
        &html,
        "File > Save As > XML",
        "help names the older-version XML alternative",
    );
    require_text(&html, "id=\"project-import-notice\"", "the inline notice exists");

    let mpp = slice_between(&rust, "fn import_ms_project_mpp", "fn import_json");
    assert!(!mpp.is_empty(), "the .mpp importer function is present");
    require_absent(mpp, r"\bProject\s*\{", "no Project literal is constructed");
    require_absent(mpp, r"import_data", "the importer never persists");
    require_match(
        mpp,
        r"Err\(MPP_UNSUPPORTED_MESSAGE\.to_string\(\)\)",
        "returns an error",
    );
    require_text(&rust, "File > Save As > XML", "the error names the XML alternative");
    require_text(&rust, "No project was created", "the error states no project was created");

    require_locale_keys(
        "ui-apps-runtime.ftl",
        &[
            "project-import-mpp-unsupported",
            "project-import-choose-xml",
        ],
    );
    assert!(
        package_test_script().contains("issue_3698_project_mpp_guard_offline.js"),
        "npm test runs the #3698 contract"
    );
}
