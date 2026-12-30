use super::support::OrAssert;
use super::shared_draft_model::{
    DraftState, Editor, MemoryStorage, BASE_NOW, DEFAULT_TTL_MS, OLD_BODY,
};
use super::support::{regex, require_match, require_text, suite};
use serde_json::{json, Value};
use std::rc::Rc;

const DOC_ID: &str = "doc-3769";
const OLD_TITLE: &str = "Before disconnect";
const NEW_TITLE: &str = "Renamed while offline";
const NEW_BODY: &str = "<p>Body survives</p>";

fn raw_key(doc_id: &str) -> String {
    format!("gb-offline-draft:docs:{doc_id}")
}

fn boot(
    local: Rc<std::cell::RefCell<MemoryStorage>>,
    scope: &str,
    old_title: &str,
    online: bool,
    fetch_ok: bool,
) -> Editor {
    Editor::boot(
        local,
        scope,
        old_title,
        DOC_ID,
        online,
        fetch_ok,
        BASE_NOW,
    )
}

fn boot_doc(
    local: Rc<std::cell::RefCell<MemoryStorage>>,
    scope: &str,
    old_title: &str,
    doc_id: &str,
    online: bool,
    fetch_ok: bool,
) -> Editor {
    Editor::boot(
        local,
        scope,
        old_title,
        doc_id,
        online,
        fetch_ok,
        BASE_NOW,
    )
}

fn parse_raw(local: &Rc<std::cell::RefCell<MemoryStorage>>, key: &str) -> Option<Value> {
    local
        .borrow()
        .get_item(key)
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
}

#[test]
fn source_keeps_title_with_scoped_draft_and_truthful_loss_copy() {
    let draft = suite("js/offline-draft.js");
    let isolation = suite("js/session-isolation.js");
    let save = suite("docs/modules/02_save.js");
    let conflict = suite("docs/modules/02a_save_conflict.js");

    require_text(&draft, "var PREFIX = \"gb-offline-draft:\";", "draft prefix");
    require_text(&draft, "var RECORD_VERSION = 2;", "record version");
    require_text(&draft, "var DEFAULT_TTL_MS = 7 * 24 * 60 * 60 * 1000;", "default ttl");
    require_text(&draft, "if (meta && typeof meta.title === \"string\") record.title = meta.title;", "draft stores title");
    require_text(&draft, "if (meta && typeof meta.baseTitle === \"string\") record.baseTitle = meta.baseTitle;", "draft stores base title");
    require_text(&draft, "if (!scopeIsCurrent()) return false;", "scope guard");
    require_text(&draft, "if (!capturedScope) return false;", "owner guard");
    require_text(&draft, "s.setItem(key(k), JSON.stringify(record));", "storage write");
    require_text(&draft, "} catch (_) { return false; }", "storage failure returns false");
    require_text(&draft, "if (legacyUnscoped(record)) return { state: \"legacy\" };", "legacy classification");
    require_text(&draft, "if (expiry && Date.now() > expiry) {", "expiry removal");
    require_text(&draft, "if (record.s !== readerScope()) return { state: \"other-user\" };", "identity classification");
    require_text(&draft, "loadState: loadState,", "loadState exported");

    require_text(&isolation, "\"gb-offline-draft:\",", "draft prefix is sensitive");
    require_text(&isolation, "function identityOf(user) {", "identity scope builder");
    require_text(&isolation, "return parts.join(\"|\");", "scope uses pipe separator");
    require_text(&isolation, "function writeAllowed(capturedScope) {", "write scope guard");

    require_match(
        &save,
        r"function scheduleSave\(id, content\)[\s\S]*?arguments\.length > 2 \? arguments\[2\] : undefined",
        "scheduleSave accepts pending title",
    );
    require_text(&save, "var baseTitle = docsServerTitle(docId);", "base title captured");
    require_text(&save, "entry.baseTitle = baseTitle;", "conflict baseline stored");
    require_text(&save, "entry.title === undefined ? \"/api/docs/autosave\" : \"/api/docs/save\"", "title-aware endpoint");
    require_text(&save, "if (restoreTitle && typeof draft.baseTitle === \"string\" && draft.baseTitle) {", "baseTitle compared on restore");
    require_text(&save, "if (serverTitle !== undefined && serverTitle !== draft.baseTitle) restoreTitle = false;", "newer server title wins");
    require_text(&save, "if (restoreTitle) scheduleSave(docId, article.innerHTML, draft.title);", "restore schedules title");
    require_text(&save, "else scheduleSave(docId, article.innerHTML);", "legacy restore stays body-only");
    require_text(&save, "if (restoreTitle) applyDraftTitle(docId, draft.title);", "restore updates title surfaces");
    require_text(&save, "conflictKept = window.GBOfflineDraft.save(docDraftKey(docId), body, conflictMeta) === true;", "conflict draft keeps meta");
    require_text(&save, "conflictMeta.title = entry.title;", "conflict meta title");
    require_text(&save, "conflictMeta.baseTitle = entry.baseTitle;", "conflict meta base title");
    require_text(&save, "docs-save-draft-lost", "lost draft key");
    require_text(&save, "Save failed — changes were not saved and no local copy could be kept", "truthful loss copy");
    require_text(&save, "docs-save-version-warning", "conflict warning key");
    require_text(&save, "Another editor saved first — your draft is still kept", "conflict kept copy");
    require_text(&save, "docs-save-draft-kept", "draft kept key");
    require_text(&save, "Save failed — draft kept locally", "draft kept copy");
    require_match(
        &save,
        r"if \(!conflictKept\) \{[\s\S]*?entry\.failed = true;[\s\S]*?docs-save-draft-lost",
        "refused conflict draft reports loss",
    );
    require_text(&conflict, "function docsSendSave(docId, entry, localBody, url) {", "conditional sender");
    require_text(&conflict, "guard.reconcile(docId, entry, localBody, docsLoadRemoteDoc)", "reconcile path");
    require_text(&conflict, "if (!guard || attempt >= guard.MAX_RETRIES) {", "retry cap");
}

#[test]
fn wiring_plain_load_deep_link_and_swap_run_draft_check() {
    let boot_source = suite("docs/modules/00_boot.js");
    let init_source = suite("docs/modules/99_init.js");
    let swap_source = suite("docs/docs-export-helpers.js");
    require_text(&boot_source, "checkDocDraftOnLoad();", "plain load runs draft check");
    require_text(&init_source, "checkDocDraftOnLoad();", "deep link runs draft check");
    assert!(
        regex(r"afterSwap[\s\S]*checkDocDraftOnLoad").is_match(&swap_source),
        "htmx swap still runs draft check"
    );
    require_text(&suite("docs/modules/02_save.js"), "function checkDocDraftOnLoad()", "draft check implementation");
}

#[test]
fn rename_offline_then_restore_recovers_body_and_title_together() {
    let local = MemoryStorage::shared();
    let mut first = boot(local.clone(), "o1|u1", OLD_TITLE, false, false);
    first.schedule_and_flush(DOC_ID, OLD_BODY, Some(NEW_TITLE));
    let after_rename = parse_raw(&local, &raw_key(DOC_ID)).or_assert("draft after rename");
    assert_eq!(after_rename.get("title").and_then(Value::as_str), Some(NEW_TITLE));
    assert_eq!(after_rename.get("c").and_then(Value::as_str), Some(OLD_BODY));

    first.schedule_and_flush(DOC_ID, NEW_BODY, None);
    let stored = parse_raw(&local, &raw_key(DOC_ID)).or_assert("draft after body edit");
    assert_eq!(stored.get("c").and_then(Value::as_str), Some(NEW_BODY), "draft keeps edited body");
    assert_eq!(stored.get("title").and_then(Value::as_str), Some(NEW_TITLE), "draft keeps pending rename");
    assert_eq!(stored.get("baseTitle").and_then(Value::as_str), Some(OLD_TITLE), "draft remembers starting title");
    assert_eq!(stored.get("s").and_then(Value::as_str), Some("o1|u1"), "draft identity-scoped");
    assert_eq!(first.title_value, OLD_TITLE, "instance 1 did not persist title server-side");

    let mut second = boot(local.clone(), "o1|u1", OLD_TITLE, true, true);
    second.restore_doc_draft();
    second.flush_doc_save(DOC_ID);
    assert_eq!(second.article_html, NEW_BODY, "restore recovers body");
    assert_eq!(second.title_value, NEW_TITLE, "restore shows renamed title");
    assert_ne!(second.title_value, OLD_TITLE, "old title not shown after restore");
    assert_eq!(second.row_text, NEW_TITLE, "restore updates list title");
    assert_eq!(second.view_title, NEW_TITLE, "restore updates view title");
    assert_eq!(second.fetches.len(), 1, "restore saves once");
    let fetch = &second.fetches[0];
    assert_eq!(fetch.url, "/api/docs/save", "restore uses title-aware endpoint");
    assert_eq!(fetch.body.get("id").and_then(Value::as_str), Some(DOC_ID));
    assert_eq!(fetch.body.get("content").and_then(Value::as_str), Some(NEW_BODY));
    assert_eq!(fetch.body.get("title").and_then(Value::as_str), Some(NEW_TITLE));
    assert_ne!(fetch.body.get("title").and_then(Value::as_str), Some(OLD_TITLE));
    assert!(local.borrow().get_item(&raw_key(DOC_ID)).is_none(), "successful restore clears draft");
}

#[test]
fn legacy_body_only_draft_restores_body_without_inventing_rename() {
    let local = MemoryStorage::shared();
    let mut seed = boot(local.clone(), "o1|u1", "Legacy title", false, false);
    assert!(seed.draft_save("docs:legacy", "<p>Legacy body</p>", None, None));
    let raw = parse_raw(&local, &raw_key("legacy")).or_assert("legacy raw");
    assert!(raw.get("title").is_none(), "legacy record has no fabricated title");

    let mut app = boot_doc(local.clone(), "o1|u1", "Legacy title", "legacy", true, true);
    app.restore_doc_draft();
    app.flush_doc_save("legacy");
    assert_eq!(app.article_html, "<p>Legacy body</p>", "legacy body restored");
    assert_eq!(app.title_value, "Legacy title", "legacy draft invents no rename");
    assert_eq!(app.fetches[0].url, "/api/docs/autosave", "legacy stays body-only path");
    assert!(app.fetches[0].body.get("title").is_none(), "legacy restore sends no title");
}

#[test]
fn titles_stay_with_their_document_ids() {
    let local = MemoryStorage::shared();
    let mut seed = boot(local.clone(), "o1|u1", "A before", false, false);
    assert!(seed.draft_save("docs:doc-a", "<p>A body</p>", Some("A renamed"), None));
    assert!(seed.draft_save("docs:doc-b", "<p>B body</p>", Some("B renamed"), None));
    let mut app = boot_doc(local.clone(), "o1|u1", "B before", "doc-b", true, true);
    app.restore_doc_draft();
    app.flush_doc_save("doc-b");
    assert_eq!(app.title_value, "B renamed", "document B restores own title");
    assert!(!app.title_value.starts_with("A "), "document A title never appears in B");
    assert_eq!(app.article_html, "<p>B body</p>", "document B restores own body");
    assert!(local.borrow().get_item(&raw_key("doc-a")).is_some(), "document A draft untouched");
}

#[test]
fn newer_server_title_wins_over_stale_draft_title() {
    let local = MemoryStorage::shared();
    let mut seed = boot(local.clone(), "o1|u1", OLD_TITLE, false, false);
    assert!(seed.draft_save("docs:doc-3769", NEW_BODY, Some(NEW_TITLE), Some(OLD_TITLE)));
    let mut app = boot(local.clone(), "o1|u1", "Renamed by someone else", true, true);
    app.restore_doc_draft();
    app.flush_doc_save(DOC_ID);
    assert_eq!(app.title_value, "Renamed by someone else", "older draft does not replace newer rename");
    assert_eq!(app.fetches[0].body.get("content").and_then(Value::as_str), Some(NEW_BODY), "body still recovered");
    assert!(app.fetches[0].body.get("title").is_none(), "stale draft title not sent");
}

#[test]
fn identity_scope_still_protects_title_and_body() {
    let local = MemoryStorage::shared();
    let mut seed = boot(local.clone(), "o1|u1", OLD_TITLE, false, false);
    assert!(seed.draft_save("docs:doc-3769", NEW_BODY, Some(NEW_TITLE), None));
    let raw = parse_raw(&local, &raw_key("doc-3769")).or_assert("scoped draft");
    assert_eq!(raw.get("s").and_then(Value::as_str), Some("o1|u1"), "title and body share scope");
    assert_eq!(raw.get("title").and_then(Value::as_str), Some(NEW_TITLE));

    let mut other = boot(local.clone(), "o1|u2", OLD_TITLE, true, true);
    assert!(matches!(other.state_of("docs:doc-3769"), DraftState::OtherUser));
    assert!(other.draft_load("docs:doc-3769").is_none(), "another identity cannot read drafted title/body");
    other.restore_doc_draft();
    other.flush_doc_save(DOC_ID);
    assert!(other.fetches.is_empty(), "another identity restores nothing");
    assert_eq!(other.title_value, OLD_TITLE, "another identity keeps own title");
}

#[test]
fn quota_and_conflict_loss_store_nothing_and_report_not_saved() {
    let local = MemoryStorage::shared();
    local.borrow_mut().reject_writes = true;
    let mut first = boot(local.clone(), "o1|u1", OLD_TITLE, false, false);
    first.schedule_and_flush(DOC_ID, NEW_BODY, Some(NEW_TITLE));
    assert!(local.borrow().get_item(&raw_key(DOC_ID)).is_none(), "quota-rejected write keeps no draft");
    assert!(!first.banner_visible(), "quota-rejected write raises no kept-draft banner");
    assert!(
        !first.status_text.contains("draft kept") && first.status_text.contains("not saved"),
        "quota-rejected write reports loss: {}",
        first.status_text
    );

    let mut second = boot(local.clone(), "o1|u1", OLD_TITLE, true, true);
    second.check_doc_draft_on_load();
    assert!(!second.banner_visible(), "full store leaves no prompt");
    assert_eq!(second.title_value, OLD_TITLE, "server title kept");
    assert_eq!(second.article_html, OLD_BODY, "server body kept");

    let conflict_local = MemoryStorage::shared();
    conflict_local.borrow_mut().reject_writes = true;
    let mut conflict = boot(conflict_local.clone(), "o1|u1", OLD_TITLE, true, true);
    conflict.guard_mismatch = true;
    conflict.schedule_and_flush(DOC_ID, NEW_BODY, Some(NEW_TITLE));
    assert!(conflict_local.borrow().get_item(&raw_key(DOC_ID)).is_none(), "refused conflict stores nothing");
    assert!(conflict.docs_writes.contains_key(DOC_ID), "refused conflict stays queued");
    assert!(
        !conflict.status_text.contains("still kept") && conflict.status_text.contains("not saved"),
        "refused conflict reports loss: {}",
        conflict.status_text
    );
}

#[test]
fn plain_load_offers_restore_once_and_duplicate_click_saves_once() {
    let local = MemoryStorage::shared();
    let mut seed = boot(local.clone(), "o1|u1", OLD_TITLE, false, false);
    assert!(seed.draft_save(
        &format!("docs:{DOC_ID}"),
        NEW_BODY,
        Some(NEW_TITLE),
        Some(OLD_TITLE)
    ));
    let mut app = boot(local.clone(), "o1|u1", OLD_TITLE, true, true);
    app.check_doc_draft_on_load();
    app.check_doc_draft_on_load();
    assert!(app.banner_visible(), "plain load shows recovery prompt");
    assert_eq!(app.banner_buttons().len(), 1, "plain load offers exactly one Restore");
    assert!(!app.banner_text().contains(NEW_BODY), "prompt does not leak draft body");
    assert!(!app.banner_text().contains(NEW_TITLE), "prompt does not leak pending rename");

    app.banner_click();
    app.banner_click();
    app.flush_doc_save(DOC_ID);
    assert_eq!(app.article_html, NEW_BODY, "plain-load restore applies body");
    assert_eq!(app.title_value, NEW_TITLE, "plain-load restore applies rename");
    assert_eq!(app.fetches.len(), 1, "duplicate Restore only saves once");
    assert_eq!(app.fetches[0].url, "/api/docs/save", "restore keeps title-aware endpoint");
    assert_eq!(app.fetches[0].body.get("id").and_then(Value::as_str), Some(DOC_ID));
    assert!(local.borrow().get_item(&raw_key(DOC_ID)).is_none(), "successful restore clears draft");
    assert!(!app.banner_visible(), "sticky banner disappears after restore");
    app.check_doc_draft_on_load();
    assert!(!app.banner_visible(), "settled restore does not prompt again");
}

#[test]
fn unavailable_drafts_are_explained_without_content_or_restore() {
    let local = MemoryStorage::shared();
    let mut seed = boot(local.clone(), "o1|u1", OLD_TITLE, false, false);
    assert!(seed.draft_save(&format!("docs:{DOC_ID}"), NEW_BODY, Some(NEW_TITLE), None));
    let mut other = boot(local.clone(), "o1|u2", OLD_TITLE, true, true);
    other.check_doc_draft_on_load();
    assert!(!other.banner_visible(), "another identity not acknowledged");
    assert_eq!(other.banner_buttons().len(), 0, "another identity gets no Restore");
    assert!(other.draft_load(&format!("docs:{DOC_ID}")).is_none(), "another identity cannot read content");
    other.restore_doc_draft();
    other.flush_doc_save(DOC_ID);
    assert!(other.fetches.is_empty(), "another identity restores nothing");

    let legacy_local = MemoryStorage::shared();
    let legacy_record = json!({"v": 2, "t": BASE_NOW, "c": "<p>Legacy secret</p>"});
    assert!(legacy_local
        .borrow_mut()
        .set_item(&raw_key("legacy-explain"), &legacy_record.to_string()));
    let mut legacy = boot_doc(legacy_local.clone(), "o1|u1", "Legacy title", "legacy-explain", true, true);
    legacy.check_doc_draft_on_load();
    assert!(legacy.banner_visible(), "legacy draft explained");
    assert!(legacy.banner_text().contains("older version"), "legacy reason named: {}", legacy.banner_text());
    assert!(!legacy.banner_text().contains("Legacy secret"), "legacy explanation never renders body");
    assert_eq!(legacy.banner_buttons().len(), 0, "legacy draft offers no Restore");

    let expired_local = MemoryStorage::shared();
    let expired_record = json!({
        "v": 2,
        "t": BASE_NOW - 8 * 24 * 60 * 60 * 1000,
        "c": "<p>Expired secret</p>",
        "s": "o1|u1"
    });
    assert!(expired_local
        .borrow_mut()
        .set_item(&raw_key("expired-explain"), &expired_record.to_string()));
    let mut expired = boot_doc(expired_local.clone(), "o1|u1", "Expired title", "expired-explain", true, true);
    expired.check_doc_draft_on_load();
    assert!(expired.banner_visible(), "expired draft explained");
    assert!(expired.banner_text().contains("expired"), "expired reason named: {}", expired.banner_text());
    assert!(!expired.banner_text().contains("Expired secret"), "expired explanation never renders body");
    assert!(expired_local.borrow().get_item(&raw_key("expired-explain")).is_none(), "expired draft removed");
    assert_eq!(expired.banner_buttons().len(), 0, "expired draft offers no Restore");
    assert_eq!(DEFAULT_TTL_MS, 7 * 24 * 60 * 60 * 1000);
}
