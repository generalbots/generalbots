use super::support::{
    between, count_matches, read, require_text, sequence,
};

const STATE: &str = "botui/ui/suite/docs/modules/01_state.js";
const COLLAB: &str = "botui/ui/suite/docs/modules/05_collab.js";
const BOOT: &str = "botui/ui/suite/docs/modules/00_boot.js";

const MINT_START: &str = "function docsMintDocId() {";
const MARK_START: &str = "function docsMarkBlankDocUnsaved(article) {";
const IS_UNSAVED_START: &str = "function docsIsBlankDocUnsaved(article) {";
const CLEAR_START: &str = "function docsClearBlankDocUnsaved(article) {";
const ENSURE_START: &str = "function docsEnsureArticleDocId(article) {";
const ENSURE_END: &str = "function $(s, r) {";
const RENDER_START: &str = "function renderedDocId() {";
const RENDER_END: &str = "function collabUrl(id) {";
const SYNC_START: &str = "function sync() {";
const SYNC_END: &str = "function scheduleSync() {";
const PERSIST_START: &str = "function markActiveDocPersisted() {";
const PERSIST_END: &str = "function processHtmx(host) {";
const SAVE_TITLE_START: &str = "function saveTitle() {";
const SAVE_TITLE_END: &str = "function startBlank() {";
const START_BLANK_START: &str = "function startBlank() {";
const START_BLANK_END: &str = "function docsRefreshSidebar() {";
const REFRESH_START: &str = "function docsRefreshSidebar() {";
const REFRESH_END: &str = "window.docsRefreshSidebar = docsRefreshSidebar;";

fn contains(rel: &str, needle: &str, label: &str) {
    let src = read(rel);
    require_text(&src, needle, &format!("{label} in {rel}"));
}

#[test]
fn unsaved_flag_is_set_only_at_single_uuid_mint_point() {
    let state = read(STATE);
    let collab = read(COLLAB);
    let boot = read(BOOT);

    contains(STATE, MINT_START, "UUID minter is shipped");
    contains(STATE, MARK_START, "blank-doc flag setter is shipped");
    contains(STATE, IS_UNSAVED_START, "blank-doc flag reader is shipped");
    contains(STATE, CLEAR_START, "blank-doc flag clearer is shipped");
    contains(STATE, ENSURE_START, "article id helper is shipped");
    contains(BOOT, START_BLANK_START, "blank-start path is shipped");

    let mint = between(&state, MINT_START, MARK_START, "docsMintDocId");
    require_text(&mint, "crypto.randomUUID()", "the mint point produces a real UUID");
    assert_eq!(
        count_matches(&state, "crypto.randomUUID()"),
        1,
        "exactly one UUID mint expression"
    );

    let mark = between(&state, MARK_START, IS_UNSAVED_START, "blank-doc flag setter");
    require_text(&mark, "if (!article || !article.dataset) return;", "setter rejects a missing article");
    require_text(&mark, "article.dataset.docsUnsaved = \"1\";", "setter writes the transient flag");
    sequence(
        &mark,
        &[
            "if (!article || !article.dataset) return;",
            "article.dataset.docsUnsaved = \"1\";",
        ],
        "flag setter order: guard, then write",
    );
    assert_eq!(
        count_matches(&state, "article.dataset.docsUnsaved = \"1\";"),
        1,
        "the flag is written exactly once in the state module"
    );

    let reader = between(&state, IS_UNSAVED_START, CLEAR_START, "blank-doc flag reader");
    require_text(
        &reader,
        "article.dataset.docsUnsaved === \"1\"",
        "reader checks the exact flag value",
    );

    let ensure = between(&state, ENSURE_START, ENSURE_END, "docsEnsureArticleDocId");
    require_text(
        &ensure,
        "var id = article.dataset.docId || \"\";",
        "existing article id is read first",
    );
    require_text(&ensure, "if (!id || id === \"current\") {", "mint is gated on an absent/placeholder id");
    let mint_branch = between(
        &ensure,
        "if (!id || id === \"current\") {",
        "return id;",
        "mint branch",
    );
    require_text(&mint_branch, "id = docsMintDocId();", "mint branch calls the UUID minter");
    require_text(&mint_branch, "article.dataset.docId = id;", "mint branch stores the new id");
    require_text(&mint_branch, "docsMarkBlankDocUnsaved(article);", "mint branch flags the new id unsaved");
    sequence(
        &mint_branch,
        &[
            "id = docsMintDocId();",
            "article.dataset.docId = id;",
            "docsMarkBlankDocUnsaved(article);",
        ],
        "mint order: generate id, store it, flag it unsaved",
    );
    sequence(
        &ensure,
        &[
            "var id = article.dataset.docId || \"\";",
            "if (!id || id === \"current\") {",
            "id = docsMintDocId();",
            "docsMarkBlankDocUnsaved(article);",
            "return id;",
        ],
        "existing id skips the flag; only a minted id is flagged before return",
    );
    assert_eq!(count_matches(&state, "docsMarkBlankDocUnsaved(article);"), 1,
        "exactly one flag-set call, inside the mint branch");
    assert_eq!(count_matches(&state, "docsMarkBlankDocUnsaved("), 2,
        "one definition plus one call — no second marking site");
    assert_eq!(count_matches(&collab, "docsMarkBlankDocUnsaved("), 0, "collab never writes the flag");
    assert_eq!(count_matches(&boot, "docsMarkBlankDocUnsaved("), 0, "boot never writes the flag");

    // The legacy comment ("flags a freshly minted id as unsaved") was later
    // removed from 00_boot.js; the call itself is asserted.
    let start_blank = between(&boot, START_BLANK_START, START_BLANK_END, "startBlank");
    require_text(
        &start_blank,
        "docsEnsureArticleDocId(article);",
        "blank start mints and flags the new id",
    );
}

#[test]
fn rendered_doc_id_refuses_flagged_blank_doc_so_sync_opens_no_socket() {
    let collab = read(COLLAB);

    contains(COLLAB, RENDER_START, "renderedDocId is shipped");
    contains(COLLAB, SYNC_START, "sync is shipped");
    contains(COLLAB, "gb.connect(opts);", "a collab connection is shipped");
    contains(
        COLLAB,
        "docsIsBlankDocUnsaved(article)",
        "the flag reader is referenced by collab",
    );

    let render = between(&collab, RENDER_START, RENDER_END, "renderedDocId");
    require_text(
        &render,
        "document.querySelector(\"article[contenteditable]\")",
        "id is read from the editable article",
    );
    require_text(
        &render,
        "var id = article && article.dataset ? article.dataset.docId : \"\";",
        "data-doc-id is the id source",
    );
    require_text(
        &render,
        "if (id && typeof docsIsBlankDocUnsaved === \"function\" && docsIsBlankDocUnsaved(article)) return \"\";",
        "a flagged blank doc returns no id at all",
    );
    require_text(
        &render,
        "if (!id || id === \"current\" || !/^[A-Za-z0-9_.-]+$/.test(id)) return \"\";",
        "the pre-existing placeholder/format guard is still present",
    );
    require_text(
        &render,
        "return id;",
        "only an unflagged, validated id is returned",
    );
    sequence(
        &render,
        &[
            "document.querySelector(\"article[contenteditable]\")",
            "var id = article && article.dataset ? article.dataset.docId : \"\";",
            "if (id && typeof docsIsBlankDocUnsaved === \"function\" && docsIsBlankDocUnsaved(article)) return \"\";",
            "if (!id || id === \"current\" || !/^[A-Za-z0-9_.-]+$/.test(id)) return \"\";",
            "return id;",
        ],
        "render order: read id, reject flagged blank doc, reject placeholders, return id",
    );
    assert!(
        !render.contains("return \"current\""),
        "'current' is never returned as an id"
    );

    let sync = between(&collab, SYNC_START, SYNC_END, "sync");
    require_text(
        &sync,
        "var id = renderedDocId();",
        "sync derives its id from the guarded extractor",
    );
    require_text(
        &sync,
        "if (!id || id === currentDocId) return;",
        "empty id is a no-op",
    );
    require_text(
        &sync,
        "var hadConnection = !!currentDocId;",
        "connect-once branch is keyed on prior id",
    );
    require_text(
        &sync,
        "if (!hadConnection) {",
        "only the first valid id opens a socket",
    );
    sequence(
        &sync,
        &[
            "var id = renderedDocId();",
            "if (!id || id === currentDocId) return;",
            "var hadConnection = !!currentDocId;",
            "if (!hadConnection) {",
            "opts.docId = id;",
            "gb.connect(opts);",
        ],
        "no-id return strictly precedes the single connect",
    );

    // Legacy end comment was removed; the re-target branch starts here.
    let connect_branch = between(
        &collab,
        "if (!hadConnection) {",
        "if (gb.opts) gb.opts.docId = id;",
        "connect branch",
    );
    require_text(
        &connect_branch,
        "opts.docId = id;",
        "connect options carry the derived id",
    );
    require_text(
        &connect_branch,
        "gb.connect(opts);",
        "connect lives inside the first-valid-id branch",
    );
    assert_eq!(
        count_matches(&collab, "gb.connect(opts);"),
        1,
        "exactly one connect() on the wire path"
    );

    let re_target = between(
        &collab,
        "if (gb.opts) gb.opts.docId = id;",
        SYNC_END,
        "re-target branch",
    );
    assert_eq!(
        count_matches(&re_target, "gb.connect("),
        0,
        "re-target never calls connect() again"
    );
}

#[test]
fn successful_save_clears_flag_triggers_docs_sync_collab_and_preserves_retargeting() {
    let state = read(STATE);
    let collab = read(COLLAB);
    let boot = read(BOOT);

    contains(STATE, CLEAR_START, "flag clearer is shipped");
    contains(
        COLLAB,
        "window.docsSyncCollab = sync;",
        "sync is exposed as the save bridge",
    );
    contains(BOOT, PERSIST_START, "persisted-doc hook is shipped");
    contains(BOOT, REFRESH_END, "autosave refresh hook is exposed");
    contains(BOOT, SAVE_TITLE_START, "title-save hook is shipped");

    let clear = between(&state, CLEAR_START, ENSURE_START, "clear blank doc flag");
    require_text(
        &clear,
        "if (!docsIsBlankDocUnsaved(article)) return false;",
        "clear is a no-op for a real Drive doc",
    );
    require_text(
        &clear,
        "delete article.dataset.docsUnsaved;",
        "clear removes the transient flag",
    );
    require_text(
        &clear,
        "return true;",
        "clear reports that it actually removed a flag",
    );
    sequence(
        &clear,
        &[
            "if (!docsIsBlankDocUnsaved(article)) return false;",
            "delete article.dataset.docsUnsaved;",
            "return true;",
        ],
        "clear order: check flag, delete it, report success",
    );
    assert!(
        !clear.contains("docsMarkBlankDocUnsaved("),
        "clear never re-arms the flag"
    );

    let persist = between(&boot, PERSIST_START, PERSIST_END, "markActiveDocPersisted");
    require_text(
        &persist,
        "if (typeof docsClearBlankDocUnsaved !== \"function\") return;",
        "hook tolerates a missing clearer",
    );
    require_text(
        &persist,
        "if (!article || !docsClearBlankDocUnsaved(article)) return;",
        "hook clears the active article's flag and no-ops for a real doc",
    );
    require_text(
        &persist,
        "if (typeof window.docsSyncCollab === \"function\") window.docsSyncCollab();",
        "hook re-syncs collab after the save persists the id",
    );
    sequence(
        &persist,
        &[
            "if (typeof docsClearBlankDocUnsaved !== \"function\") return;",
            "if (!article || !docsClearBlankDocUnsaved(article)) return;",
            "if (typeof window.docsSyncCollab === \"function\") window.docsSyncCollab();",
        ],
        "persist order: guard, clear, then force a collab sync",
    );
    assert_eq!(
        count_matches(&boot, "window.docsSyncCollab();"),
        1,
        "one explicit save-to-collab bridge"
    );

    // Current saveTitle schedules and flushes the save; the old inline status
    // and markActiveDocPersisted call moved out of this function.
    let save_title = between(&boot, SAVE_TITLE_START, SAVE_TITLE_END, "saveTitle");
    require_text(
        &save_title,
        "scheduleSave(id, article.innerHTML, input.value);",
        "title save schedules the document body",
    );
    require_text(
        &save_title,
        "flushDocSave(id);",
        "title save flushes immediately",
    );
    sequence(
        &save_title,
        &[
            "scheduleSave(id, article.innerHTML, input.value);",
            "flushDocSave(id);",
        ],
        "title save schedules then flushes",
    );

    let refresh = between(&boot, REFRESH_START, REFRESH_END, "docsRefreshSidebar");
    require_text(
        &refresh,
        "markActiveDocPersisted();",
        "sidebar refresh clears the blank-doc flag before reloading",
    );

    let sync = between(&collab, SYNC_START, SYNC_END, "sync");
    require_text(
        &sync,
        "var hadConnection = !!currentDocId;",
        "connect-once state is intact",
    );
    require_text(
        &sync,
        "if (!hadConnection) {",
        "connect-once branch is intact",
    );
    require_text(
        &sync,
        "if (gb.opts) gb.opts.docId = id;",
        "re-target updates singleton opts",
    );
    require_text(
        &sync,
        "gb.docId = id;",
        "re-target updates singleton id",
    );
    require_text(
        &sync,
        "gb.url = collabUrl(id);",
        "re-target updates the socket url",
    );
    require_text(
        &sync,
        "gb.disconnect();",
        "re-target closes the old socket",
    );
    require_text(
        &sync,
        "gb._scheduleReconnect();",
        "re-target uses the guarded reconnect",
    );
    sequence(
        &sync,
        &[
            "gb.docId = id;",
            "gb.url = collabUrl(id);",
            "gb.disconnect();",
            "gb._scheduleReconnect();",
        ],
        "re-target order: id, url, disconnect, schedule reconnect",
    );
    assert_eq!(
        count_matches(&collab, "gb.connect(opts);"),
        1,
        "still exactly one connect()"
    );
    assert_eq!(
        count_matches(&collab, "window.docsSyncCollab = sync;"),
        1,
        "one save bridge binding"
    );
}
