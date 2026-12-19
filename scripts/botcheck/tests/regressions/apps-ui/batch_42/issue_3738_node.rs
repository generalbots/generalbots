use super::docs_match::Options;
use super::docs_model::{Dialog, DocsWorld};
use super::support::{require_match, require_text, suite};

fn dialog(find: &str, replace: &str) -> Dialog {
    Dialog::new(find, replace, Options::default())
}

#[test]
fn shipped_modules_expose_identity_and_undo_api() {
    let nav = suite("docs/modules/19_nav_core.js");
    let find = suite("docs/modules/21_find_replace.js");
    for name in [
        "getArticle",
        "editorIdentity",
        "markEditorStale",
    ] {
        require_match(&nav, &format!(r"NS\.{name}\s*="), "nav export");
    }
    require_text(&nav, "function invalidateReplaceHistory", "nav invalidation hook");
    for name in ["invalidateReplaceHistory", "replaceAll", "undoReplace"] {
        require_match(&find, &format!(r"NS\.{name}(\s*=|\s*\()"), "find export");
    }
    require_text(&find, "NS.replaceAll = replaceAll;", "replaceAll export");
    require_text(&find, "NS.undoReplace = function", "undo export");
}

#[test]
fn replace_in_a_switch_to_b_undo_writes_nothing_and_b_stays_identical() {
    let mut world = DocsWorld::new();
    let article_a = world.add_article("doc-a", "<p>Alpha one</p>");
    let article_b = world.add_article("doc-b", "<p>Bravo only</p>");
    world.set_active(Some(article_a));
    world.replace_all(&dialog("Alpha", "Omega"), None);
    assert!(world.dom.text_content(article_a).contains("Omega one"));
    assert_eq!(world.saves.len(), 1);
    assert_eq!(world.saves[0].doc_id, "doc-a");

    let before_b = world.dom.inner_html(article_b);
    world.set_active(Some(article_b));
    assert!(!world.undo_replace(), "cross-document undo must be refused");
    assert_eq!(world.dom.inner_html(article_b), before_b);
    assert_eq!(world.saves.len(), 1);
    assert_eq!(
        world.saves.iter().filter(|s| s.doc_id == "doc-b").count(),
        0
    );
    assert!(world.status.contains("Undo unavailable"));
}

#[test]
fn unrelated_typing_after_replace_invalidates_transaction() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-a", "<p>Alpha one</p>");
    world.replace_all(&dialog("Alpha", "Omega"), None);
    world.dom.set_inner_html(article, "<p>Omega one plus typing</p>");
    let before = world.dom.inner_html(article);
    assert!(!world.undo_replace(), "typed-over undo must be refused");
    assert_eq!(world.dom.inner_html(article), before);
    assert_eq!(world.saves.len(), 1);
}

#[test]
fn remote_update_invalidates_transaction_without_stale_hint() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-a", "<p>Alpha one</p>");
    world.replace_all(&dialog("Alpha", "Omega"), None);
    world
        .dom
        .set_inner_html(article, "<p>Remote collaborator text</p>");
    let before = world.dom.inner_html(article);
    assert!(!world.undo_replace(), "remote update must invalidate undo");
    assert_eq!(world.dom.inner_html(article), before);
    assert_eq!(world.saves.len(), 1);
}

#[test]
fn reused_dom_node_cannot_replay_previous_document() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-a", "<p>Alpha one</p>");
    world.replace_all(&dialog("Alpha", "Omega"), None);
    let applied = world.dom.inner_html(article);

    world.dom.set_doc_id(article, "doc-b");
    assert!(!world.undo_replace(), "reused node must not undo old document");
    assert_eq!(world.dom.inner_html(article), applied);
    assert_eq!(
        world.saves.iter().filter(|s| s.doc_id == "doc-b").count(),
        0
    );
    assert!(world.status.contains("Undo unavailable"));
}

#[test]
fn reopening_same_document_in_new_node_refuses_old_transaction() {
    let mut world = DocsWorld::new();
    world.add_article("doc-a", "<p>Alpha one</p>");
    world.replace_all(&dialog("Alpha", "Omega"), None);
    let reopened = world.add_article("doc-a", "<p>Alpha one</p>");
    world.set_active(Some(reopened));
    let before = world.dom.inner_html(reopened);
    assert!(!world.undo_replace(), "new editor must not inherit history");
    assert_eq!(world.dom.inner_html(reopened), before);
    assert_eq!(world.saves.len(), 1);
}

#[test]
fn closing_editor_or_losing_active_article_refuses_undo() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-a", "<p>Alpha one</p>");
    world.replace_all(&dialog("Alpha", "Omega"), None);
    let before = world.dom.inner_html(article);
    world.mark_editor_stale("close");
    assert!(!world.undo_replace(), "closed editor must invalidate undo");
    assert_eq!(world.dom.inner_html(article), before);

    world.set_active(None);
    assert!(!world.undo_replace(), "no active article means no undo");
    assert_eq!(world.dom.inner_html(article), before);
    assert_eq!(world.saves.len(), 1);
}

#[test]
fn valid_undo_saves_once_to_own_document_with_markup_intact() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-a", "<p>c<strong>at</strong> and <em>cat</em></p>");
    let before = world.dom.inner_html(article);
    assert_eq!(
        world.replace_all(&dialog("cat", "tiger"), None),
        2,
        "both runs are replaced"
    );
    assert_ne!(world.dom.inner_html(article), before);
    assert!(world.undo_replace(), "matching transaction must undo");
    assert_eq!(world.dom.inner_html(article), before, "markup restored byte-for-byte");
    assert_eq!(world.saves.len(), 2, "replace saved once and undo saved once");
    assert_eq!(world.saves[1].doc_id, "doc-a");
    assert_eq!(world.saves[1].html, before);
    assert!(world.status.contains("Replacement undone"));
    assert!(!world.undo_replace(), "there is no second undo step");

    let reopened_html = world.saves[1].html.clone();
    let reopened = world.add_article("doc-a", &reopened_html);
    assert_eq!(world.dom.inner_html(reopened), before);
}

#[test]
fn round_trip_a_to_b_to_a_never_touches_b() {
    let mut world = DocsWorld::new();
    let article_a = world.add_article("doc-a", "<p>Alpha one</p>");
    let article_b = world.add_article("doc-b", "<p>Bravo only</p>");
    world.set_active(Some(article_a));
    let before_b = world.dom.inner_html(article_b);
    let before_a = world.dom.inner_html(article_a);
    world.replace_all(&dialog("Alpha", "Omega"), None);

    world.set_active(Some(article_b));
    assert!(!world.undo_replace(), "undo in B is refused");
    assert_eq!(world.dom.inner_html(article_b), before_b);

    world.set_active(Some(article_a));
    assert!(!world.undo_replace(), "invalidated transaction stays dead in A");
    assert!(world.dom.inner_html(article_a).contains("Omega"));
    assert_ne!(world.dom.inner_html(article_a), before_a);
    assert_eq!(
        world.saves.iter().filter(|s| s.doc_id == "doc-b").count(),
        0
    );
}

#[test]
fn replace_in_second_window_saves_that_windows_document() {
    let mut world = DocsWorld::new();
    let article_a = world.add_article("doc-a", "<p>Alpha one</p>");
    let article_b = world.add_article("doc-b", "<p>Bravo one</p>");
    let before_a = world.dom.inner_html(article_a);
    assert_eq!(
        world.replace_all(&dialog("Bravo", "Zulu"), Some(article_b)),
        1
    );
    assert!(world.dom.text_content(article_b).contains("Zulu one"));
    assert_eq!(world.dom.inner_html(article_a), before_a);
    assert_eq!(world.saves.len(), 1);
    assert_eq!(world.saves[0].doc_id, "doc-b");
    assert!(world.saves[0].html.contains("Zulu"));
    assert_eq!(world.saves.iter().filter(|s| s.doc_id == "doc-a").count(), 0);
    assert_eq!(world.saves.iter().filter(|s| s.doc_id == "doc-b").count(), 1);
}

#[test]
fn no_scenario_writes_one_documents_html_under_anothers_id() {
    let mut world = DocsWorld::new();
    let article_a = world.add_article("doc-a", "<p>Alpha one</p>");
    let article_b = world.add_article("doc-b", "<p>Bravo one</p>");
    world.set_active(Some(article_a));
    world.replace_all(&dialog("Alpha", "Omega"), None);
    world.replace_all(&dialog("Bravo", "Zulu"), Some(article_b));
    world.set_active(Some(article_b));
    world.undo_replace();
    world.set_active(Some(article_a));
    world.undo_replace();

    for save in &world.saves {
        if save.doc_id == "doc-a" {
            assert!(!save.html.contains("Bravo") && !save.html.contains("Zulu"));
        }
        if save.doc_id == "doc-b" {
            assert!(!save.html.contains("Alpha") && !save.html.contains("Omega"));
        }
    }
    assert_eq!(world.saves.iter().filter(|s| s.doc_id == "doc-b").count(), 1);
}
