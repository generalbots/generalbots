use super::docs_match::Options;
use super::docs_model::{Dialog, DocsWorld};
use super::support::{require_match, require_text, suite};

fn dialog(find: &str, replace: &str) -> Dialog {
    Dialog::new(find, replace, Options::default())
}

#[test]
fn shipped_nav_and_find_modules_expose_the_identity_api() {
    let core = suite("docs/modules/19_nav_core.js");
    let find = suite("docs/modules/21_find_replace.js");
    for needle in [
        "function getArticle()",
        "NS.getArticle = getArticle;",
        "function editorIdentity()",
        "NS.editorIdentity = editorIdentity;",
        "function markEditorStale(reason)",
        "NS.markEditorStale = markEditorStale;",
        "function invalidateReplaceHistory(reason)",
    ] {
        require_text(&core, needle, "nav core identity API");
    }
    for needle in [
        "function invalidateReplaceHistory(reason)",
        "NS.invalidateReplaceHistory = invalidateReplaceHistory;",
        "NS.replaceAll = replaceAll;",
        "NS.undoReplace = function",
        "transaction.editorInstance !== identity.editorInstance",
        "transaction.docId !== identity.docId",
        "transaction.revision !== identity.revision",
        "identity.article.innerHTML === transaction.appliedHtml",
        "function undoUnavailable()",
        "\"Undo unavailable: the document changed since the replacement\"",
        "\"Replacement undone\"",
    ] {
        require_text(&find, needle, "find/replace identity guard");
    }
    require_match(&find, r"undoStack\.length = 0", "stale history is cleared");
}

#[test]
fn cross_document_undo_leaves_b_and_storage_untouched() {
    let mut world = DocsWorld::new();
    let article_a = world.add_article("doc-a", "<p>Alpha one</p><p>Alpha two</p>");
    let article_b = world.add_article("doc-b", "<p>Bravo only</p>");
    world.set_active(Some(article_a));

    let count = world.replace_all(&dialog("Alpha", "Omega"), None);
    assert_eq!(count, 2, "replace-all changes both Alpha occurrences");
    assert!(world.dom.inner_html(article_a).contains("Omega one"));
    assert_eq!(world.dom.inner_html(article_b), "<p>Bravo only</p>");
    assert_eq!(world.saves.len(), 1, "replace-all saves A once");
    assert_eq!(world.saves[0].doc_id, "doc-a");
    assert!(world.saves[0].html.contains("Omega"));

    let before_b = world.dom.inner_html(article_b);
    world.set_active(Some(article_b));
    assert!(!world.undo_replace(), "undo must be refused on another document");
    assert_eq!(world.dom.inner_html(article_b), before_b, "B stays byte-identical");
    assert_eq!(world.saves.len(), 1, "a stale undo must not save");
    assert_eq!(
        world.saves.iter().filter(|s| s.doc_id == "doc-b").count(),
        0,
        "no save may write under B's id"
    );
    assert!(world.dom.inner_html(article_a).contains("Omega"));
    assert!(
        world.status.contains("Undo unavailable"),
        "stale attempt explains why: {}",
        world.status
    );
}

#[test]
fn valid_undo_afterwards_saves_exactly_once() {
    let mut world = DocsWorld::new();
    let article_a = world.add_article("doc-a", "<p>Alpha one</p><p>Alpha two</p>");
    let article_b = world.add_article("doc-b", "<p>Bravo only</p>");
    world.set_active(Some(article_a));
    world.replace_all(&dialog("Alpha", "Omega"), None);

    world.set_active(Some(article_b));
    assert!(!world.undo_replace(), "cross-document undo is refused");
    assert_eq!(world.saves.len(), 1);

    world.set_active(Some(article_a));
    assert!(!world.undo_replace(), "old transaction stays invalid after return");
    assert_eq!(world.saves.len(), 1);

    assert_eq!(world.replace_all(&dialog("Omega", "Final"), None), 2);
    assert!(world.dom.inner_html(article_a).contains("Final one"));
    assert_eq!(world.saves.len(), 2, "fresh replace saves A once");

    let before_undo = world.dom.inner_html(article_a);
    assert!(world.undo_replace(), "matching transaction must undo");
    assert_eq!(world.saves.len(), 3, "valid undo saves exactly once");
    assert_eq!(world.saves[2].doc_id, "doc-a");
    let expected = before_undo
        .replace("Final one", "Omega one")
        .replace("Final two", "Omega two");
    assert_eq!(world.dom.inner_html(article_a), expected);
    assert!(world.status.contains("Replacement undone"));
}

#[test]
fn reused_dom_node_cannot_carry_previous_transaction() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-a", "<p>Alpha body</p>");
    world.replace_all(&dialog("Alpha", "Omega"), None);
    assert_eq!(world.saves.len(), 1);

    world.dom.set_doc_id(article, "doc-b");
    world.dom.set_inner_html(article, "<p>Bravo body</p>");
    let before = world.dom.inner_html(article);
    assert!(!world.undo_replace(), "reused node must not undo old document");
    assert_eq!(world.dom.inner_html(article), before);
    assert_eq!(world.saves.len(), 1, "refused undo must not save");
    assert!(world.status.contains("Undo unavailable"));
}

#[test]
fn remote_update_invalidates_pending_transaction() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-a", "<p>Alpha body</p>");
    world.replace_all(&dialog("Alpha", "Omega"), None);
    assert_eq!(world.saves.len(), 1);

    world.dom.set_inner_html(article, "<p>Remote body</p>");
    world.mark_editor_stale("remote-update");
    let before = world.dom.inner_html(article);
    assert!(!world.undo_replace(), "remote update makes undo stale");
    assert_eq!(world.dom.inner_html(article), before);
    assert_eq!(world.saves.len(), 1);
    assert!(world.status.contains("Undo unavailable"));
}

#[test]
fn closing_editor_invalidates_pending_transaction() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-a", "<p>Alpha body</p>");
    world.replace_all(&dialog("Alpha", "Omega"), None);
    assert_eq!(world.saves.len(), 1);

    world.mark_editor_stale("close");
    let before = world.dom.inner_html(article);
    assert!(!world.undo_replace(), "closed editor makes undo stale");
    assert_eq!(world.dom.inner_html(article), before);
    assert_eq!(world.saves.len(), 1);
}
