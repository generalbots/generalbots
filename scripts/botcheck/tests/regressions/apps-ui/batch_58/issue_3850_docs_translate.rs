use super::support::require_text;
use super::translate_model::TranslateEnv;
use serde_json::json;

#[test]
fn translate_cancel_during_generation_discards_late_result() {
    let mut env = TranslateEnv::new("<p>Preço 42</p>");
    env.translate_start("English");
    assert_eq!(env.translate_calls().len(), 1, "translation request starts");
    env.close_translate_modal();
    env.html = "<p>Preço 99</p>".to_string();
    env.resolve_translation(
        0,
        json!({"result": "success", "content": "<p>Price 42</p>"}),
    );
    assert_eq!(env.html, "<p>Preço 99</p>", "corrected article survives late response");
    assert_eq!(env.translated_saves().len(), 0, "stale translation never autosaved");
    assert_eq!(env.input_events, 0, "no synthetic input follows Cancel");
    assert_eq!(env.snapshots.len(), 0, "no collaboration snapshot taken");
    assert_eq!(
        env.last_status(),
        "Translation cancelled. Your text was kept.",
        "cancel must be announced"
    );
}

#[test]
fn translate_cancel_during_initial_save_prevents_translation_request() {
    let mut env = TranslateEnv::new("<p>Preço 42</p>");
    env.hold_saves = true;
    env.translate_start("English");
    assert_eq!(env.translate_calls().len(), 0, "translation waits for history seed");
    env.translate_cancel();
    env.html = "<p>Preço 99</p>".to_string();
    env.release_save();
    assert_eq!(
        env.translate_calls().len(),
        0,
        "cancelled operation must not issue translation request"
    );
    assert_eq!(env.html, "<p>Preço 99</p>", "edit made during save kept");
    assert_eq!(env.translated_saves().len(), 0, "no translated content saved");
    assert_eq!(env.snapshots.len(), 0, "no snapshot taken");
}

#[test]
fn translate_successful_result_is_proposal_then_applies_once() {
    let mut env = TranslateEnv::new("<p>Preço 42</p>");
    env.selection_end = 5;
    env.translate_start("English");
    env.resolve_translation(
        0,
        json!({"result": "success", "content": "<p>Price 42</p>"}),
    );
    assert_eq!(env.html, "<p>Preço 42</p>", "receiving proposal must not replace article");
    assert_eq!(env.translated_saves().len(), 0, "receiving proposal must not autosave");
    assert_eq!(env.snapshots.len(), 0, "receiving proposal must not snapshot");
    assert!(env.modal_html.contains("translate-review"), "proposal review visible");
    assert!(env.modal_html.contains("translate-apply"), "review offers Apply");
    assert!(env.modal_html.contains("translate-discard"), "review offers Discard");
    assert_eq!(env.last_status(), "Translation ready for review.", "review announced politely");

    let applied = env.translate_apply();
    assert!(applied, "Apply must succeed");
    assert_eq!(env.html, "<p>Price 42</p>", "Apply writes proposal");
    assert_eq!(env.translated_saves().len(), 1, "Apply autosaves translated content once");
    assert_eq!(env.snapshots.len(), 1, "Apply takes one collaboration snapshot");
    assert_eq!(env.snapshots[0]["content"], "<p>Price 42</p>", "snapshot carries applied content");
    assert_eq!(env.input_events, 1, "Apply emits one input event");
    assert_eq!(env.caret_calls.len(), 1, "Apply restores captured selection");
    assert_eq!(env.caret_calls[0], 5, "restored caret keeps captured offset");
    assert_eq!(env.last_status(), "Translated to English", "Apply reports success");
    assert_eq!(env.modal_html, "", "dialog closes after applying");

    let writes = env.calls.len();
    let second = env.translate_apply();
    assert!(!second, "second Apply is no-op");
    assert_eq!(env.calls.len(), writes, "second Apply must not write again");
}

#[test]
fn translate_edit_or_revision_change_makes_apply_refuse() {
    let mut env = TranslateEnv::new("<p>Preço 42</p>");
    env.translate_start("English");
    env.resolve_translation(
        0,
        json!({"result": "success", "content": "<p>Price 42</p>"}),
    );
    env.html = "<p>Preço 99</p>".to_string();
    let applied = env.translate_apply();
    assert!(!applied, "Apply must refuse stale proposal");
    assert_eq!(env.html, "<p>Preço 99</p>", "newer edit survives");
    assert_eq!(env.translated_saves().len(), 0, "refused Apply must not autosave");
    assert_eq!(env.snapshots.len(), 0, "refused Apply must not snapshot");
    assert_eq!(
        env.last_status(),
        "The document changed. Generate a new translation.",
        "staleness explained"
    );

    let mut revision = TranslateEnv::new("<p>Preço 42</p>");
    revision.revision = Some(7);
    revision.translate_start("English");
    revision.resolve_translation(
        0,
        json!({"result": "success", "content": "<p>Price 42</p>"}),
    );
    revision.revision = Some(8);
    assert!(!revision.translate_apply(), "Apply must honour revision snapshot");
    assert_eq!(revision.html, "<p>Preço 42</p>", "article must not be replaced");
    assert_eq!(revision.translated_saves().len(), 0, "stale revision must not autosave");
}

#[test]
fn translate_document_switch_and_late_response_are_scoped() {
    let mut switched = TranslateEnv::new("<p>Preço 42</p>");
    switched.translate_start("English");
    switched.switch_article("<p>Outro documento</p>", "d2");
    switched.resolve_translation(
        0,
        json!({"result": "success", "content": "<p>Price 42</p>"}),
    );
    assert_eq!(switched.html, "<p>Outro documento</p>", "new document stays untouched");
    assert_eq!(switched.translated_saves().len(), 0, "document swap must not autosave old translation");
    assert_eq!(switched.snapshots.len(), 0, "document swap must not snapshot");
    assert_eq!(
        switched.last_status(),
        "The document changed. Generate a new translation.",
        "stale result explained"
    );

    let mut racing = TranslateEnv::new("<p>Preço 42</p>");
    racing.translate_start("English");
    racing.translate_start("Spanish");
    assert_eq!(racing.translate_calls().len(), 2, "newer operation starts its own request");
    racing.resolve_translation(
        0,
        json!({"result": "success", "content": "<p>Price 42</p>"}),
    );
    assert!(racing.modal_html.contains("translate-status"), "newer dialog stays open");
    assert_eq!(racing.html, "<p>Preço 42</p>", "stale result must not touch article");
    racing.resolve_translation(
        1,
        json!({"result": "success", "content": "<p>Precio 42</p>"}),
    );
    assert!(racing.modal_html.contains("translate-review"), "newer review renders");
    assert!(racing.translate_apply());
    assert_eq!(racing.html, "<p>Precio 42</p>", "only newer proposal may be applied");
}

#[test]
fn translate_unavailable_result_never_offers_apply() {
    let mut env = TranslateEnv::new("<p>Preço 42</p>");
    env.translate_start("English");
    env.resolve_translation(
        0,
        json!({"result": "unavailable", "error": "LLM 429", "content": "<p>Price 42</p>"}),
    );
    assert_eq!(env.html, "<p>Preço 42</p>", "unavailable result must not replace article");
    assert!(!env.modal_html.contains("translate-review"), "no review may be offered");
    assert!(!env.modal_html.contains("id=\"translate-apply\""), "no apply control may be offered");
    assert_eq!(env.translated_saves().len(), 0, "unavailable result must not autosave");
    assert_eq!(env.snapshots.len(), 0, "unavailable result must not snapshot");
    assert_eq!(env.last_status(), "Translation unavailable", "failure must be explicit");
}

#[test]
fn translate_source_scopes_requests_and_commits_as_proposal() {
    let source = super::support::suite("docs/modules/17_translate.js");
    require_text(&source, "var DOCS_TRANSLATE_SEQ = 0;", "translate sequence guard");
    require_text(&source, "function docsTranslateIsCurrent(op)", "current request check");
    require_text(&source, "function docsTranslateIsFresh(op)", "fresh snapshot check");
    require_text(&source, "function docsTranslateDiscard(op)", "cancellation helper");
    require_text(&source, "article.__gbEditorRevision", "revision snapshot check");
    require_text(&source, "\"/api/docs/ai/translate\"", "translation endpoint");
    require_text(&source, "if (!docsTranslateIsCurrent(op)) return { ok: false, cancelled: true };", "cancel checked after initial save");
    require_text(&source, "op.proposal = { html: result.html };", "successful result stays proposal");
    require_text(&source, "function docsTranslateRestoreSelection(op)", "selection restoration");
    require_text(&source, "window.GBCollabVersions.snapshot({", "collaboration snapshot");
    require_text(&source, "\"Translation cancelled. Your text was kept.\"", "cancel copy");
    require_text(&source, "\"The document changed. Generate a new translation.\"", "stale copy");
    require_text(&source, "\"Translation ready for review.\"", "review copy");
    require_text(&source, "\"Translation unavailable\"", "unavailable copy");
    require_text(&source, "function translateApply()", "apply entry");
    require_text(&source, "function translateCancel()", "cancel entry");
}
