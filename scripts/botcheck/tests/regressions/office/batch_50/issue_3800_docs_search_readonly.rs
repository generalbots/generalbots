use super::support::OrAssert;
use super::docs_model::{DocWorld, DocsDoc};
use super::support::{require_text, suite};

fn two_paragraph_world() -> DocWorld {
    DocWorld::new(DocsDoc::from_texts(&["North North", "North"]))
}

#[test]
fn search_next_previous_and_find_matches_are_read_only() {
    let mut world = two_paragraph_world();
    let before = world.html();
    let matches = world.search("North");
    assert_eq!(matches.len(), 3, "expected three visible matches");
    assert_eq!(world.html(), before, "search changes no byte");
    assert!(world.saves.is_empty(), "search enqueues no save");
    world.search_next("North", 1);
    world.search_next("North", 1);
    world.search_next("North", -1);
    let again = world.doc.matches("North", false);
    assert_eq!(again.len(), 3);
    assert_eq!(world.html(), before, "next/previous/findMatches leave HTML intact");
    assert!(world.saves.is_empty(), "next/previous/findMatches enqueue zero saves");
}

#[test]
fn search_with_no_matches_writes_nothing_and_saves_nothing() {
    let mut world = two_paragraph_world();
    let before = world.html();
    let matches = world.search("South");
    assert!(matches.is_empty(), "there is no South in the fixture");
    assert_eq!(world.html(), before, "failed search does not delete or rewrite text");
    assert!(world.saves.is_empty(), "failed search does not save");
}

#[test]
fn explicit_replace_changes_only_current_match_and_saves_once() {
    let mut world = two_paragraph_world();
    let before = world.html();
    world.search("North");
    let changed = world.replace_current("North", "South");
    assert_eq!(changed, 1, "Replace reports one changed occurrence");
    assert_eq!(
        world.html(),
        "<p>South North</p><p>North</p>",
        "only current match may change"
    );
    assert_ne!(world.html(), before, "explicit action changed the match");
    assert_eq!(world.saves.len(), 1, "effective Replace enqueues exactly one save");
    assert_eq!(world.saves[0].doc_id, "doc-3800");
    assert_eq!(world.saves[0].html, world.html(), "save carries replaced HTML");
}

#[test]
fn navigating_to_second_hit_then_replace_changes_only_that_hit() {
    let mut world = DocWorld::new(DocsDoc::from_texts(&["North North"]));
    world.search("North");
    let second = world
        .search_next("North", 1)
        .or_assert("Next moves to second occurrence");
    assert_eq!(second.start, 6, "Next must move to the second occurrence");
    assert_eq!(world.replace_current("North", "South"), 1);
    assert_eq!(
        world.html(),
        "<p>North South</p>",
        "first occurrence stays untouched"
    );
    assert_eq!(world.saves.len(), 1, "only explicit replacement saves");
}

#[test]
fn noop_replacement_saves_nothing_and_adds_no_undo_step() {
    let mut world = DocWorld::new(DocsDoc::from_texts(&["North North"]));
    let before = world.html();
    world.search("North");
    let changed = world.replace_current("North", "North");
    assert_eq!(changed, 0, "replacing a match with itself changes nothing");
    assert_eq!(world.html(), before, "no-op replace does not rewrite DOM");
    assert!(world.saves.is_empty(), "no-op replace does not enqueue save");
    assert!(!world.undo_replace(), "no-op replace adds no undo step");
}

#[test]
fn undo_after_explicit_replace_restores_document_with_one_save() {
    let mut world = two_paragraph_world();
    let before = world.html();
    world.search("North");
    assert_eq!(world.replace_current("North", "South"), 1);
    assert_eq!(world.saves.len(), 1, "replace saved once");
    assert!(world.undo_replace(), "explicit replacement is undoable");
    assert_eq!(world.html(), before, "undo restores exact pre-replace HTML");
    assert_eq!(world.saves.len(), 2, "undo enqueues its own single save");
}

#[test]
fn viewer_buscar_searches_read_only_and_saves_only_on_replace() {
    let mut world = two_paragraph_world();
    let before = world.html();
    let matches = world.viewer_submit("North", "");
    assert_eq!(matches.len(), 3);
    assert_eq!(world.html(), before, "Buscar leaves viewer document intact");
    assert!(world.saves.is_empty(), "Buscar enqueues zero saves");
    assert!(
        world.output.contains("3 matches"),
        "Buscar reports matches without applying them"
    );

    let submitted = world.viewer_submit("North", "South");
    assert_eq!(submitted.len(), 3);
    assert_eq!(world.html(), before, "second Buscar submit changes nothing");
    assert!(world.saves.is_empty(), "second Buscar submit saves nothing");

    let mut asked = 0usize;
    assert!(world.viewer_replace_current("North", "South", None, &mut asked));
    assert_eq!(
        world.html(),
        "<p>South North</p><p>North</p>",
        "explicit Replace changes only current viewer match"
    );
    assert_eq!(world.saves.len(), 1, "explicit Replace enqueues one save");
    assert!(
        world.output.contains("2 matches"),
        "viewer result count refreshes after replacement"
    );
}

#[test]
fn esc_cancels_find_dialog_without_save_or_text_change() {
    let mut world = two_paragraph_world();
    let before = world.html();
    world.open_find_dialog();
    world.search("North");
    assert!(world.status.contains('3'), "search first reports three matches");
    let prevented = world.press_escape_dialog();
    assert!(prevented, "Esc is consumed by Find dialog");
    assert_eq!(world.html(), before, "cancelling Find leaves document intact");
    assert!(world.saves.is_empty(), "cancelling Find enqueues zero saves");
    assert_eq!(world.current_match(), None, "Esc drops pending match");
    assert_eq!(world.status, "", "Esc clears search status");
    assert_eq!(world.modal_html, "", "Esc closes Find dialog");
    assert!(!world.modal_open);
}

#[test]
fn esc_cancels_viewer_buscar_with_typed_replacement_and_saves_nothing() {
    let mut world = two_paragraph_world();
    let before = world.html();
    world.viewer_find("North");
    assert!(world.output.contains("3 matches"), "viewer first reports three matches");
    let (returned, prevented) = world.viewer_find_cancel_escape();
    assert!(!returned, "Esc is handled and does not submit form");
    assert!(prevented, "Esc must be consumed in viewer form");
    assert_eq!(world.html(), before, "Esc does not remove or rewrite matching text");
    assert!(world.saves.is_empty(), "Esc enqueues zero saves");
    assert_eq!(world.output, "", "Esc clears viewer result list");
    assert_eq!(world.current_match(), None, "Esc drops pending viewer match");
}

#[test]
fn readonly_mode_still_finds_but_never_replaces_or_saves() {
    let mut world = two_paragraph_world();
    let before = world.html();
    world.set_read_only(true);
    let matches = world.search_with_case("North", false);
    assert_eq!(matches.len(), 3, "Find keeps working on read-only document");
    assert_eq!(world.html(), before, "read-only search changes nothing");
    assert!(world.saves.is_empty(), "read-only search saves nothing");
    assert_eq!(world.replace_current("North", "South"), 0, "Replace refused in read-only mode");
    assert_eq!(world.replace_all("North", "South"), 0, "Replace all refused in read-only mode");
    assert!(!world.undo_replace(), "Undo refused in read-only mode");
    assert_eq!(world.html(), before, "no read-only Replace path touches a text node");
    assert!(world.saves.is_empty(), "no read-only Replace path enqueues a save");
}

#[test]
fn readonly_viewer_offers_no_replace_action() {
    let mut world = two_paragraph_world();
    let before = world.html();
    world.set_read_only(true);
    let matches = world.viewer_find("North");
    assert_eq!(matches.len(), 3);
    assert_eq!(world.html(), before, "read-only viewer Buscar leaves document intact");
    assert!(world.saves.is_empty(), "read-only viewer Buscar saves nothing");
    assert!(world.output.contains("3 matches"), "viewer still reports matches");
    assert!(
        !world.output.contains("GBDocsReplaceCurrent"),
        "read-only mode must not render Replace button"
    );
    let mut asked = 0usize;
    assert!(
        !world.viewer_replace_current("North", "South", None, &mut asked),
        "viewer Replace handler refuses read-only document"
    );
    assert!(
        !world.viewer_replace_all("North", "South", None, &mut asked),
        "viewer Replace-all handler refuses read-only document"
    );
    assert_eq!(world.html(), before, "neither handler may edit read-only document");
    assert!(world.saves.is_empty(), "neither handler may enqueue a save");
}

#[test]
fn docs_find_dialog_and_viewer_source_keep_escape_and_readonly_controls() {
    let find = suite("docs/modules/21_find_replace.js");
    for needle in [
        "NS.openFindReplace = function () {",
        "[\"#fr-replace\", \"#fr-replace-current\", \"#fr-replace-all\", \"#fr-undo\"].forEach(function (selector) {",
        "control.disabled = true;",
        "NS.status(tr(\"docs-find-readonly\", \"Read-only document — search only\"));",
        "keyHandler = function (event) {",
        "if (event.key === \"Escape\") {",
        "event.preventDefault();",
        "close();",
        "if (event.key === \"Tab\") {",
        "trapFocus(dialog, event);",
        "NS.closeFindReplace = close;",
    ] {
        require_text(&find, needle, "docs find dialog");
    }
    let export = suite("docs/docs-export-helpers.js");
    for needle in [
        "if (!event || event.key !== \"Escape\") return true;",
        "if (typeof event.preventDefault === \"function\") event.preventDefault();",
        "if (output) output.innerHTML = \"\";",
        "if (NS && typeof NS.cancelSearch === \"function\") NS.cancelSearch();",
        "if (container) container.innerHTML = \"\";",
        "return false;",
        "gbDocsFindRun(event.target);",
    ] {
        require_text(&export, needle, "docs export cancel contract");
    }
}
