use super::notepad_export_model::{
    NotepadExport, NotepadOptions, EXPORT_KEYS, MIDDLE, NOTE_TEXT, OTHER_NOTE,
};
use super::notepad_export_types::ARTICLE;
use super::support::{require_locale_key, require_text, suite};

#[test]
fn notepad_export_catalogs_and_sources_contract() {
    for key in EXPORT_KEYS {
        require_locale_key("botlib/locales/{locale}/notepad.ftl", key);
    }
    let export = suite("notepad/modules/26_export.js");
    for needle in [
        "function captureRange()",
        "function portableFilename(raw, scope, note)",
        "text/plain;charset=utf-8",
        "revokeObjectURL",
        "notepad-export-unsupported",
        "state.snapshot = {",
        "snapshot.excerpt",
    ] {
        require_text(&export, needle, "notepad export module contract");
    }
    let notepad = suite("notepad/notepad.js");
    for needle in [
        "GBModal.prompt",
        "notepad-name-exists",
        "GBNotepadExport.init",
        "ta.addEventListener(\"input\", persist);",
    ] {
        require_text(&notepad, needle, "notepad integration contract");
    }
}

#[test]
fn duplicate_note_name_is_rejected_without_replacing_text() {
    let mut original = NotepadExport::boot(NotepadOptions::default());
    let duplicate_before = original.ta_value.clone();
    let mut duplicate = NotepadExport::boot(NotepadOptions {
        prompt_name: Some(ARTICLE.to_string()),
        no_object_url: false,
    });
    let before_ta = duplicate.ta_value.clone();
    duplicate.create_note();
    assert_eq!(
        duplicate.ta_value, before_ta,
        "duplicate note creation preserves the active note text"
    );
    assert!(
        duplicate.save_status.contains("already exists"),
        "duplicate note creation reports the existing name"
    );
    assert_eq!(original.ta_value, duplicate_before);
}

#[test]
fn selected_excerpt_and_whole_note_export_exactly() {
    let mut env = NotepadExport::boot(NotepadOptions::default());
    assert_eq!(env.ta_value, NOTE_TEXT, "the live note loads into the editor");
    let start = match env.ta_value.find("Segunda") {
        Some(value) => value,
        None => {
            assert!(false, "fixture contains Segunda");
            return;
        }
    };
    let end = start + MIDDLE.len();
    env.sel_start = start;
    env.sel_end = end;
    env.scroll_top = 120;
    env.open_export();
    assert!(!env.panel_hidden, "Export opens the panel");
    assert!(
        env.entire_checked && !env.selection_disabled,
        "both scopes are offered when text is selected"
    );
    env.choose_scope("selection");
    assert_eq!(
        env.name_input, "turno-manha-selection.txt",
        "the selection gets a portable suggested filename"
    );
    assert!(
        env.summary.contains("Selected text")
            && env.summary.contains("turno-manha-selection.txt"),
        "the summary states the scope and filename"
    );
    env.download();
    assert_eq!(env.anchors.len(), 1, "one anchor downloads the selection");
    assert_eq!(
        env.anchors[0].download, "turno-manha-selection.txt",
        "the download carries the portable filename"
    );
    assert_eq!(
        env.anchors[0].rel, "noopener",
        "download anchor uses rel=noopener"
    );
    assert_eq!(
        env.blobs[0].mime, "text/plain;charset=utf-8",
        "the Blob is UTF-8 plain text"
    );
    assert_eq!(
        env.last_blob_text().as_deref(),
        Some(MIDDLE),
        "the selected file decodes to only the selected text, preserving spaces and emoji"
    );
    assert_eq!(env.ta_value, NOTE_TEXT, "export leaves the note content untouched");
    assert!(
        env.sel_start == start && env.sel_end == end,
        "export leaves the editor selection untouched"
    );
    assert_eq!(env.scroll_top, 120, "export leaves the editor scroll untouched");
    assert_eq!(env.created_count(), 1, "one object URL is created");
    assert!(env.revoked_urls.is_empty(), "the object URL is not revoked before handoff");
    env.run_last_timer();
    assert_eq!(env.revoked_urls.len(), 1, "the object URL is released after handoff");
    let created = match env.created_urls.first() {
        Some(value) => value.url.clone(),
        None => String::new(),
    };
    assert_eq!(
        env.revoked_urls.first().map(String::as_str),
        Some(created.as_str()),
        "the created object URL is revoked"
    );
    assert_eq!(env.network_calls, 0, "export uses no network request");

    env.sel_start = 0;
    env.sel_end = 0;
    env.anchors.clear();
    env.created_urls.clear();
    env.open_export();
    assert!(env.selection_disabled, "Selected text is unavailable with an empty selection");
    assert!(env.entire_checked, "Entire note is the explicit default");
    assert_eq!(
        env.name_input, "turno-manha.txt",
        "Entire note has its suggested filename"
    );
    env.download();
    assert_eq!(env.anchors.len(), 1, "whole note downloads once");
    assert_eq!(env.anchors[0].download, "turno-manha.txt");
    assert_eq!(
        env.last_blob_text().as_deref(),
        Some(NOTE_TEXT),
        "the whole-note file decodes to the exact note including newlines and accents"
    );
    assert!(
        env.sel_start == 0 && env.sel_end == 0,
        "empty selection remains unchanged after export"
    );
    env.run_last_timer();

    env.anchors.clear();
    env.created_urls.clear();
    env.export_status.clear();
    env.open_export();
    env.selection_checked = true;
    env.entire_checked = false;
    env.download();
    assert!(env.anchors.is_empty(), "an empty selection refuses instead of exporting the whole note");
    assert!(
        env.created_urls.is_empty(),
        "an empty selection creates no object URL"
    );
    assert!(
        env.export_status.contains("Select text"),
        "the refusal explains that text must be selected"
    );
}

#[test]
fn cancel_snapshot_failure_and_manual_fallback_contracts() {
    let mut cancel = NotepadExport::boot(NotepadOptions::default());
    cancel.sel_start = 3;
    cancel.sel_end = 20;
    cancel.scroll_top = 77;
    cancel.open_export();
    cancel.cancel();
    assert!(cancel.panel_hidden, "Cancel closes the export panel");
    assert_eq!(cancel.ta_value, NOTE_TEXT, "Cancel leaves the content unchanged");
    assert!(
        cancel.sel_start == 3 && cancel.sel_end == 20,
        "Cancel restores the selection"
    );
    assert_eq!(cancel.scroll_top, 77, "Cancel restores the scroll position");
    assert!(cancel.ta_focused, "Cancel returns focus to the editor");

    let mut snapshot = NotepadExport::boot(NotepadOptions::default());
    let start = match snapshot.ta_value.find("Segunda") {
        Some(value) => value,
        None => {
            assert!(false, "fixture contains Segunda");
            return;
        }
    };
    snapshot.sel_start = start;
    snapshot.sel_end = start + MIDDLE.len();
    snapshot.open_export();
    snapshot.choose_scope("selection");
    let captured_name = snapshot.name_input.clone();
    snapshot.input_changed("Texto editado depois de abrir");
    snapshot.switch_note(OTHER_NOTE);
    assert_eq!(
        snapshot.ta_value, "Conteúdo da outra nota",
        "the editor switched to the other note"
    );
    snapshot.download();
    assert_eq!(
        snapshot.last_blob_text().as_deref(),
        Some(MIDDLE),
        "the export keeps the captured selection, not the edited or other note"
    );
    assert_eq!(
        snapshot.anchors[0].download, captured_name,
        "filename and contents stay from the same captured note"
    );
    assert_eq!(
        snapshot.ta_value, "Conteúdo da outra nota",
        "the other note is not overwritten by export"
    );

    let mut failed = NotepadExport::boot(NotepadOptions::default());
    failed.set_fail_writes(true);
    let failed_text = format!("{NOTE_TEXT}\nlinha nova");
    failed.input_changed(&failed_text);
    assert_eq!(
        failed.save_status, "Not saved — storage full",
        "a failed save is reported before export"
    );
    assert!(!failed.retry_hidden, "retry control is visible after a failed save");
    let writes_before = failed.writes.len();
    failed.open_export();
    failed.download();
    assert_eq!(failed.blobs.len(), 1, "export uses the live buffer despite failed persistence");
    assert_eq!(failed.last_blob_text().as_deref(), Some(failed_text.as_str()));
    assert_eq!(
        failed.save_status, "Not saved — storage full",
        "the failed-save status remains after export"
    );
    assert!(!failed.retry_hidden, "the retry control remains visible after export");
    assert_eq!(
        failed.writes.len(),
        writes_before,
        "export never attempts a local save or marks persistence"
    );
    failed.run_last_timer();

    let mut manual = NotepadExport::boot(NotepadOptions {
        prompt_name: None,
        no_object_url: true,
    });
    let manual_writes_before = manual.writes.len();
    manual.open_export();
    manual.download();
    assert!(manual.anchors.is_empty(), "no anchor download runs without object URL support");
    assert!(!manual.manual_hidden, "manual copy area is shown");
    assert_eq!(
        manual.manual_value, NOTE_TEXT,
        "the captured text is offered for manual copy"
    );
    assert!(
        manual.export_status.contains("Direct download is unavailable"),
        "the manual fallback explains why direct download is unavailable"
    );
    assert_eq!(
        manual.writes.len(),
        manual_writes_before,
        "the manual fallback does not persist or overwrite local data"
    );
}
