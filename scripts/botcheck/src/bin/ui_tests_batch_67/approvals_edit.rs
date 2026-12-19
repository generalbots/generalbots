//! Port of `issue_3975_edit_content_offline.js`.

use super::approvals_edit_model::{
    default_record, ApprovalResult, ApprovalsEditModel, DocResult, RevisionResult, UpdateResult,
};
use super::common::{read_text, Checks, LOCALES};
use std::path::Path;

const KEYS: [&str; 16] = [
    "approvals-edit-title",
    "approvals-edit-revision",
    "approvals-edit-label",
    "approvals-edit-loading",
    "approvals-edit-unavailable",
    "approvals-edit-source-bound",
    "approvals-edit-impact-draft",
    "approvals-edit-impact-routed",
    "approvals-edit-required",
    "approvals-edit-unchanged",
    "approvals-edit-saving",
    "approvals-edit-revision-changed",
    "approvals-edit-failed",
    "approvals-edit-saved",
    "approvals-edit-save",
    "approvals-edit-cancel",
];

fn src(root: &Path, rel: &str) -> String {
    read_text(root, &format!("botui/ui/suite/{rel}"))
}

fn lower(value: &str) -> String {
    value.to_lowercase()
}

fn standard_model(creation_draft: &str) -> ApprovalsEditModel {
    ApprovalsEditModel::new(
        default_record(),
        creation_draft,
        DocResult::Content("Original content".to_string()),
        RevisionResult::Content("Bound content".to_string()),
        ApprovalResult::Same,
        UpdateResult::Invalidated,
        false,
    )
}

fn contracts(root: &Path, checks: &mut Checks) {
    for locale in LOCALES {
        let ftl = read_text(root, &format!("botlib/locales/{locale}/ui-approvals.ftl"));
        for key in KEYS {
            checks.matches_in(
                &ftl,
                &format!("(?m)^{key} = .+"),
                format!("{locale} missing {key}"),
            );
        }
    }
    let html = src(root, "approvals/approvals.html");
    checks.contains_in(
        &html,
        "id=\"apprEditDialog\"",
        "the editor dialog is in the app markup",
    );
    checks.contains_in(
        &html,
        "09_edit.js",
        "the app loads the editor module",
    );
    let edit_pos = html.find("09_edit.js");
    let init_pos = html.find("99_init.js");
    checks.check(
        matches!((edit_pos, init_pos), (Some(a), Some(b)) if a < b),
        "the editor binds before init",
    );
    let events = src(root, "approvals/modules/04_events.js");
    let edit_fn = match (
        events.find("function edit("),
        events.find("function delegate("),
    ) {
        (Some(start), Some(end)) if start < end => events[start..end].to_string(),
        _ => String::new(),
    };
    checks.check(
        !edit_fn.is_empty() && !edit_fn.contains("updateContent"),
        "the click handler no longer submits content",
    );
    checks.check(
        !edit_fn.contains("apprContent"),
        "the click handler no longer reads the creation draft",
    );
    checks.check(
        !edit_fn.contains("\"-edited\""),
        "the generated hash fallback is gone",
    );
    let editor = src(root, "approvals/modules/09_edit.js");
    checks.check(
        !editor.contains("apprContent"),
        "the editor never reads the creation textarea",
    );
    checks.check(
        editor.contains("showModal") && editor.contains("addEventListener(\"cancel\""),
        "the editor opens modally and handles Escape",
    );
    checks.contains_in(
        &editor,
        "A.api.updateContent(id, { content: text })",
        "only the save path sends the editor text",
    );
    let css = src(root, "approvals/approvals.css");
    checks.contains_in(
        &css,
        ".gb-appr-edit-dialog",
        "the dialog has its own styles",
    );
    checks.contains_in(&css, "min-height: 44px", "editor actions keep 44 px touch targets");
    checks.check(
        css.contains("var(--id-") && css.contains("var(--id-focus)"),
        "the dialog uses identity tokens and the focus ring token",
    );
    checks.contains_in(
        &css,
        "@media (max-width: 550px)",
        "phone width gets a full-screen editor",
    );
}

fn opens_selected_content_without_writing(checks: &mut Checks) {
    let mut app = standard_model("Draft Y");
    app.open();
    checks.check(
        app.update_calls().is_empty(),
        "opening sends no update",
    );
    checks.check(!app.dialog_hidden(), "the editor is visible");
    checks.check(
        app.content_value() == "Original content",
        "the live document is loaded",
    );
    checks.check(
        app.creation_draft() == "Draft Y",
        "the New approval draft is untouched",
    );
    checks.check(
        app.editor_state_id() == Some("X"),
        "the editor is bound to the selected id",
    );
    checks.check(
        app.editor_state_base_hash() == Some("hash-X"),
        "the editor is bound to the routed revision",
    );
    checks.check(
        app.revision_text().contains("hash-X"),
        "the editor names the revision it edits",
    );
    checks.check(
        lower(app.impact_text()).contains("invalidates"),
        "an active review is told that saving invalidates it",
    );
    checks.check(
        !app.save_disabled(),
        "the save action is available once content loads",
    );
}

fn open_cancel_and_unchanged_write_nothing(checks: &mut Checks) {
    let mut app = standard_model("");
    app.open();
    app.set_content("Original content");
    app.save_click();
    checks.check(
        app.update_calls().is_empty(),
        "saving an unchanged draft sends no update",
    );
    checks.check(
        app.get_approval_calls() == 0,
        "saving unchanged does not even re-read the record",
    );
    checks.check(
        !app.dialog_hidden(),
        "the editor stays open with no changes",
    );
    checks.check(
        lower(app.status_text()).contains("no changes"),
        "the editor says there is nothing to save",
    );
    app.set_content("Edited then cancelled");
    app.cancel_click();
    checks.check(
        app.update_calls().is_empty(),
        "cancel sends no update",
    );
    checks.check(
        app.get_approval_calls() == 0,
        "cancel sends no record read",
    );
    checks.check(app.dialog_hidden(), "cancel closes the editor");
    checks.check(
        app.active_element() == "editButton",
        "cancel returns focus to the initiating action",
    );
    checks.check(
        app.creation_draft().is_empty(),
        "cancel leaves the creation form alone",
    );
}

fn deliberate_save_uses_editor_text_only(checks: &mut Checks) {
    let mut app = standard_model("Draft Y");
    app.open();
    app.set_content("Changed X");
    app.save_click();
    checks.check(
        app.get_approval_calls() == 1,
        "save re-reads the current revision once",
    );
    checks.check(
        app.update_calls().len() == 1,
        "a deliberate save sends exactly one update",
    );
    let call = app.update_calls().first();
    checks.check(
        call.map(|item| item.id.as_str()) == Some("X"),
        "the update targets the selected record",
    );
    let mut body_json = String::new();
    let mut body_content = "";
    if let Some(item) = call {
        if let Ok(serialized) = serde_json::to_string(&item.body) {
            body_json = serialized;
        }
        if let Some(value) = item.body.get("content").and_then(|value| value.as_str()) {
            body_content = value;
        }
    }
    checks.check(
        body_json == "{\"content\":\"Changed X\"}",
        "the payload carries only the editor text",
    );
    checks.check(
        body_content != "Draft Y",
        "the New approval draft never reaches the server",
    );
    checks.check(
        app.dialog_hidden(),
        "a successful save closes the editor",
    );
    checks.check(app.refreshes() == 1, "the queue is refreshed after the save");
    checks.check(
        app.app_status_message()
            .map(|message| lower(message).contains("invalidated"))
            == Some(true),
        "the invalidated status is announced",
    );
    checks.check(
        app.creation_draft() == "Draft Y",
        "the unrelated draft survives the save",
    );
}

fn revision_change_blocks_the_write(checks: &mut Checks) {
    let mut app = ApprovalsEditModel::new(
        default_record(),
        "",
        DocResult::Content("Original content".to_string()),
        RevisionResult::Content("Bound content".to_string()),
        ApprovalResult::OtherHash("hash-Y".to_string()),
        UpdateResult::Invalidated,
        false,
    );
    app.open();
    app.set_content("Changed after a peer edit");
    app.save_click();
    checks.check(
        app.update_calls().is_empty(),
        "a revision change blocks the write",
    );
    checks.check(
        !app.dialog_hidden(),
        "the editor stays open after a revision change",
    );
    checks.check(
        app.content_value() == "Changed after a peer edit",
        "the typed text is preserved",
    );
    checks.check(
        lower(app.status_text()).contains("changed"),
        "the editor explains that the revision moved",
    );
}

fn failed_save_preserves_the_edit(checks: &mut Checks) {
    let mut app = ApprovalsEditModel::new(
        default_record(),
        "",
        DocResult::Content("Original content".to_string()),
        RevisionResult::Content("Bound content".to_string()),
        ApprovalResult::Same,
        UpdateResult::Error("offline".to_string()),
        false,
    );
    app.open();
    app.set_content("Changed X");
    app.save_click();
    checks.check(
        app.update_calls().len() == 1,
        "the failed save was attempted once",
    );
    checks.check(
        !app.dialog_hidden(),
        "a failed save keeps the editor open",
    );
    checks.check(
        app.content_value() == "Changed X",
        "a failed save preserves the typed text",
    );
    checks.check(
        !app.save_disabled(),
        "the reviewer can retry after a failure",
    );
    checks.check(
        app.status_text().contains("offline"),
        "the failure reason is shown",
    );
}

fn shifted_selection_never_submits(checks: &mut Checks) {
    let mut app = ApprovalsEditModel::new(
        default_record(),
        "",
        DocResult::Content("Late X content".to_string()),
        RevisionResult::Content("Bound content".to_string()),
        ApprovalResult::Same,
        UpdateResult::Invalidated,
        true,
    );
    app.open();
    checks.check(
        !app.dialog_hidden(),
        "the editor opens while content is loading",
    );
    app.set_selected_id("B");
    app.complete_deferred_load();
    checks.check(
        app.update_calls().is_empty(),
        "a record switch during loading sends no update",
    );
    checks.check(
        app.dialog_hidden(),
        "a record switch during loading closes the editor",
    );
}

fn unavailable_and_bound_fallbacks(checks: &mut Checks) {
    let mut denied = ApprovalsEditModel::new(
        default_record(),
        "",
        DocResult::Error("denied".to_string()),
        RevisionResult::Error("denied".to_string()),
        ApprovalResult::Same,
        UpdateResult::Invalidated,
        false,
    );
    denied.open();
    checks.check(
        denied.content_disabled(),
        "an unavailable document leaves the editor read-only",
    );
    checks.check(
        denied.save_disabled(),
        "an unavailable document cannot be saved",
    );
    checks.check(
        lower(denied.status_text()).contains("unavailable"),
        "the editor explains why editing is unavailable",
    );
    checks.check(
        denied.update_calls().is_empty(),
        "an unavailable document sends no update",
    );

    let mut bound = ApprovalsEditModel::new(
        default_record(),
        "",
        DocResult::Error("missing".to_string()),
        RevisionResult::Content("Bound X".to_string()),
        ApprovalResult::Same,
        UpdateResult::Invalidated,
        false,
    );
    bound.open();
    checks.check(
        bound.content_value() == "Bound X",
        "the captured revision is used when the live document fails",
    );
    checks.check(
        lower(bound.source_text()).contains("captured"),
        "the editor says the captured revision is shown",
    );
    checks.check(
        !bound.save_disabled(),
        "the captured revision is editable",
    );
    checks.check(
        bound.update_calls().is_empty(),
        "loading the fallback sends no update",
    );

    let mut blank = standard_model("");
    blank.open();
    blank.set_content("   ");
    blank.save_click();
    checks.check(
        blank.update_calls().is_empty(),
        "blank content is never submitted",
    );
    checks.check(
        lower(blank.status_text()).contains("empty"),
        "blank content is explained before any request",
    );
}

pub fn run(root: &Path, checks: &mut Checks) {
    contracts(root, checks);
    opens_selected_content_without_writing(checks);
    open_cancel_and_unchanged_write_nothing(checks);
    deliberate_save_uses_editor_text_only(checks);
    revision_change_blocks_the_write(checks);
    failed_save_preserves_the_edit(checks);
    shifted_selection_never_submits(checks);
    unavailable_and_bound_fallbacks(checks);
}
