use crate::apps_ui::batch_59::folder_root::docs_model::{replay_html, DocsRun};
use crate::apps_ui::batch_59::folder_root::support::{plain_text, require_match, require_text, suite, between};

fn assert_complete_replace(run: &DocsRun, original_html: &str, label: &str) {
    assert_eq!(run.edits.len(), 1, "{label}: exactly one collaboration edit");
    let edit = &run.edits[0];
    assert_eq!(edit.position, 0, "{label}: replacement starts at position 0");
    assert_eq!(
        edit.remove_length,
        crate::apps_ui::batch_59::folder_root::support::js_len(&plain_text(original_html)),
        "{label}: removeLength covers complete pre-image"
    );
    assert_eq!(edit.format.as_deref(), Some("html"), "{label}: formatted-body replacement");
    assert_eq!(edit.content, run.article, "{label}: content is complete translated body");
    assert_eq!(
        edit.length,
        crate::apps_ui::batch_59::folder_root::support::js_len(&edit.content),
        "{label}: length is complete content length"
    );
    assert_eq!(
        replay_html(original_html, edit),
        run.article,
        "{label}: peer replay matches local article"
    );
    assert!(
        run.pending_replace.is_none(),
        "{label}: pending replacement consumed"
    );
}

#[test]
fn source_queues_one_complete_html_replace_transaction() {
    let translate = suite("docs/modules/17_translate.js");
    require_text(&translate, "function emitCompleteDocsReplace(replacement)", "complete replace fallback");
    require_text(&translate, "article.__docsPendingReplace = {", "pending replacement queued");
    require_text(&translate, "position: 0,", "replacement starts at zero");
    require_text(&translate, "html: article.innerHTML,", "complete body captured");
    require_text(&translate, "removeLength: previousText.length", "pre-image length captured");
    require_text(&translate, "docsTranslateApplyPendingReplace(article);", "pending replacement applied through editor");
    require_text(
        &translate,
        "if (typeof collab.isConnected === \"function\" && !collab.isConnected()) return false;",
        "disconnected collaborator receives no edit",
    );
    require_text(
        &translate,
        "content: replacement.html,",
        "edit carries complete formatted body",
    );
    require_text(&translate, "length: replacement.html.length,", "edit length matches body");
    require_text(&translate, "removeLength: replacement.removeLength,", "edit keeps pre-image length");
    require_text(&translate, "format: \"html\"", "formatted-body marker");
    require_match(
        &translate,
        r"body: JSON\.stringify\(\{ id: op\.docId, content: article\.innerHTML \}\)",
        "autosave writes translated body",
    );
    require_text(
        &translate,
        "setSaveStatus(\"Translated to \" + lang, false);",
        "success status still shown",
    );
    let apply = between(
        &translate,
        "function docsTranslateApplyPendingReplace(article) {",
        "async function docsTranslateCommit",
    );
    require_text(&apply, "article.__docsPendingReplace = null;", "fallback clears pending replacement");

    let editor = suite("docs/modules/03_editor.js");
    require_text(&editor, "var replacement = article.__docsPendingReplace || null;", "editor consumes pending replacement");
    require_text(&editor, "article.__docsPendingReplace = null;", "editor clears pending replacement");
    require_text(&editor, "} else if (replacement) {", "replacement branch before caret fallback");
    require_text(
        &editor,
        "window.GBCollab.debouncedTypingStart(replacement.position);",
        "one typing transaction",
    );
    require_text(&editor, "format: \"html\"", "editor emits formatted body event");
    require_text(&editor, "var delta = newLength - oldLength;", "ordinary caret fallback remains");
    require_text(
        &editor,
        "return { position: pos - delta, content: text.slice(pos - delta, pos), removeLength: 0 };",
        "ordinary insertion anchored after translated body",
    );

    let state = suite("docs/modules/01_state.js");
    require_text(&state, "function applyDeltaEdit(article, position, content, removeLength)", "text delta helper");
    let collab = suite("docs/modules/05_collab.js");
    require_text(&collab, "function docsApplyCollabEdit(article, msg)", "peer receive path");
    require_text(&collab, "if (msg.format === \"html\" && typeof msg.content === \"string\") {", "peer html branch");
    require_text(
        &collab,
        "article.innerHTML = typeof docsSanitizeHtml === \"function\" ? docsSanitizeHtml(msg.content) : \"\";",
        "peer swaps complete body",
    );
}

#[test]
fn equal_length_translation_emits_one_complete_replace_event() {
    let original = "<p>Preço 42</p>";
    let mut run = DocsRun::new(original, true, true);
    assert!(run.translate("English", "<p>Price 42</p>"), "translation succeeds");
    assert_eq!(plain_text(&run.article), "Price 42", "local article carries translation");
    assert_complete_replace(&run, original, "equal length");
    let saved = run.autosaves.last().cloned().unwrap_or_default();
    assert_eq!(saved, replay_html(original, &run.edits[0]), "autosave and peer replay agree");
}

#[test]
fn longer_translation_emits_one_complete_replace_not_partial_insertion() {
    let original = "<p>Preço 42</p>";
    let mut run = DocsRun::new(original, true, true);
    assert!(run.translate("English", "<p>Price is 42</p>"), "translation succeeds");
    assert_eq!(plain_text(&run.article), "Price is 42", "longer translation kept");
    assert_complete_replace(&run, original, "longer");
}

#[test]
fn shorter_translation_emits_one_complete_replace_not_partial_deletion() {
    let original = "<p>Preço do produto 42</p>";
    let mut run = DocsRun::new(original, true, true);
    assert!(run.translate("English", "<p>Preço 42</p>"), "translation succeeds");
    assert_eq!(plain_text(&run.article), "Preço 42", "shorter translation kept");
    assert_complete_replace(&run, original, "shorter");
}

#[test]
fn accented_emoji_multiparagraph_inline_mark_translation_replays_exactly() {
    let original = "<h1>Preço</h1><p>Olá <strong>mundo</strong> 😀</p>";
    let translated = "<h1>Price</h1><p>Hello <strong>world</strong> 😀</p>";
    let mut run = DocsRun::new(original, true, true);
    assert!(run.translate("English", translated), "translation succeeds");
    assert_complete_replace(&run, original, "formatted");
    assert!(run.edits[0].content.contains("😀"), "emoji survives emitted content");
    assert!(
        run.edits[0].content.contains("<strong>world</strong>"),
        "inline marks survive emitted body"
    );
    assert_eq!(
        replay_html(original, &run.edits[0]),
        run.article,
        "formatted replay keeps both blocks and mark"
    );
}

#[test]
fn empty_preimage_translates_into_complete_insertion_at_position_zero() {
    let mut run = DocsRun::new("", true, true);
    assert!(run.translate("English", "<p>Price 42</p>"), "translation succeeds");
    assert_complete_replace(&run, "", "empty pre-image");
    assert_eq!(run.edits[0].remove_length, 0, "empty pre-image removes nothing");
}

#[test]
fn host_without_editor_handler_still_emits_complete_replace() {
    let original = "<p>Preço 42</p>";
    let mut run = DocsRun::new(original, true, false);
    assert!(run.translate("English", "<p>Price is 42</p>"), "translation succeeds");
    assert_complete_replace(&run, original, "no editor handler");
}

#[test]
fn disconnected_collaborator_receives_no_edit_and_leaves_no_pending_replacement() {
    let mut run = DocsRun::new("<p>Preço 42</p>", false, true);
    assert!(run.translate("English", "<p>Price 42</p>"), "offline translation succeeds");
    assert_eq!(plain_text(&run.article), "Price 42", "local article carries translation");
    assert!(run.edits.is_empty(), "no edit emitted while disconnected");
    assert!(run.pending_replace.is_none(), "pending replacement cleared while disconnected");
    let last = run.statuses.last().cloned().unwrap_or_default();
    assert_eq!(last.0, "Translated to English", "success status still shown");
    assert!(!last.1, "success status is not an error");
}

#[test]
fn ordinary_input_after_translation_uses_caret_length_fallback() {
    let mut run = DocsRun::new("<p>Preço 42</p>", true, true);
    assert!(run.translate("English", "<p>Price 42</p>"), "translation succeeds");
    assert_eq!(run.edits.len(), 1, "translation emits one edit");
    let new_html = "<p>Price 42 extra</p>";
    run.article = new_html.to_string();
    let caret = crate::apps_ui::batch_59::folder_root::support::js_len(&plain_text(&run.article));
    run.set_caret(caret);
    run.ordinary_input(new_html);
    assert_eq!(run.edits.len(), 2, "ordinary input emits its own edit");
    let edit = &run.edits[1];
    assert_eq!(edit.remove_length, 0, "ordinary input does not reuse replacement");
    assert_eq!(edit.position, "Price 42".len(), "insertion anchored after translated body");
    assert_eq!(edit.content, " extra", "fallback carries typed run");
}
