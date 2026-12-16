use super::forms_controls::{control_create, Control, ControlOptions};
use super::merge_dialog_model::MergeDialog;
use super::support::{locale_catalog, require_match, require_text, suite, LOCALES};

fn fields() -> Vec<Control> {
    vec![
        control_create(
            Some("text"),
            ControlOptions {
                id: Some("f-name".to_string()),
                label: Some("Name".to_string()),
                ..ControlOptions::default()
            },
        ),
        control_create(
            Some("text"),
            ControlOptions {
                id: Some("f-note".to_string()),
                label: Some("Note".to_string()),
                ..ControlOptions::default()
            },
        ),
    ]
}

#[test]
fn paste_and_load_previews_maps_and_navigates() {
    let mut model = MergeDialog::open(fields());
    assert_eq!(model.upload_type, "file");
    assert!(model.upload_accept.contains("csv"));
    assert!(model.source_mounted && model.load_mounted);
    model.source = "Name\nAna\nJoão\n".to_string();
    assert!(model.load());
    assert_eq!(model.status, "2 records loaded");
    assert_eq!(model.bar, "Record 1 of 2");
    assert_eq!(model.record_text, "Name: Ana\nNote: ");
    assert_eq!(model.map_columns.len(), 1);
    assert_eq!(model.map_columns[0], "Name");
    assert_eq!(model.mapping.get("Name").map(String::as_str), Some("f-name"));
    model.next();
    assert_eq!(model.bar, "Record 2 of 2");
    assert_eq!(model.record_text, "Name: João\nNote: ");
    model.prev();
    assert_eq!(model.record_text, "Name: Ana\nNote: ");
    model.run();
    assert_eq!(
        model.result,
        "Name: Ana\nNote: \n\nName: João\nNote: "
    );
    assert_eq!(model.status, "Combined document preview");
}

#[test]
fn upload_parses_utf8_quoted_csv_and_resets_second_load() {
    let csv = "\u{feff}Name,Note\r\nAna,\"hello, world\"\r\nJoão,\"line 1\nline 2\"\r\n";
    let mut model = MergeDialog::open(fields());
    model.upload(Some(csv));
    assert_eq!(model.source, csv);
    assert_eq!(model.status, "2 records loaded");
    assert_eq!(model.bar, "Record 1 of 2");
    assert_eq!(model.record_text, "Name: Ana\nNote: hello, world");
    model.next();
    assert_eq!(
        model.record_text,
        "Name: João\nNote: line 1\nline 2"
    );
    model.run();
    let first = model.result.find("Name: Ana");
    let second = model.result.find("Name: João");
    match (first, second) {
        (Some(first_at), Some(second_at)) => assert!(second_at > first_at),
        _ => assert!(false, "merge keeps both records in source order"),
    }
    model.upload(Some("Name\nMia\n"));
    assert_eq!(model.record_index, 0);
    assert_eq!(model.bar, "Record 1 of 1");
    assert!(model.record_text.starts_with("Name: Mia"));
    assert_eq!(model.result, "");
    assert_eq!(model.merged, "");
    assert_eq!(model.status, "1 records loaded");
}

#[test]
fn invalid_and_header_only_csv_fail_visibly_without_stale_output() {
    let mut model = MergeDialog::open(fields());
    model.source = "Name\nAna\n".to_string();
    assert!(model.load());
    model.run();
    assert!(model.result.contains("Name: Ana"));
    for bad in ["", "Name,\nAna,João\n", "Name,name\nAna,João\n"] {
        model.source = bad.to_string();
        assert!(!model.load());
        assert_eq!(
            model.status,
            "Could not read this CSV. Check the header row."
        );
        assert_eq!(model.bar, "");
        assert_eq!(model.record_text, "");
        assert_eq!(model.result, "");
        assert!(model.map_columns.is_empty());
    }
    model.source = "Name\n".to_string();
    assert!(model.load());
    assert_eq!(model.status, "0 records loaded");
    assert_eq!(model.bar, "No data rows to merge");
    model.run();
    assert_eq!(model.status, "No data rows to merge");
}

#[test]
fn file_read_failure_is_announced_through_status_region() {
    let mut model = MergeDialog::open(fields());
    model.source = "Name\nAna\n".to_string();
    assert!(model.load());
    assert_eq!(model.status, "1 records loaded");
    model.upload(None);
    assert_eq!(
        model.status,
        "Could not read the file. Paste the CSV text instead."
    );
    assert_eq!(model.bar, "");
    assert_eq!(model.record_text, "");
    assert_eq!(model.result, "");
    assert_eq!(model.source, "Name\nAna\n");
}

#[test]
fn close_and_reopen_keeps_one_load_listener_and_one_merge_result() {
    let mut model = MergeDialog::open(fields());
    assert_eq!(model.load_listeners, 1);
    model.source = "Name\nAna\n".to_string();
    assert!(model.load());
    assert_eq!(model.status, "1 records loaded");
    let first_button = model.button_id;
    model.close();
    assert_eq!(model.backdrop_count, 0);
    let keydown_after_close = model.keydown_count;
    model.reopen();
    assert_ne!(model.button_id, first_button);
    assert_eq!(model.backdrop_count, 1);
    assert_eq!(model.keydown_count, keydown_after_close + 1);
    model.source = "Name\nJoão\n".to_string();
    assert!(model.load());
    assert!(model.load());
    assert_eq!(model.load_listeners, 1);
    assert_eq!(model.status, "1 records loaded");
    assert_eq!(model.bar, "Record 1 of 1");
    model.run();
    model.run();
    assert_eq!(model.result, "Name: João\nNote: ");
    assert_eq!(model.result.matches("Name:").count(), 1);
}

#[test]
fn static_load_button_never_replaces_load_source_handler() {
    let src = suite("docs/modules/64_forms_dialog_merge.js");
    require_text(&src, "var loadButton = D.button", "button has its own binding");
    require_text(
        &src,
        "loadButton.addEventListener(\"click\", loadSource)",
        "button wired to function",
    );
    assert!(!src.contains("var load = D.button"));
    require_text(&src, "function loadSource()", "loader function exists");
    require_text(&src, "loadSource();", "upload invokes same loader");
    require_text(
        &src,
        "upload.setAttribute(\"type\", \"file\")",
        "real file input mounted",
    );
    require_text(
        &src,
        "upload.setAttribute(\"accept\", \".csv,text/csv,text/plain\")",
        "file input accepts CSV",
    );
}

#[test]
fn merge_status_messages_exist_in_all_ten_locale_catalogs() {
    let keys = [
        "docs-forms-merge-load",
        "docs-forms-merge-count",
        "docs-forms-merge-invalid",
        "docs-forms-merge-read-error",
        "docs-forms-merge-no-data",
        "docs-forms-merge-record",
    ];
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "docs-forms.ftl");
        assert!(!catalog.is_empty(), "{locale} catalog exists");
        for key in keys {
            require_match(
                &catalog,
                &format!("(?m)^{key} = "),
                &format!("{locale} catalog must define {key}"),
            );
        }
    }
}
