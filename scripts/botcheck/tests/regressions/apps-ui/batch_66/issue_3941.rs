use super::improve_model::ImproveModel;
use super::support::{
    check, check_eq, read_rel, regex, require_locale_key, require_match, require_text,
    repo_root, suite,
};

const READ_SUITE_TEST_HTML: &str = "botui/ui/suite/docs/docs.html";
const PROPOSAL: &str = "tubérculos assados";

fn chat_flow(run: &mut ImproveModel, phrase: &str) -> Result<String, String> {
    run.select_second();
    let buttons = run.activate_docs();
    check(buttons >= 1, "contextual suggestions rendered")?;
    let chosen = match run.suggestions.iter().find(|item| {
        match regex(phrase) {
            Ok(re) => re.is_match(item),
            Err(_) => false,
        }
    }) {
        Some(value) => value.clone(),
        None => run.suggestions[0].clone(),
    };
    run.click_suggestion(&chosen);
    let anchor = match run.anchor() {
        Some(anchor) => anchor.clone(),
        None => return Err("the selection is captured at activation".to_string()),
    };
    let id_re = regex(r"^docs-improve-\d+$")?;
    check(id_re.is_match(&anchor.id), "the selection is captured at activation")?;
    check_eq(anchor.text.as_str(), "batatas", "the captured text is the second occurrence")?;
    check_eq(
        run.question_anchor.as_str(),
        anchor.id.as_str(),
        "the suggestion carries the captured anchor",
    )?;
    run.click_ask();
    check_eq(
        run.input_anchor.as_str(),
        anchor.id.as_str(),
        "the Chat draft keeps the anchor",
    )?;
    Ok(anchor.id)
}

fn open_review(run: &mut ImproveModel) -> Result<(), String> {
    chat_flow(run, "Expand")?;
    run.propose(PROPOSAL);
    check(run.hint_text().is_some(), "a complete answer exposes Review change")?;
    run.click_hint();
    Ok(())
}

fn refused<F: FnOnce(&mut ImproveModel)>(mutate: F) -> Result<ImproveModel, String> {
    let mut run = ImproveModel::scenario(false);
    chat_flow(&mut run, "Expand")?;
    run.propose(PROPOSAL);
    run.click_hint();
    mutate(&mut run);
    run.panel_action("replace");
    check_eq(run.save_calls.len(), 0, "a refused target never saves")?;
    check(
        run.original_contains_batatas(),
        "the document is unchanged",
    )?;
    check(run.pane().is_some(), "the suggestion stays open")?;
    let disabled = match run.pane() {
        Some(panel) => panel.replace_disabled,
        None => false,
    };
    check(disabled, "replace is disabled")?;
    Ok(run)
}

fn at(text: &str, needle: &str) -> isize {
    match text.find(needle) {
        Some(index) => index as isize,
        None => -1,
    }
}

#[test]
fn static_shell_locales_and_sheet_contract() -> Result<(), String> {
    let root = repo_root();
    let shell = read_rel(&root, READ_SUITE_TEST_HTML)?;
    check(
        shell.contains("/suite/docs/modules/93b_improve_review.js"),
        "the review module is loaded",
    )?;
    check(
        shell.contains("/suite/docs/modules/01a_authoring_css.js"),
        "the 01a authoring script is kept",
    )?;
    let nav_at = at(&shell, "93_style_nav.js");
    let review_at = at(&shell, "93b_improve_review.js");
    check(
        nav_at < review_at,
        "review loads after the toolbar bridge",
    )?;
    let nav = suite(&root, "docs/modules/93_style_nav.js")?;
    require_text(
        &nav,
        "docsImproveAnchor",
        "the direct Improve command carries the same anchor",
    )?;

    for key in [
        "docs-improve-review-hint",
        "docs-improve-review-title",
        "docs-improve-review-original",
        "docs-improve-review-proposed",
        "docs-improve-review-replace",
        "docs-improve-review-insert-below",
        "docs-improve-review-copy",
        "docs-improve-review-discard",
        "docs-improve-review-stale",
        "docs-improve-review-readonly",
        "docs-improve-review-used",
        "docs-improve-review-copied",
        "docs-improve-review-missing",
        "docs-improve-review-failed",
        "docs-improve-review-copy-failed",
    ] {
        require_locale_key(&root, "botlib/locales/{locale}/docs-nav.ftl", key)?;
    }

    let css = suite(&root, "docs/docs-style-nav.css")?;
    require_match(&css, r"@media \(max-width: 560px\)", "a narrow-width sheet exists")?;
    require_match(
        &css,
        r"docs-improve-review-tabs \{ display: flex",
        "the narrow sheet exposes its tabs",
    )?;
    require_match(
        &css,
        r"docs-improve-review-actions \{ position: sticky; bottom: 0",
        "actions stay pinned",
    )?;
    Ok(())
}

#[test]
fn suggested_prompt_carries_second_occurrence() -> Result<(), String> {
    let mut run = ImproveModel::scenario(false);
    chat_flow(&mut run, "Expand")?;
    let anchor = match run.anchor() {
        Some(anchor) => anchor.clone(),
        None => return Err("anchor missing after chat flow".to_string()),
    };
    let text = run.article_text();
    let first = match text.find("batatas") {
        Some(value) => value,
        None => 0,
    };
    check(first < anchor.start, "the first match is untouched")?;
    let last = match text.rfind("batatas") {
        Some(value) => value,
        None => 0,
    };
    check_eq(anchor.start, last, "offsets point at the second match")?;
    check_eq(
        run.highlight(),
        Some(1),
        "the captured block stays highlighted",
    )?;
    check_eq(run.hint_text(), None, "no review hint exists before a complete answer")?;
    Ok(())
}

#[test]
fn incomplete_or_discussion_answer_offers_no_replacement() -> Result<(), String> {
    let mut run = ImproveModel::scenario(false);
    chat_flow(&mut run, "Expand")?;
    run.propose("");
    check_eq(run.hint_text(), None, "an empty answer is ignored")?;
    let anchor_id = match run.anchor() {
        Some(anchor) => anchor.id.clone(),
        None => return Err("anchor missing".to_string()),
    };
    run.offer("partial", false, Some(&anchor_id));
    check_eq(run.hint_text(), None, "a partial stream is ignored")?;

    let mut discuss = ImproveModel::scenario(false);
    discuss.select_second();
    let id = discuss.choose_suggestion("Explain this selected passage");
    check(!id.is_empty(), "a discussion prompt still captures the selection")?;
    check_eq(
        discuss.awaiting(),
        false,
        "a discussion answer is never a replacement",
    )?;
    discuss.propose(PROPOSAL);
    check_eq(
        discuss.hint_text(),
        None,
        "a discussion answer shows no review hint",
    )?;
    Ok(())
}

#[test]
fn review_sheet_shows_both_sides_without_write() -> Result<(), String> {
    let mut run = ImproveModel::scenario(false);
    chat_flow(&mut run, "Expand")?;
    run.propose(PROPOSAL);
    check_eq(
        run.hint_text(),
        Some("Review change"),
        "a complete answer exposes Review change and the hint is localized",
    )?;
    run.click_hint();
    {
        let panel = match run.pane() {
            Some(panel) => panel,
            None => return Err("the hint opens the review sheet".to_string()),
        };
        check_eq(panel.original.as_str(), "batatas", "original text is shown")?;
        check_eq(panel.proposed.as_str(), PROPOSAL, "proposed text is shown")?;
        check_eq(
            panel.replace_label.as_str(),
            "Replace selection",
            "replace action is present",
        )?;
        check_eq(panel.insert_label.as_str(), "Insert below", "insert action is present")?;
        check_eq(panel.copy_label.as_str(), "Copy", "copy action is present")?;
        check_eq(panel.discard_label.as_str(), "Discard", "discard action is present")?;
        check_eq(panel.data_view.as_str(), "original", "the narrow sheet starts on the original")?;
    }
    run.panel_action("view-proposed");
    check_eq(
        run.pane().map(|panel| panel.data_view.as_str()),
        Some("proposed"),
        "the narrow sheet reverses to the proposal",
    )?;
    run.panel_action("view-original");
    check_eq(
        run.pane().map(|panel| panel.data_view.as_str()),
        Some("original"),
        "the narrow sheet reverses back to the original",
    )?;
    check_eq(run.save_calls.len(), 0, "opening the sheet does not save")?;
    check(
        run.article_text().contains("batatas maduras"),
        "opening the sheet does not mutate",
    )
}

#[test]
fn replace_selection_changes_exact_range_once() -> Result<(), String> {
    let mut run = ImproveModel::scenario(false);
    open_review(&mut run)?;
    run.panel_action("replace");
    check_eq(
        run.article_text(),
        format!("Receita de batatas.Colha {PROPOSAL} maduras."),
        "only the second match is replaced",
    )?;
    check_eq(run.save_calls.len(), 1, "an accepted change saves once")?;
    check_eq(run.save_calls[0].id.as_str(), "d1", "the captured document is saved")?;
    check(
        run.save_calls[0].markup.contains(PROPOSAL),
        "the saved markup contains the replacement",
    )?;
    check(run.pane().is_none(), "the sheet closes after apply")?;
    check_eq(run.hint_text(), None, "the hint closes after apply")?;
    let again = run.apply();
    check_eq(again.ok, false, "a replayed apply is refused")?;
    check_eq(again.reason.as_str(), "used", "the replay is reported as used")?;
    check_eq(run.save_calls.len(), 1, "the replay does not save again")
}

#[test]
fn native_insert_text_command_is_used_for_replace() -> Result<(), String> {
    let mut run = ImproveModel::scenario(true);
    open_review(&mut run)?;
    run.panel_action("replace");
    check_eq(run.undoCalls.len(), 1, "apply issues one undoable command")?;
    check_eq(
        run.undoCalls[0].command.as_str(),
        "insertText",
        "the command is a text insertion",
    )?;
    check_eq(
        run.undoCalls[0].text.as_str(),
        PROPOSAL,
        "the command carries the proposal",
    )?;
    check_eq(
        run.article_text(),
        format!("Receita de batatas.Colha {PROPOSAL} maduras."),
        "the native path replaces only the range",
    )?;
    check_eq(run.save_calls.len(), 1, "the native path saves once")
}

#[test]
fn insert_below_adds_paragraph_and_keeps_original() -> Result<(), String> {
    let mut run = ImproveModel::scenario(false);
    open_review(&mut run)?;
    run.panel_action("insert");
    check_eq(run.paragraph_count(), 3, "a new paragraph is added")?;
    check_eq(
        run.paragraph_text(2),
        PROPOSAL.to_string(),
        "the proposal is inserted below",
    )?;
    check(
        run.article_text().contains("Colha batatas maduras."),
        "the selected text is kept",
    )?;
    check_eq(run.save_calls.len(), 1, "insert saves once")
}

#[test]
fn discard_and_copy_never_mutate_or_save() -> Result<(), String> {
    let mut run = ImproveModel::scenario(false);
    open_review(&mut run)?;
    run.panel_action("discard");
    check(run.pane().is_none(), "the sheet is dismissed")?;
    check_eq(run.hint_text(), None, "the hint is dismissed")?;
    check_eq(run.save_calls.len(), 0, "discard never saves")?;
    check(
        run.article_text().contains("Colha batatas maduras."),
        "discard never mutates",
    )?;

    let mut run = ImproveModel::scenario(false);
    open_review(&mut run)?;
    check(run.copy(), "copy is available")?;
    check_eq(
        run.copies.first().map(String::as_str),
        Some(PROPOSAL),
        "the proposal is copied",
    )?;
    check(
        run.article_text().contains("Colha batatas maduras."),
        "copy never mutates",
    )?;
    check_eq(run.save_calls.len(), 0, "copy never saves")?;
    check_eq(
        run.pane().map(|panel| panel.status.as_str()),
        Some("Copied."),
        "copy reports success",
    )
}

#[test]
fn stale_deleted_moved_readonly_and_revision_targets_refuse_apply() -> Result<(), String> {
    let edited = refused(|fixture| fixture.edit_selection())?;
    let changed = match edited.pane() {
        Some(panel) => panel.status.contains("changed"),
        None => false,
    };
    check(changed, "the status explains the stale target")?;

    refused(|fixture| fixture.remove_article())?;
    refused(|fixture| fixture.move_to("d2"))?;

    let readonly = refused(|fixture| fixture.set_read_only(true))?;
    let read_only_status = match readonly.pane() {
        Some(panel) => panel.status.contains("read-only"),
        None => false,
    };
    check(read_only_status, "the status explains read-only")?;

    refused(|fixture| fixture.bump_revision("8"))?;
    Ok(())
}
