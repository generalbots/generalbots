use super::support::{
    between, count_matches, read, require_text, sequence,
};

const COLLAB: &str = "botui/ui/suite/docs/modules/05_collab.js";
const INIT: &str = "botui/ui/suite/docs/modules/99_init.js";

const INIT_START: &str = "function initCollab() {";
const INIT_END: &str = "var gb = window.GBCollab;";
const EXTRACT_START: &str = "function renderedDocId() {";
const EXTRACT_END: &str = "function collabUrl(id) {";
const SYNC_START: &str = "function sync() {";
const SYNC_END: &str = "function scheduleSync() {";
const SCHEDULE_START: &str = "function scheduleSync() {";
const SCHEDULE_END: &str = "function onMutations(records) {";
const MUTATIONS_START: &str = "function onMutations(records) {";
const MUTATIONS_END: &str = "  sync();";
const OBSERVER_START: &str =
    "new MutationObserver(onMutations).observe(document.documentElement, {";
const OBSERVER_END: &str = "});";

fn contains(rel: &str, needle: &str, label: &str) {
    let src = read(rel);
    require_text(&src, needle, &format!("{label} in {rel}"));
}

#[test]
fn rendered_doc_id_accepts_only_article_data_doc_id_and_single_hello_uses_it() {
    let src = read(COLLAB);

    contains(COLLAB, INIT_START, "initCollab is shipped");
    contains(COLLAB, EXTRACT_START, "renderedDocId is shipped");
    contains(COLLAB, "gb.connect(opts);", "a collab connection is shipped");

    // Legacy JS pinned two narrative comments in this header that were later
    // removed from 05_collab.js; the live contracts are asserted below.
    let header = between(
        &src,
        "\"use strict\";",
        "var docsCollabReady = false;",
        "collab header",
    );
    assert!(!header.is_empty(), "collab header span must be non-empty");

    let extraction = between(&src, EXTRACT_START, EXTRACT_END, "renderedDocId extraction");
    require_text(
        &extraction,
        "document.querySelector(\"article[contenteditable]\")",
        "id is read from the editable article",
    );
    require_text(
        &extraction,
        "article.dataset.docId",
        "data-doc-id is the id source",
    );
    require_text(
        &extraction,
        "if (!id || id === \"current\" || !/^[A-Za-z0-9_.-]+$/.test(id)) return \"\";",
        "empty, 'current' and non UUID/slug ids are rejected",
    );
    require_text(&extraction, "return id;", "only the validated id is returned");
    sequence(
        &extraction,
        &[
            "document.querySelector(\"article[contenteditable]\")",
            "article.dataset.docId",
            "id === \"current\"",
            "return id;",
        ],
        "valid-id extraction: query article, read data-doc-id, reject placeholders, return id",
    );

    assert!(
        !extraction.contains("getElementById(\"docTitle\")"),
        "title input is not an id fallback"
    );
    assert!(
        !extraction.contains("return \"current\""),
        "'current' is never returned as an id"
    );
    assert_eq!(
        count_matches(&src, "getElementById(\"docTitle\")"),
        0,
        "no title-input fallback exists anywhere in the collab module"
    );
    assert_eq!(
        count_matches(&src, "setInterval"),
        0,
        "no polling fallback exists in the collab module"
    );
    assert_eq!(
        count_matches(&src, "docId: docId,"),
        0,
        "the old title/placeholder hello is gone"
    );

    let sync_body = between(&src, SYNC_START, SYNC_END, "sync body");
    require_text(
        &sync_body,
        "var id = renderedDocId();",
        "sync derives the id from renderedDocId",
    );
    require_text(
        &sync_body,
        "opts.docId = id;",
        "hello options carry the derived article id",
    );
    require_text(
        &sync_body,
        "gb.connect(opts);",
        "the connection uses those options",
    );
    sequence(
        &sync_body,
        &[
            "var id = renderedDocId();",
            "opts.docId = id;",
            "gb.connect(opts);",
        ],
        "WS hello order: derive id, assign to opts, connect once",
    );
    assert_eq!(
        count_matches(&src, "gb.connect("),
        1,
        "exactly one connect on the wire path"
    );
    assert_eq!(
        count_matches(&src, "window.GBCollab.connect("),
        0,
        "no startup-time connect remains"
    );
}

#[test]
fn mutation_observer_retargets_one_socket_via_disconnect_and_schedule_reconnect() {
    let src = read(COLLAB);

    contains(COLLAB, MUTATIONS_START, "onMutations handler is shipped");
    contains(
        COLLAB,
        OBSERVER_START,
        "documentElement MutationObserver is shipped",
    );

    let mutations = between(&src, MUTATIONS_START, MUTATIONS_END, "onMutations");
    require_text(
        &mutations,
        "record.type === \"attributes\"",
        "attribute mutations drive a sync",
    );
    require_text(
        &mutations,
        "scheduleSync();",
        "attribute/article mutations schedule a sync",
    );
    require_text(
        &mutations,
        "node.nodeType === 1",
        "only element nodes are considered",
    );
    require_text(
        &mutations,
        "node.tagName === \"ARTICLE\"",
        "an inserted article drives a sync",
    );
    require_text(
        &mutations,
        "node.querySelector(\"article[contenteditable]\")",
        "an inserted article container drives a sync",
    );

    let observer = between(&src, OBSERVER_START, OBSERVER_END, "MutationObserver");
    require_text(
        &observer,
        "childList: true",
        "observer watches childList (body swaps)",
    );
    require_text(&observer, "subtree: true", "observer watches the subtree");
    require_text(&observer, "attributes: true", "observer watches attributes");
    require_text(
        &observer,
        "attributeFilter: [\"data-doc-id\"]",
        "observer filters on data-doc-id",
    );
    sequence(
        &src,
        &[
            MUTATIONS_START,
            OBSERVER_START,
            "window.docsSyncCollab = sync;",
        ],
        "handler is defined, observer installed, then sync exposed for deep links",
    );

    let sync_body = between(&src, SYNC_START, SYNC_END, "sync body");
    require_text(
        &sync_body,
        "var hadConnection = !!currentDocId;",
        "connect-once branch is keyed on prior id",
    );
    require_text(
        &sync_body,
        "if (!hadConnection) {",
        "first valid id opens the only socket",
    );
    require_text(
        &sync_body,
        "if (gb.opts) gb.opts.docId = id;",
        "re-target updates singleton opts doc id",
    );
    require_text(
        &sync_body,
        "gb.docId = id;",
        "re-target updates singleton doc id",
    );
    require_text(
        &sync_body,
        "gb.url = collabUrl(id);",
        "re-target updates the socket url",
    );
    require_text(
        &sync_body,
        "gb.disconnect();",
        "re-target closes the old socket",
    );
    require_text(
        &sync_body,
        "gb._scheduleReconnect();",
        "re-target uses the guarded singleton reconnect",
    );
    sequence(
        &sync_body,
        &[
            "gb.docId = id;",
            "gb.url = collabUrl(id);",
            "gb.disconnect();",
            "gb._scheduleReconnect();",
        ],
        "re-target order: id, url, disconnect, schedule reconnect",
    );

    let wire_ops = between(
        &src,
        "if (gb.opts) gb.opts.docId = id;",
        SYNC_END,
        "re-target wire ops",
    );
    assert_eq!(
        count_matches(&wire_ops, "gb.connect("),
        0,
        "re-target never calls connect() a second time"
    );
    assert_eq!(
        count_matches(&src, "gb.connect("),
        1,
        "only one connect() exists on the wire path"
    );
    // Legacy JS expected two occurrences (a removed comment plus the call);
    // only the re-target call remains in the current module.
    assert_eq!(
        count_matches(&src, "_scheduleReconnect()"),
        1,
        "singleton reconnect is called once by re-target"
    );
}

#[test]
fn install_once_id_equality_and_sync_scheduled_guard_repeated_docs_init_runs() {
    let src = read(COLLAB);

    contains(COLLAB, "var docsCollabReady = false;", "install-once flag ships");
    contains(COLLAB, "var currentDocId = \"\";", "id-equality state ships");
    contains(COLLAB, "var syncScheduled = false;", "debounce flag ships");
    contains(COLLAB, OBSERVER_START, "observer installation ships");

    let init_head = between(&src, INIT_START, INIT_END, "initCollab head");
    require_text(
        &init_head,
        "if (!window.GBCollab || docsCollabReady) return;",
        "level 1: missing singleton or already installed is a no-op",
    );
    require_text(
        &init_head,
        "docsCollabReady = true;",
        "level 1: the flag is set before any work",
    );
    sequence(
        &init_head,
        &[
            "if (!window.GBCollab || docsCollabReady) return;",
            "docsCollabReady = true;",
        ],
        "install-once guard order",
    );

    let sync_body = between(&src, SYNC_START, SYNC_END, "sync body");
    require_text(
        &sync_body,
        "if (!id || id === currentDocId) return;",
        "level 2: absent id or unchanged id is a no-op",
    );
    require_text(
        &sync_body,
        "currentDocId = id;",
        "level 2: the active id is recorded",
    );
    sequence(
        &sync_body,
        &[
            "if (!id || id === currentDocId) return;",
            "currentDocId = id;",
        ],
        "id-equality guard order",
    );

    let schedule_body = between(&src, SCHEDULE_START, SCHEDULE_END, "scheduleSync body");
    require_text(
        &schedule_body,
        "if (syncScheduled) return;",
        "level 3: a pending sync is a no-op",
    );
    require_text(
        &schedule_body,
        "syncScheduled = true;",
        "level 3: the debounce is armed",
    );
    require_text(
        &schedule_body,
        "setTimeout(function () { syncScheduled = false; sync(); }, 0);",
        "level 3: a 0ms debounce coalesces mutation bursts",
    );
    sequence(
        &schedule_body,
        &[
            "if (syncScheduled) return;",
            "syncScheduled = true;",
            "setTimeout(function () { syncScheduled = false; sync(); }, 0);",
        ],
        "sync debounce order",
    );

    assert_eq!(
        count_matches(&src, "new MutationObserver("),
        1,
        "the observer is installed exactly once"
    );
    assert_eq!(
        count_matches(&src, "var docsCollabReady ="),
        1,
        "one install-once flag"
    );
    assert_eq!(
        count_matches(&src, "var currentDocId ="),
        1,
        "one active-id state variable"
    );
    assert_eq!(
        count_matches(&src, "var syncScheduled ="),
        1,
        "one debounce flag"
    );

    let init_src = read(INIT);
    require_text(&init_src, "function docsInit() {", "docsInit is shipped");
    require_text(&init_src, "docsInit();", "docsInit is actually invoked on a loaded page");
    require_text(
        &init_src,
        "window.addEventListener(\"DOMContentLoaded\", docsInit);",
        "docsInit is wired to DOMContentLoaded",
    );
    // Legacy end marker ("The desktop shell injects this fragment") was
    // removed from 99_init.js; deep-link wiring now starts here.
    let init_fn = between(
        &init_src,
        "function docsInit() {",
        "if (!window.__gbDocsDeepLinkBound) {",
        "docsInit body",
    );
    sequence(
        &init_fn,
        &[
            "initCollab();",
            "ensureDocArticle();",
            "loadDriveFileIntoEditor();",
        ],
        "initCollab runs before any article exists — the lifecycle the watcher handles",
    );
}
