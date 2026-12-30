use super::anchors::ensure_anchors;
use super::editor::Editor;
use super::outline;
use super::support::{require_contains, suite, synthetic_doc};
use std::collections::BTreeSet;

#[test]
fn outline_lists_headings_from_all_400_pages() {
    let mut editor = Editor::open(&synthetic_doc(400));
    let sections = editor.outline_sections();
    assert_eq!(sections.len(), 400, "one heading per page");
    assert_eq!(sections[0].text, "Page 1 heading", "the first heading comes from the model");
    assert_eq!(
        sections[399].text, "Page 400 heading",
        "the last heading is unmounted but listed"
    );
    assert_eq!(sections[399].level, 1, "the heading level comes from the block kind");
    assert_eq!(sections[399].page, 399, "the heading page comes from the page index");
    assert!(editor.mounted.len() < 100, "the DOM still holds only a window");
}

#[test]
fn outline_ids_are_model_block_anchor_ids() {
    let mut editor = Editor::open(&synthetic_doc(400));
    ensure_anchors(&mut editor.model);
    let sections = editor.outline_sections();
    let mut seen = BTreeSet::new();
    for section in &sections {
        assert!(!section.id.is_empty(), "outline ids are present");
        assert!(seen.insert(section.id.clone()), "outline ids are unique");
        assert_eq!(
            section.id, editor.model.blocks[section.block_index].anchor_id,
            "the outline row points at the block anchor, not a transient DOM id"
        );
    }
    let first = outline::signature(&sections);
    editor.render(Some(300 * 1123), true);
    let after = editor.outline_sections();
    assert_eq!(
        outline::signature(&after),
        first,
        "scrolling and remounting never renames a section"
    );
}

#[test]
fn active_heading_follows_reader_model_anchor() {
    let mut editor = Editor::open(&synthetic_doc(400));
    editor.render(Some(200 * 1123), true);
    let index = editor.model.block_at_y(200 * 1123);
    let sections = editor.outline_sections();
    let mut expected = sections[0].clone();
    for section in &sections {
        if section.block_index <= index {
            expected = section.clone();
        }
    }
    assert_eq!(
        editor.outline_active(),
        Some(expected.id.clone()),
        "the active row is the last heading at or above the anchor"
    );
    assert!(expected.page >= 198 && expected.page <= 200, "the reader is on page 200");
    editor.render(Some(0), true);
    let first = editor.outline_sections()[0].id.clone();
    assert_eq!(
        editor.outline_active(),
        Some(first),
        "scrolling back to page 1 activates the first heading"
    );
}

#[test]
fn jumping_to_last_heading_mounts_page_400() {
    let mut editor = Editor::open(&synthetic_doc(400));
    let sections = editor.outline_sections();
    let target = sections[399].clone();
    assert!(
        !editor.mounted_indices().contains(&target.block_index),
        "page 400 is not mounted before the jump"
    );
    assert!(editor.outline_go_to(&target.id), "jump to the last heading succeeds");
    let block = editor.model.blocks[target.block_index].clone();
    assert!(
        editor.mounted_indices().contains(&target.block_index),
        "page 400 is mounted after the jump"
    );
    assert!(
        editor.host_scroll_top >= block.start_y - 1,
        "the host scrolled to the last page"
    );
    assert_eq!(
        editor.outline_active(),
        Some(target.id),
        "the last heading is active after the jump"
    );
}

#[test]
fn edited_heading_shows_model_text_in_outline() {
    let html = synthetic_doc(400);
    let mut editor = Editor::open(&html);
    let before = editor.outline_sections();
    assert_eq!(before[249].text, "Page 250 heading", "page 250 starts as generated");
    let edited = html.replace(
        "<h1>Page 250 heading</h1>",
        "<h1>Page 250 REMOTE heading</h1>",
    );
    editor.apply_remote(&edited, Some(8));
    let after = editor.outline_sections();
    assert_eq!(after.len(), 400, "the outline keeps every heading");
    assert_eq!(
        after[249].text, "Page 250 REMOTE heading",
        "the outline reads the updated model, not a stale DOM"
    );
    assert_eq!(after[249].id, before[249].id, "section identity is preserved");
}

#[test]
fn outline_panel_prefers_model_provider() {
    let source = suite("docs/modules/92_outline.js");
    require_contains(&source, "virtualOutline", "the outline detects the virtual article");
    require_contains(&source, "provider.sections", "headings come from the provider");
    require_contains(&source, "provider.goTo", "a row click jumps through the model");
    require_contains(&source, "provider.active", "the active row comes from the model anchor");
    let html = suite("docs/docs.html");
    require_contains(
        &html,
        "/suite/docs/modules/97b_virtual_outline.js",
        "the outline provider is loaded by the real Docs page",
    );
}
