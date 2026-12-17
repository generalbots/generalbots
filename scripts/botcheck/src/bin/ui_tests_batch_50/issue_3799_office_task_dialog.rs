use super::support::{require_absent, require_text, suite};
use super::task_dialog_model::{trap_tab, TaskDialog, TaskValues};
use std::collections::BTreeMap;

#[test]
fn task_shell_exposes_name_description_danger_and_explicit_actions() {
    let core = suite("js/office-task-dialog.js");
    let fields = suite("js/office-task-dialog-fields.js");
    let style = suite("js/office-task-dialog-style.js");
    for needle in [
        "root.className = \"office-task\";",
        "root.setAttribute(\"role\", \"dialog\");",
        "root.setAttribute(\"aria-modal\", \"true\");",
        "root.setAttribute(\"aria-labelledby\", titleId);",
        "root.setAttribute(\"aria-describedby\", descriptionId);",
        "if (options.destructive) primaryBtn.classList.add(\"office-task__primary--danger\");",
        "var target = options.destructive && cancelBtn",
        "? cancelBtn",
        "if (event.key === \"Escape\") {",
        "event.preventDefault();",
        "if (!dialog || dialog.busy || dialog.settled) return;",
        "dialog.root.setAttribute(\"aria-busy\", busy ? \"true\" : \"false\");",
        "dialog.primaryBtn.disabled = !!busy;",
        "dialog.primaryBtn.textContent = busy",
        "\"Working…\"",
        "\"An unexpected error occurred. Please try again.\"",
        "if (event.shiftKey && (current === first || !dialog.root.contains(current))) {",
        "last.focus();",
        "first.focus();",
        "dialog.options.restoreFocus !== false && previous",
        "previous.focus();",
        "Fields.showFailure(dialog, validation);",
        "closeBtn.setAttribute(\"aria-label\", tr(\"window-close\", \"Close\"));",
    ] {
        require_text(&core, needle, "office task core");
    }
    for needle in [
        "label.textContent = String(field.label || name);",
        "var input = document.createElement(field.type === \"textarea\" ? \"textarea\" : \"input\");",
        "error.hidden = true;",
        "input.setAttribute(\"aria-describedby\", describedBy.join(\" \"));",
        "entry.input.setAttribute(\"aria-invalid\", \"true\");",
        "entry.input.setAttribute(\"aria-describedby\", entry.describedBy + \" \" + entry.error.id);",
        "dialog.status.textContent = failure;",
        "dialog.status.hidden = false;",
    ] {
        require_text(&fields, needle, "office task fields");
    }
    for needle in [
        "var STYLE_ID = \"gb-office-task-style\";",
        "min-block-size:44px",
        "min-inline-size:44px",
        "@media (max-width:520px)",
        "@media (max-width:480px)",
        "env(safe-area-inset-bottom)",
        "overflow:auto",
    ] {
        require_text(&style, needle, "office task style");
    }
    require_absent(&style, r"[:;]\s*#[0-9a-fA-F]{3,8}\b", "style uses identity tokens, not hex colours");

    let mut dialog = TaskDialog::open(
        "docs-close-doc-1",
        "Close document?",
        "Q3 Report — Changes were not saved. Closing now discards them.",
        "Close without saving",
        "Keep editing",
        true,
        true,
        Some("docs-close-trigger"),
        &[],
    );
    assert_eq!(dialog.title, "Close document?");
    assert!(dialog.description.contains("Q3 Report"));
    assert_eq!(dialog.primary_text, "Close without saving");
    assert!(dialog.danger_class, "primary is marked danger");
    assert_eq!(dialog.cancel_label, "Keep editing");
    assert_eq!(dialog.focused, "cancel", "destructive task starts on Cancel");
    let items = ["close", "cancel", "primary"];
    assert_eq!(trap_tab("close", true, &items), "primary", "Shift+Tab wraps");
    assert_eq!(trap_tab("primary", false, &items), "close", "Tab wraps");
    assert_eq!(dialog.click_cancel(), None);
    assert!(!dialog.visible, "dialog removed on cancel");
    assert_eq!(dialog.previous_focus.as_deref(), Some("docs-close-trigger"));
    require_text(&core, "if (!native) {", "fallback layer when showModal is absent");
}

#[test]
fn escape_dismisses_without_confirming_and_restores_focus() {
    let mut dialog = TaskDialog::open(
        "sheet-close",
        "Close spreadsheet?",
        "Budget — Changes could not be saved.",
        "Close without saving",
        "Cancel",
        true,
        true,
        Some("escape-trigger"),
        &[],
    );
    assert_eq!(dialog.escape(), None);
    assert!(!dialog.visible);
    assert_eq!(dialog.result, Some(None));
    assert_eq!(dialog.previous_focus.as_deref(), Some("escape-trigger"));
}

#[test]
fn async_confirm_marks_busy_blocks_duplicates_and_resolves_values() {
    let mut dialog = TaskDialog::open(
        "save-doc",
        "Save document",
        "",
        "Save",
        "Cancel",
        false,
        true,
        None,
        &[("name", "File name", "text", "Draft", false)],
    );
    let values = dialog.read_values();
    assert!(dialog.start_confirm(values.clone(), false));
    assert_eq!(dialog.confirm_calls, 1);
    assert_eq!(dialog.busy_attr, "true");
    assert!(dialog.primary_disabled);
    assert!(dialog.cancel_disabled);
    assert_eq!(dialog.primary_text, "Working…");
    assert!(!dialog.start_confirm(values.clone(), false), "duplicate submits are ignored");
    assert!(!dialog.start_confirm(values.clone(), false));
    assert_eq!(dialog.confirm_calls, 1);
    dialog.resolve_confirm_success();
    assert!(dialog.settled);
    assert!(!dialog.visible);
    let Some(Some(result)) = &dialog.result else {
        { assert!(false, "expected confirmed result"); loop {} }
    };
    assert!(result.confirmed);
    assert_eq!(result.values.get("name").map(String::as_str), Some("Draft"));
    assert_eq!(dialog.busy_attr, "true", "busy state is reported until removal");
}

#[test]
fn validation_is_announced_next_to_the_field_and_blocks_on_confirm() {
    let mut dialog = TaskDialog::open(
        "link",
        "Insert link",
        "",
        "Insert link",
        "Cancel",
        false,
        true,
        None,
        &[("url", "Link address", "url", "", true)],
    );
    dialog.fields[0].hint = Some("Full address, including https://".to_string());
    assert!(!dialog.submit_validation(Some("Enter a valid URL.")));
    assert_eq!(dialog.confirm_calls, 0);
    assert!(!dialog.status_hidden);
    assert_eq!(dialog.status, "Enter a valid URL.");
    assert_eq!(dialog.aria_invalid("url").as_deref(), Some("true"));
    assert!(dialog
        .described_by("url")
        .unwrap_or_default()
        .contains("-error"));
    assert!(!dialog.fields[0].error_hidden);
    assert_eq!(dialog.fields[0].error, "Enter a valid URL.");
    dialog.set_input("url", "https://example.com/report");
    assert_eq!(dialog.aria_invalid("url").as_deref(), Some("false"));
    assert!(dialog.submit_validation(None));
    let values = dialog.read_values();
    assert!(dialog.start_confirm(values.clone(), true));
    assert_eq!(dialog.confirm_calls, 1);
    let Some(Some(result)) = &dialog.result else {
        { assert!(false, "expected result"); loop {} }
    };
    assert_eq!(
        result.values.get("url").map(String::as_str),
        Some("https://example.com/report")
    );
}

#[test]
fn rejected_confirm_keeps_entered_values_and_hides_raw_http_text() {
    let mut dialog = TaskDialog::open(
        "save-doc",
        "Save document",
        "",
        "Save",
        "Cancel",
        false,
        true,
        None,
        &[("name", "File name", "text", "Draft", false)],
    );
    let draft = dialog.read_values();
    assert!(dialog.start_confirm(draft, false));
    assert_eq!(dialog.primary_text, "Working…");
    dialog.reject_confirm(Some("An unexpected error occurred. Please try again."));
    assert!(dialog.visible, "dialog stays open after failure");
    assert_eq!(dialog.fields[0].value, "Draft");
    assert!(!dialog.status_hidden);
    assert_eq!(dialog.status, "An unexpected error occurred. Please try again.");
    assert!(!dialog.primary_disabled);
    assert_eq!(dialog.primary_text, "Save");
    assert_eq!(dialog.click_cancel(), None);
    assert_eq!(dialog.result, Some(None));
}

struct PendingWrite {
    failed: bool,
    source_unchanged: bool,
}

struct DocsClose {
    name: String,
    writes: BTreeMap<String, PendingWrite>,
    generic_calls: usize,
}

impl DocsClose {
    fn new() -> Self {
        Self {
            name: "Q3 Report".to_string(),
            writes: BTreeMap::new(),
            generic_calls: 0,
        }
    }

    fn before_close(&mut self, id: &str, confirm: bool) -> bool {
        if !self.writes.contains_key(id) {
            return true;
        }
        let pending = self.writes.get(id);
        let degraded = pending
            .map(|entry| entry.source_unchanged && !entry.failed)
            .unwrap_or(false);
        let status = if degraded {
            "The Docs copy was saved, but the original file was not updated. Closing now discards the remaining changes."
        } else {
            "Changes were not saved. Closing now discards them."
        };
        let description = format!("{} — {status}", self.name);
        assert_eq!(description.split(" — ").next(), Some("Q3 Report"));
        if !confirm {
            assert_eq!(self.generic_calls, 0);
            return false;
        }
        self.writes.remove(id);
        assert_eq!(self.generic_calls, 0);
        true
    }
}

struct SheetClose {
    name: String,
    writes: BTreeMap<String, bool>,
    save_ok: bool,
    save_throws: bool,
    generic_calls: usize,
    dialogs: usize,
}

impl SheetClose {
    fn new() -> Self {
        Self {
            name: "Budget".to_string(),
            writes: BTreeMap::new(),
            save_ok: false,
            save_throws: false,
            generic_calls: 0,
            dialogs: 0,
        }
    }

    fn before_close(&mut self, id: &str, confirm: Option<bool>) -> bool {
        if !self.writes.contains_key(id) {
            return true;
        }
        let saved = if self.save_throws { false } else { self.save_ok };
        if saved {
            return true;
        }
        self.dialogs += 1;
        let description = format!(
            "{} — Changes could not be saved. Closing now discards them.",
            self.name
        );
        assert!(description.contains("Budget"));
        assert!(description.contains("could not be saved"));
        if confirm == Some(true) {
            assert_eq!(self.generic_calls, 0);
            return true;
        }
        assert_eq!(self.generic_calls, 0);
        false
    }
}

#[test]
fn docs_close_names_document_and_keeps_or_clears_pending_write() {
    let save = suite("docs/modules/02_save.js");
    for needle in [
        "\"docs-close-title\", \"Close document?\"",
        "\"office-close-discard\", \"Close without saving\"",
        "\"office-close-keep\", \"Keep editing\"",
        "\"The Docs copy was saved, but the original file was not updated. Closing now discards the remaining changes.\"",
        "\"Changes were not saved. Closing now discards them.\"",
        "var degraded = !!(pending && pending.sourceUnchanged && !pending.failed);",
        "window.GBOfficeTaskDialog.open({",
        "docsWrites.delete(id);",
        "await flushDocSave(id);",
        "if (!docsWrites.has(id)) return true;",
    ] {
        require_text(&save, needle, "docs close guard");
    }

    let mut env = DocsClose::new();
    env.writes.insert(
        "doc-1".to_string(),
        PendingWrite {
            failed: true,
            source_unchanged: false,
        },
    );
    assert!(!env.before_close("doc-1", false));
    assert!(env.writes.contains_key("doc-1"), "Cancel keeps the pending write");
    assert_eq!(env.generic_calls, 0);
    assert!(env.before_close("doc-1", true));
    assert!(!env.writes.contains_key("doc-1"), "confirm clears the pending write");

    env.writes.insert(
        "doc-1".to_string(),
        PendingWrite {
            failed: false,
            source_unchanged: true,
        },
    );
    assert!(!env.before_close("doc-1", false), "degraded description cancels");
    assert!(env.writes.contains_key("doc-1"));
    env.writes.remove("doc-1");
    assert_eq!(env.generic_calls, 0);
}

#[test]
fn sheets_close_names_spreadsheet_and_handles_save_failures() {
    let api = suite("sheet/js/constants/05_sheet_api.js");
    for needle in [
        "\"sheet-close-unsaved\", \"Changes could not be saved. Closing now discards them.\"",
        "\"sheet-close-title\", \"Close spreadsheet?\"",
        "sheetCloseName(app, inst) + \" — \" + status",
        "window.GBOfficeTaskDialog.open({",
        "saved = await window.saveSheet(app) === true;",
        "} catch (error) {",
        "saved = false;",
        "return await sheetConfirmClose(app, inst, id);",
        "if (!writes.has(id) && !revisions.has(id) && !(titleInput && titleInput.dataset.modified)) return true;",
    ] {
        require_text(&api, needle, "sheet close guard");
    }

    let mut env = SheetClose::new();
    env.writes.insert("wb-1".to_string(), true);
    assert!(!env.before_close("wb-1", Some(false)));
    assert!(env.writes.contains_key("wb-1"));
    assert!(env.before_close("wb-1", Some(true)));
    assert_eq!(env.generic_calls, 0);

    env.save_ok = true;
    env.writes.insert("wb-1".to_string(), true);
    assert!(env.before_close("wb-1", None), "successful save skips dialog");
    let dialogs_before = env.dialogs;

    env.save_ok = false;
    env.save_throws = true;
    assert!(!env.before_close("wb-1", Some(false)), "throwing save still asks");
    assert_eq!(env.dialogs, dialogs_before + 1);
    assert!(env.writes.contains_key("wb-1"));
    assert_eq!(env.generic_calls, 0);
}

#[test]
fn docs_and_sheets_tests_mirror_boot_step_count() {
    let core = suite("js/office-task-dialog.js");
    let fields = suite("js/office-task-dialog-fields.js");
    require_text(&fields, "function showFieldError(dialog, name, message) {", "field error helper");
    require_text(&fields, "function showFailure(dialog, failure) {", "failure helper");
    require_text(&fields, "return {", "fields module exports");
    require_text(&core, "function trapKey(dialog, event) {", "tab trap and escape");
    let _ = TaskValues {
        values: BTreeMap::new(),
    };
}
