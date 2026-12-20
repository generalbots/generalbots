//! Port of `botui/ui/suite/tests/webtest-docs-nav/12_doc_list_open.js`.
//! All four JavaScript tests are static source assertions.

use super::support::{find_from, find_index, read, require_text, suite};

const FRAGMENTS: &str = "botserver/crates/botdocs/src/ui_fragments/mod.rs";
const SIDEBARS: &str = "botserver/crates/botdocs/src/ui_fragments/sidebars.rs";
const BOOT: &str = "docs/modules/00_boot.js";
const ROWS: &str = "docs/modules/00c_sidebar_row.js";
const INIT: &str = "docs/modules/99_init.js";
const DOCS_HTML: &str = "docs/docs.html";
const WM_DEEPLINK: &str = "js/window-manager/06_deeplinks.js";
const WM_CORE: &str = "js/window-manager/02_class_core.js";
const LOCALES: &[&str] = &["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

#[test]
fn doc_list_renders_open_by_id_cards_and_registers_fragment_routes() {
    let src = read(FRAGMENTS);
    require_text(&src, "pub fn render_metadata_card", "metadata card renderer shipped");
    require_text(&src, r#"class="dc-metadata-card""#, "list card class shipped");
    let card_at = find_index(
        &src,
        r#"hx-get="/suite/docs/fragments/view-by-id?id={id}""#,
        "card opens document by id",
    );
    assert!(
        src[card_at..].contains(r##"hx-target="#docs-content""##),
        "card targets the docs content host"
    );
    assert!(
        src[card_at..].contains(r#"hx-swap="innerHTML""#),
        "card replaces the open document"
    );
    require_text(&src, r#""/suite/docs/fragments/doc-list""#, "list endpoint registered");
    require_text(&src, r#""/suite/docs/fragments/view-by-id""#, "open-by-id endpoint registered");
    require_text(&src, "get(handle_document_view_by_id)", "route bound to by-id handler");

    let boot = suite(BOOT);
    require_text(
        &boot,
        r#""/suite/docs/fragments/doc-list""#,
        "client renders server list fragment",
    );
    require_text(
        &suite(ROWS),
        r#"class="dc-file-row" data-doc-id=""#,
        "offline fallback list carries doc ids",
    );
    require_text(
        &boot,
        "window.DocsSidebarRows.html(items)",
        "offline fallback uses shared row renderer",
    );
    require_text(&boot, r#""/api/docs/load?id=""#, "fallback list opens doc by id");
}

#[test]
fn by_id_open_reads_saved_drive_content_into_editor_hosts() {
    let sidebars = read(SIDEBARS);
    for needle in [
        "pub async fn handle_document_view_by_id",
        "load_document_from_drive",
        r#""id": doc.id"#,
        r#""title": doc.title"#,
        r#""content": doc.content"#,
        r#"id="doc-view" data-id="{id}" data-title="{title}""#,
        r#"data-doc-id="{id}" contenteditable="true""#,
        "{content}</article>",
    ] {
        require_text(&sidebars, needle, "by-id Drive rendering");
    }
    let html = suite(DOCS_HTML);
    require_text(&html, r#"id="docTitle""#, "title input host shipped");
    require_text(&html, r#"id="docs-content""#, "content host shipped");
    let boot = suite(BOOT);
    require_text(
        &boot,
        r#"document.getElementById("docTitle")"#,
        "editor reads shipped title host",
    );
    require_text(
        &boot,
        r##"document.querySelector("#docs-content article[contenteditable]")"##,
        "editor reads same article host",
    );
    let init = suite(INIT);
    for needle in [
        "function loadDriveFileIntoEditor(linkParams)",
        "var eventParams = linkParams || null;",
        "docsSanitizeHtml(doc.content",
        "article.dataset.docId = doc.id || file",
        "docsT('docs-opened-from-drive'",
    ] {
        require_text(&init, needle, "deep-link open handler");
    }
}

#[test]
fn list_and_open_status_use_catalog_keys_in_all_eight_locales() {
    let boot = suite(BOOT);
    require_text(
        &boot,
        r#"docsT("docs-no-documents-yet""#,
        "empty list uses catalog key",
    );
    let init = suite(INIT);
    require_text(&init, "docsT('docs-opened-from-drive'", "opened status catalog key");
    require_text(&init, "docsT(", "init uses docsT");
    require_text(&init, "'docs-open-from-drive-failed'", "failed open status localized");
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        require_text(
            &catalog,
            "docs-no-documents-yet =",
            &format!("{locale} empty-state key"),
        );
    }
}

#[test]
fn deep_link_retargets_one_docs_window_instead_of_creating_duplicate() {
    let wm = suite(WM_DEEPLINK);
    require_text(&wm, "openDeepLink(appId, params, opts)", "deep-link entry point shipped");
    let docs_branch_at = find_index(&wm, "if (appId === \"docs\") {", "Docs window special case");
    let existing_docs_at = find_from(
        &wm,
        "if (existingDocs && (forceNew || existingDocs.id !== appId)) {",
        docs_branch_at,
        "existing Docs window retargets before new window ID selection",
    );
    assert!(existing_docs_at > docs_branch_at, "Docs special case checks the existing Docs window");
    let target_at = find_index(
        &wm,
        "const targetId = forceNew && appId !== \"docs\" ?",
        "only forced non-Docs launches receive unique window IDs",
    );
    assert!(target_at > existing_docs_at, "Docs special case runs before window ID selection");
    let dedup_at = find_index(
        &wm,
        "const existed = !forceNew && this.getWindow(targetId) !== null;",
        "existing window detected",
    );
    assert!(dedup_at > target_at, "existing window detected before opening");
    let open_at = find_from(
        &wm,
        r#"this.open(targetId, title, "", {"#,
        dedup_at,
        "same id focuses existing window",
    );
    assert!(open_at > dedup_at, "same id used to focus existing window");
    let branch_at = find_from(&wm, "if (existed) {", open_at, "retarget branch present");
    assert!(branch_at > open_at, "retarget branch present");
    let event_at = find_from(
        &wm,
        r#"new CustomEvent("gb:deep-link""#,
        branch_at,
        "retarget dispatches gb:deep-link",
    );
    assert!(event_at > branch_at, "retarget dispatches event");
    let qs_at = find_from(
        &wm,
        "const qs = Object.keys(params || {})",
        branch_at,
        "retarget returns before second body fetch",
    );
    assert!(qs_at > event_at, "retarget returns before body fetch");
    require_text(&wm, "window-body-${targetId}", "one body host per app id");

    let core = suite(WM_CORE);
    let existing_at = find_index(
        &core,
        "const existingWindow = this.openWindows.find((w) => w.id === id);",
        "open() deduplicates by window id",
    );
    let block: String = core[existing_at..].chars().take(320).collect();
    assert!(block.contains("if (existingWindow) {"), "existing-window branch");
    assert!(block.contains("this.focus(id);"), "existing window focused");
    assert!(block.contains("return;"), "existing window returns without new card");

    let init = suite(INIT);
    require_text(
        &init,
        r#"document.addEventListener("gb:deep-link", function (event)"#,
        "Docs listens for retarget event",
    );
    require_text(&init, r#"appId.indexOf("docs-") === 0"#, "only Docs windows handle retarget");
}
