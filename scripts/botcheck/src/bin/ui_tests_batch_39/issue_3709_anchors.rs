use super::anchors::{ensure_anchors, ModelAnchor};
use super::editor::Editor;
use super::model::{char_len, slice_chars};
use super::support::{require_contains, suite, synthetic_doc};
use std::collections::BTreeSet;

#[test]
fn every_model_block_gets_stable_unique_anchor_id() {
    let mut model = super::model::Model::build(&synthetic_doc(400));
    assert_eq!(ensure_anchors(&mut model), 4399, "all blocks are anchored");
    let mut seen = BTreeSet::new();
    for block in &model.blocks {
        assert!(!block.anchor_id.is_empty(), "anchor ids are present");
        assert!(
            seen.insert(block.anchor_id.clone()),
            "anchor ids are unique: {}",
            block.anchor_id
        );
    }
    let first = model.blocks[100].anchor_id.clone();
    ensure_anchors(&mut model);
    assert_eq!(
        model.blocks[100].anchor_id, first,
        "ensuring twice never renames a block"
    );
}

#[test]
fn mounted_blocks_carry_model_anchor_id() {
    let mut editor = Editor::open(&synthetic_doc(400));
    editor.render(Some(300 * 1123), true);
    assert!(editor.mounted.len() > 3, "a page window is mounted");
    for node in &editor.mounted {
        let expected = &editor.model.blocks[node.index].anchor_id;
        assert_eq!(
            &node.review_anchor, expected,
            "the DOM depends on the same id the model keeps"
        );
    }
}

#[test]
fn selection_captures_block_id_and_local_offset() {
    let mut editor = Editor::open(&synthetic_doc(400));
    editor.render(Some(200 * 1123), true);
    let block = editor.mounted[2].clone();
    let index = block.index;
    let text = editor.model.blocks[index].text.clone();
    editor.set_selection_in_block(index, 5, 12);
    let Some(anchor) = editor.capture_anchor() else {
        assert!(false, "the selection becomes an anchor");
        return;
    };
    assert_eq!(
        anchor.anchor_id, editor.model.blocks[index].anchor_id,
        "the anchor is the model block id"
    );
    assert_eq!(anchor.offset, 5, "the offset is inside that block");
    let expected_quote = slice_chars(&text, 5, 12);
    assert_eq!(anchor.quote, expected_quote, "the quote travels with the anchor");
    assert_eq!(char_len(&anchor.quote), 7, "the quote is the selected text");
}

#[test]
fn anchor_resolves_while_its_page_is_unmounted() {
    let mut editor = Editor::open(&synthetic_doc(400));
    editor.render(Some(200 * 1123), true);
    let index = editor.mounted[3].index;
    let text = editor.model.blocks[index].text.clone();
    editor.set_selection_in_block(index, 4, 13);
    let Some(anchor) = editor.capture_anchor() else {
        assert!(false, "anchor captured");
        return;
    };
    let expected_global = editor.model.global_offset(index, 4);
    editor.render(Some(0), true);
    assert!(
        !editor.mounted_indices().contains(&index),
        "the anchored block is no longer mounted"
    );
    let Some(found) = editor.span(&anchor) else {
        assert!(false, "the anchor resolves from the model");
        return;
    };
    assert_eq!(found.block_index, index, "it resolves to the same block");
    assert_eq!(found.offset, 4, "the local offset is preserved");
    assert_eq!(
        found.start_global, expected_global,
        "the document offset is recomputed from the model"
    );
    assert_eq!(
        found.page, editor.model.blocks[index].page,
        "the page comes from the index"
    );
    assert!(!text.is_empty());
}

#[test]
fn reveal_mounts_page_and_selects_anchored_quote() {
    let mut editor = Editor::open(&synthetic_doc(400));
    editor.render(Some(200 * 1123), true);
    let index = editor.mounted[3].index;
    editor.set_selection_in_block(index, 4, 13);
    let Some(anchor) = editor.capture_anchor() else {
        assert!(false, "anchor captured");
        return;
    };
    editor.render(Some(0), true);
    let Some(found) = editor.reveal(&anchor) else {
        assert!(false, "reveal resolves the anchor");
        return;
    };
    assert_eq!(found.block_index, index);
    assert!(
        editor.mounted_indices().contains(&index),
        "reveal mounts the block's page"
    );
    assert!(
        editor.host_scroll_top >= editor.model.blocks[index].start_y,
        "the host scrolls to the anchored page"
    );
    assert_eq!(
        editor.selection_quote(),
        anchor.quote,
        "the anchored quote is selected again"
    );
}

#[test]
fn edit_before_anchor_shifts_it_via_quote() {
    let html = synthetic_doc(400);
    let mut editor = Editor::open(&html);
    editor.render(Some(200 * 1123), true);
    let block = editor.mounted[3].clone();
    let index = block.index;
    let text = editor.model.blocks[index].text.clone();
    editor.set_selection_in_block(index, 8, 15);
    let Some(anchor) = editor.capture_anchor() else {
        assert!(false, "anchor captured");
        return;
    };
    let expected = slice_chars(&text, 8, 15);
    let source_text = editor.model.blocks[index].text.clone();
    let edited = html.replacen(&source_text, &format!("NEW {source_text}"), 1);
    editor.apply_remote(&edited, Some(5));
    let Some(found) = editor.span(&anchor) else {
        assert!(false, "anchor still resolves after edit");
        return;
    };
    assert_eq!(found.text, expected, "the quote is still the anchored text");
    assert_eq!(
        found.offset,
        anchor.offset + 4,
        "the offset moved with the inserted text"
    );
    assert_eq!(found.anchor_id, anchor.anchor_id, "the block id is preserved by the diff");
}

#[test]
fn remote_head_edit_keeps_tail_anchors_resolvable() {
    let html = synthetic_doc(400);
    let mut editor = Editor::open(&html);
    ensure_anchors(&mut editor.model);
    let target = editor.model.blocks[4000].clone();
    let anchor = ModelAnchor {
        anchor_id: target.anchor_id.clone(),
        offset: 3,
        end_anchor_id: None,
        end_offset: Some(10),
        block_index: Some(4000),
        end_block_index: None,
        start_global: 0,
        end_global: 0,
        backward: false,
        quote: slice_chars(&target.text, 3, 10),
    };
    let Some(before) = editor.span(&anchor) else {
        assert!(false, "tail anchor resolves before edit");
        return;
    };
    let edited = html.replace("<h1>Page 1 heading</h1>", "<h1>Page 1 RENAMED</h1>");
    editor.apply_remote(&edited, Some(6));
    let Some(after) = editor.span(&anchor) else {
        assert!(false, "tail anchor resolves after head edit");
        return;
    };
    assert_eq!(after.anchor_id, before.anchor_id, "block identity survived the head edit");
    assert_eq!(after.start_global, before.start_global, "the tail text did not move");
    assert_eq!(after.text, anchor.quote, "the quote is intact");
}

#[test]
fn review_and_comment_chip_paths_use_virtual_anchors() {
    let review = suite("docs/modules/52_review_comments.js");
    require_contains(
        &review,
        "dataset.reviewAnchor",
        "review threads anchor by the model block id",
    );
    let anchors = suite("docs/modules/97_virtual_anchors.js");
    require_contains(
        &anchors,
        "data-review-anchor",
        "anchors module writes the model id onto mounted blocks",
    );
    let chip = suite("docs/modules/08_comments.js");
    require_contains(&chip, "anchors.capture", "the comment chip captures the model anchor");
    require_contains(&chip, "anchorId", "the comment resource is keyed by the block id");
    let html = suite("docs/docs.html");
    require_contains(
        &html,
        "/suite/docs/modules/97_virtual_anchors.js",
        "the anchors module is loaded by the real Docs page",
    );
}
