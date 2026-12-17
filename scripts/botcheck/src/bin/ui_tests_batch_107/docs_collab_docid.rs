use super::support::{between, read, require_text, sequence};

const COLLAB: &str = "botui/ui/suite/docs/modules/05_collab.js";
const BOOT: &str = "botui/ui/suite/docs/modules/00_boot.js";
const FRAGMENT: &str = "botserver/crates/botdocs/src/ui_fragments/sidebars.rs";

const INIT_START: &str = "function initCollab() {";
const INIT_END: &str = "var opts = {";

fn contains(rel: &str, needle: &str, label: &str) {
    let src = read(rel);
    require_text(&src, needle, &format!("{label} in {rel}"));
}

#[test]
fn collab_uses_only_article_data_doc_id_and_documents_why() {
    let src = read(COLLAB);

    contains(COLLAB, INIT_START, "initCollab is shipped");
    contains(COLLAB, "gb.connect(opts)", "collab connection is shipped");

    // Legacy JS also pinned old header comments ("human-readable name",
    // "server validates a UUID/slug", "#GB-UAT 27893d4e") that later Docs
    // edits removed; this port keeps the live selection contracts.
    let selection = between(&src, INIT_START, INIT_END, "initCollab selection");

    require_text(
        &selection,
        "var article = document.querySelector(\"article[contenteditable]\");",
        "editable article is queried for its doc id",
    );
    require_text(
        &selection,
        "var id = article && article.dataset ? article.dataset.docId : \"\";",
        "dataset.docId is the only source of a real id",
    );
    require_text(
        &selection,
        "if (!id || id === \"current\" || !/^[A-Za-z0-9_.-]+$/.test(id)) return \"\";",
        "placeholder/title-like ids are rejected before any connection",
    );
    require_text(
        &src,
        "opts.docId = id;",
        "the validated id is used for the WebSocket connection",
    );
    assert!(
        !selection.contains("getElementById(\"docTitle\")"),
        "the title input must never be used as a doc id"
    );
}

#[test]
fn shipped_docs_templates_set_data_doc_id_on_editable_article() {
    contains(
        BOOT,
        "function localViewHtml(doc) {",
        "local Docs view template is shipped",
    );
    contains(
        BOOT,
        "host.innerHTML = localViewHtml(doc);",
        "local template is actually used by renderView",
    );

    let boot = read(BOOT);
    let template = between(
        &boot,
        "function localViewHtml(doc) {",
        "function bindLocalView(host) {",
        "local view template",
    );
    let article = between(
        &template,
        "<article class=\"docs-doc-view\" contenteditable=\"true\"",
        "</article>",
        "local docs article",
    );

    require_text(
        &article,
        "contenteditable=\"true\"",
        "local article is editable",
    );
    require_text(
        &article,
        "data-doc-id=\"",
        "local article carries data-doc-id",
    );
    require_text(
        &article,
        "escapeHtml(doc.id)",
        "local data-doc-id is populated with the real doc id",
    );
    sequence(
        &article,
        &[
            "contenteditable=\"true\"",
            "data-doc-id=\"",
            "escapeHtml(doc.id)",
        ],
        "local template sets data-doc-id on the contenteditable article",
    );

    contains(
        FRAGMENT,
        "<article class=\"dc-content docs-doc-view\"",
        "server view-article fragment is shipped",
    );
    contains(
        FRAGMENT,
        "data-doc-id=\"{id}\" contenteditable=\"true\"",
        "server fragment sets data-doc-id on the editable article",
    );
}
