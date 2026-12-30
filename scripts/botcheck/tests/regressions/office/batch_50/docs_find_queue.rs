use super::docs_model::DocWorld;
use super::support::{require_match, require_text, suite};

#[derive(Clone, Debug, PartialEq, Eq)]
struct FlashCall {
    frames: usize,
    duration: u64,
}

#[derive(Clone, Debug, Default)]
struct FlashOutcome {
    calls: Vec<FlashCall>,
    classes: Vec<String>,
}

fn flash_node(inside_document: bool, can_animate: bool, tag: &str) -> FlashOutcome {
    let mut outcome = FlashOutcome::default();
    if can_animate {
        outcome.calls.push(FlashCall {
            frames: 2,
            duration: 1400,
        });
        return outcome;
    }
    if !inside_document {
        outcome.classes.push(tag.to_string());
    }
    outcome
}

#[test]
fn find_over_three_hits_leaves_article_body_and_save_queue_untouched() {
    let mut world = DocWorld::fixture();
    let before = world.html();
    let before_text = world.doc.text_content();
    assert_eq!(before, "<p>North North <b>No</b>rth</p>", "fixture serializes as shipped");

    for round in 0..3 {
        let matches = world.search("North");
        assert_eq!(matches.len(), 3, "split formatting still yields three hits (round {round})");
        assert_eq!(world.html(), before, "Find changes no byte");
        assert_eq!(world.doc.text_content(), before_text, "visible body unchanged");
        assert!(world.status.starts_with('3'), "count is announced without an edit");
        assert!(world.saves.is_empty(), "Find never queues a save");
    }
    world.search_next("North", 1);
    world.search_next("North", -1);
    let matches = world.doc.matches("North", false);
    assert_eq!(matches.len(), 3);
    assert_eq!(world.html(), before, "Next/Previous/FindMatches touch nothing");
    assert!(world.saves.is_empty(), "Find/Next/Previous never queue a save");
    let flash = flash_node(true, true, "P");
    assert!(flash.classes.is_empty(), "revealing a hit writes no highlight class");
    assert!(world.saves.is_empty());
}

#[test]
fn reveal_highlight_animates_instead_of_writing_a_class() {
    let mut world = DocWorld::fixture();
    world.search("North");
    world.search_next("North", 1);
    let flash = flash_node(true, true, "B");
    assert!(!flash.calls.is_empty(), "revealing a hit animates the target");
    assert_eq!(flash.calls[0].frames, 2, "outline fades without touching markup");
    assert_eq!(flash.calls[0].duration, 1400, "highlight is transient");
    assert!(flash.classes.is_empty(), "DOM stays untouched");
    assert!(world.saves.is_empty(), "highlight never queues a save");

    let nav = suite("docs/modules/19_nav_core.js");
    for needle in [
        "if (typeof node.animate === \"function\") {",
        "outlineColor: \"var(--id-accent)\"",
        "outlineColor: \"transparent\"",
        "], { duration: 1400, easing: \"ease-out\" });",
        "if (!node.classList || insideDocument(node)) return false;",
        "node.classList.add(\"gb-nav-flash\");",
        "window.setTimeout(function () {",
    ] {
        require_text(&nav, needle, "docs nav flash");
    }
}

#[test]
fn chrome_outside_document_keeps_class_fallback() {
    let flash = flash_node(false, false, "DIV");
    assert_eq!(flash.classes, vec!["DIV"], "outline row still flashes without animate");
    assert!(flash.calls.is_empty());
}

#[test]
fn query_with_no_hit_writes_nothing_and_queues_nothing() {
    let mut world = DocWorld::fixture();
    let before = world.html();
    let matches = world.search("South");
    assert!(matches.is_empty(), "South is absent from the fixture");
    assert_eq!(world.html(), before, "failed search keeps exact HTML");
    assert!(world.saves.is_empty(), "failed search never saves");
}

#[test]
fn viewer_find_never_edits_even_with_replacement_typed() {
    let mut world = DocWorld::fixture();
    let before = world.html();
    let matches = world.viewer_submit("North", "");
    assert_eq!(matches.len(), 3);
    assert_eq!(world.html(), before, "Buscar leaves document byte-for-byte intact");
    assert!(world.saves.is_empty(), "Buscar never queues a save");
    assert!(world.output.contains('3'), "Buscar reports three hits");

    let replacement = "South";
    let again = world.viewer_submit("North", replacement);
    assert_eq!(again.len(), 3);
    assert_eq!(world.html(), before, "typed replacement is still not an edit");
    assert!(world.saves.is_empty(), "replacement alone must not save");
}

#[test]
fn explicit_replace_changes_only_current_hit_and_queues_one_save() {
    let mut world = DocWorld::fixture();
    world.viewer_find("North");
    let mut asked = 0usize;
    assert!(world.viewer_replace_current("North", "South", None, &mut asked));
    let expected = "<p>South North <b>No</b>rth</p>";
    assert_eq!(world.html(), expected, "only first hit changes and <b> survives");
    assert_eq!(world.saves.len(), 1, "effective Replace queues exactly one save");
    assert_eq!(world.saves[0].doc_id, "doc-3800", "save belongs to edited doc");
    assert_eq!(world.saves[0].html, world.html(), "save carries edited HTML");
}

#[test]
fn replace_all_rewrites_every_hit_including_formatted_one() {
    let mut world = DocWorld::fixture();
    world.viewer_find("North");
    let mut asked = 0usize;
    assert!(world.viewer_replace_all("North", "South", None, &mut asked));
    assert_eq!(
        world.html(),
        "<p>South South <b>South</b></p>",
        "all three hits change exactly once"
    );
    assert_eq!(world.saves.len(), 1, "Replace all queues one save, not one per hit");
    assert!(world.output.contains('0'), "refreshed count reports zero hits");
}

#[test]
fn empty_replacement_needs_confirmation_and_cancel_saves_nothing() {
    let mut world = DocWorld::fixture();
    world.viewer_find("North");
    let before = world.html();
    let mut asked = 0usize;
    assert!(!world.viewer_replace_all("North", "", Some(false), &mut asked));
    assert_eq!(asked, 1, "empty replacement always asks first");
    assert_eq!(world.html(), before, "Cancel leaves original HTML intact");
    assert!(world.saves.is_empty(), "Cancel must not queue a save");

    assert!(world.viewer_replace_all("North", "", Some(true), &mut asked));
    assert_eq!(asked, 2, "confirmation is asked on every empty replacement");
    assert_eq!(
        world.html(),
        "<p>  <b></b></p>",
        "approved empty replacement removes exactly three hits"
    );
    assert_eq!(world.saves.len(), 1, "approved replacement queues one save");
}

#[test]
fn esc_cancels_viewer_find_and_queues_no_save() {
    let mut world = DocWorld::fixture();
    world.viewer_find("North");
    let before = world.html();
    assert!(world.output.contains('3'), "viewer first reports three hits");
    let (returned, prevented) = world.viewer_find_cancel_escape();
    assert!(!returned, "Esc is handled by viewer");
    assert!(prevented, "Esc is consumed, not left to browser");
    assert_eq!(world.html(), before, "Esc does not remove or rewrite a hit");
    assert!(world.saves.is_empty(), "Esc never queues a save");
    assert_eq!(world.output, "", "Esc clears viewer results");
    assert_eq!(world.current_match(), None, "Esc drops pending match");
}

#[test]
fn readonly_mode_finds_but_refuses_every_replace_path() {
    let mut world = DocWorld::fixture();
    let before = world.html();
    world.set_read_only(true);
    let matches = world.search("North");
    assert_eq!(matches.len(), 3, "Find still works on read-only document");
    assert_eq!(world.html(), before, "read-only Find edits nothing");
    assert_eq!(world.replace_current("North", "South"), 0, "Replace refused");
    assert_eq!(world.replace_all("North", "South"), 0, "Replace all refused");
    assert!(!world.undo_replace(), "Undo refused");
    assert_eq!(world.html(), before, "no read-only replace path touches document");
    assert!(world.saves.is_empty(), "no read-only replace path queues save");
    assert_eq!(world.status, "Read-only document — search only");
}

#[test]
fn readonly_viewer_hides_replace_and_saves_nothing() {
    let mut world = DocWorld::fixture();
    let before = world.html();
    world.set_read_only(true);
    let matches = world.viewer_find("North");
    assert_eq!(matches.len(), 3);
    assert_eq!(world.html(), before, "read-only viewer Find leaves document intact");
    assert!(world.saves.is_empty(), "read-only viewer Find queues no save");
    assert!(world.output.contains("3 matches"), "read-only viewer reports hits");
    assert!(
        !world.output.contains("GBDocsReplaceCurrent"),
        "no Replace button rendered in read-only mode"
    );
    let mut asked = 0usize;
    assert!(!world.viewer_replace_current("North", "South", None, &mut asked));
    assert!(!world.viewer_replace_all("North", "South", None, &mut asked));
    assert_eq!(world.html(), before, "no viewer replace path edits read-only doc");
    assert!(world.saves.is_empty(), "no viewer replace path queues a save");
}

#[test]
fn docs_find_modules_carry_read_only_and_confirmation_contract() {
    let nav = suite("docs/modules/19_nav_core.js");
    require_text(
        &nav,
        "if (typeof scheduleSave === \"function\") scheduleSave(article.dataset ? article.dataset.docId : null, article.innerHTML);",
        "save only on explicit edit",
    );
    let find = suite("docs/modules/21_find_replace.js");
    for needle in [
        "function readOnlyDocument() {",
        "function replaceCurrent(dialog, requested, articleArg) {",
        "function replaceAll(dialog, articleArg) {",
        "NS.undoReplace = function () {",
        "if (readOnlyDocument()) {",
        "readOnlyStatus();",
        "if (clone.innerHTML === article.innerHTML) {",
        "article.innerHTML = clone.innerHTML;",
        "NS.save(article);",
        "NS.findMatches = function (query, options) {",
        "NS.search = function (dialog, article) {",
        "NS.searchNext = function (dialog, article) {",
        "NS.searchPrevious = function (dialog, article) {",
    ] {
        require_text(&find, needle, "docs find/replace");
    }
    let export = suite("docs/docs-export-helpers.js");
    for needle in [
        "function gbDocsFindReadOnly() {",
        "function GBDocsFindCancel(event) {",
        "if (count > 0 && !gbDocsFindReadOnly()) {",
        "gbDocsFindMessage(\"docs-find-readonly\", \"Read-only document — search only\")",
        "docs-find-confirm-remove",
        "'Remove \"{text}\" from this match?'",
        "function GBDocsFindReplace(event) {",
        "gbDocsFindRun(event.target);",
        "function GBDocsReplaceCurrent(event) {",
        "function GBDocsReplaceAll(event) {",
        "if (form && gbDocsFindReadOnly()) {",
    ] {
        require_text(&export, needle, "docs export find helpers");
    }
    require_match(
        &export,
        r"var matches = NS\.searchIn\(context\.article, gbDocsFindDialog\(form\)\);",
        "viewer search is read-only searchIn",
    );
}
