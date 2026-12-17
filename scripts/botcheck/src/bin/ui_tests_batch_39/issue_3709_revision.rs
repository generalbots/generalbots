use super::editor::Editor;
use super::model::{slice_chars, Model};
use super::support::{require_contains, suite, synthetic_doc};

#[test]
fn built_model_carries_revision_one_on_model_and_every_block() {
    let model = Model::build(&synthetic_doc(3));
    assert_eq!(model.revision, 1, "a freshly built model starts at revision 1");
    assert!(
        model.blocks.iter().all(|block| block.rev == 1),
        "every indexed block records the revision it was built at"
    );
}

#[test]
fn unchanged_snapshot_reuses_every_block_object() {
    let html = synthetic_doc(400);
    let mut model = Model::build(&html);
    let total = model.blocks.len();
    let first = model.blocks[0].uid;
    let last = model.blocks[total - 1].uid;
    model.blocks[5].measured_height = 40;
    let summary = model.apply_snapshot(&html, Some(2));
    assert_eq!(summary.reused, total, "all 4399 blocks are reused by reference");
    assert_eq!(summary.changed.len(), 0, "nothing is re-parsed");
    assert_eq!(model.blocks[0].uid, first, "the first block object is identical");
    assert_eq!(
        model.blocks[total - 1].uid, last,
        "the last block object is identical"
    );
    assert_eq!(model.blocks[5].measured_height, 40, "measured height survives the diff");
    assert_eq!(model.revision, 2, "the applied revision is recorded");
}

#[test]
fn remote_edit_reparses_only_the_changed_page() {
    let html = synthetic_doc(400);
    let mut model = Model::build(&html);
    let head = model.blocks[0].uid;
    let tail = model.blocks[model.blocks.len() - 1].uid;
    let edited = html.replace(
        "page 300 paragraph 5 report",
        "page 300 paragraph 5 REMOTE report",
    );
    let summary = model.apply_snapshot(&edited, Some(7));
    assert_eq!(summary.revision, 7, "the caller's revision wins");
    assert_eq!(summary.changed.len(), 1, "one paragraph was rewritten");
    let changed = summary.changed[0];
    assert!(
        changed > 3260 && changed < 3400,
        "the changed block is on page 300, not at the head"
    );
    assert_eq!(model.blocks[0].uid, head, "page 1 keeps its block object");
    assert_eq!(
        model.blocks[model.blocks.len() - 1].uid, tail,
        "page 400 keeps its block object"
    );
    assert!(
        model.blocks[changed].text.contains("REMOTE"),
        "the model carries the remote text"
    );
    assert!(
        model.blocks.iter().all(|block| block.rev == 7),
        "every block is stamped with the new revision"
    );
}

#[test]
fn typing_undo_and_redo_bump_live_model_revision() {
    let mut editor = Editor::open(&synthetic_doc(400));
    let start = editor.revision;
    assert_eq!(start, 1, "the attached controller mirrors model revision 1");
    let node = editor.mounted[2].clone();
    let index = node.index;
    editor.begin_input(index);
    editor.modify_node_text(2, " typed");
    assert!(editor.commit_input());
    assert_eq!(
        editor.model.revision,
        start + 1,
        "a committed keystroke bumps the revision"
    );
    assert_eq!(
        editor.revision,
        start + 1,
        "the controller revision follows the model"
    );
    assert!(editor.undo(), "undo applies");
    assert_eq!(editor.model.revision, start + 2, "undo is its own revision");
    assert!(editor.redo(), "redo applies");
    assert_eq!(editor.model.revision, start + 3, "redo is its own revision");
    assert!(
        editor.model.blocks[index].text.contains("typed"),
        "redo restored the typed text"
    );
}

#[test]
fn stale_remote_revision_is_a_noop() {
    let html = synthetic_doc(20);
    let mut editor = Editor::open(&html);
    let before = editor.model.blocks[0].uid;
    let revision = editor.revision;
    let summary = editor.apply_remote(&html, Some(revision));
    assert!(!summary.applied, "same revision and same body is not applied");
    assert_eq!(editor.model.blocks[0].uid, before, "no block was touched");
}

#[test]
fn remote_edit_far_away_keeps_anchor_and_caret() {
    let html = synthetic_doc(400);
    let mut editor = Editor::open(&html);
    let top = 200 * 1123;
    editor.render(Some(top), true);
    let index = editor.mounted[2].index;
    let block_text = editor.model.blocks[index].text.clone();
    editor.set_selection_in_block(index, 5, 9);
    let caret = slice_chars(&block_text, 5, 9);
    let Some(saved) = editor.capture_selection() else {
        assert!(false, "selection captured");
        return;
    };
    editor.pending_selection = Some(saved.clone());
    let anchor_block = editor.model.blocks[index].clone();
    let anchor_y = anchor_block.start_y;
    let edited = html.replace(
        "page 350 paragraph 4 report",
        "page 350 paragraph 4 REMOTE report",
    );
    let summary = editor.apply_remote(&edited, Some(9));
    assert!(summary.applied, "the remote body is applied");
    assert_eq!(editor.model.revision, 9, "the model moved to the remote revision");
    let kept_index = editor.model.index_of_id(&anchor_block.id, index);
    let Some(kept) = editor.model.blocks.get(kept_index) else {
        assert!(false, "anchor resolves by id");
        return;
    };
    assert_eq!(kept.id, anchor_block.id, "the anchor paragraph still resolves by block id");
    let expected_scroll = kept.start_y + (top - anchor_y);
    assert!(
        (editor.host_scroll_top - expected_scroll).abs() <= 1,
        "the reader stays on the same paragraph offset"
    );
    assert!(editor.restore_selection(saved), "the caret saved before the update restores");
    assert_eq!(
        editor.selection_quote(),
        caret,
        "the caret covers the same characters after the update"
    );
    assert!(
        editor.model.serialize().contains("REMOTE"),
        "the saved body carries the remote text"
    );
}

#[test]
fn inner_html_assignment_goes_through_revision_diff() {
    let html = synthetic_doc(400);
    let mut editor = Editor::open(&html);
    let head = editor.model.blocks[0].uid;
    let count = editor.model.blocks.len();
    editor.model.blocks[4].measured_height = 55;
    let revision = editor.model.revision;
    let edited = html.replace(
        "page 250 paragraph 2 report",
        "page 250 paragraph 2 REMOTE report",
    );
    editor.assign_inner_html(&edited);
    assert_eq!(
        editor.model.blocks[0].uid, head,
        "a whole-body assignment reuses unchanged pages"
    );
    assert_eq!(
        editor.model.blocks[4].measured_height, 55,
        "measured heights survive the assignment"
    );
    assert!(
        editor.model.revision > revision,
        "the assignment bumps the revision"
    );
    assert!(
        editor.serialize().contains("REMOTE"),
        "the model carries the new body"
    );
    assert_eq!(editor.model.blocks.len(), count, "block count stays indexed");
}

#[test]
fn docs_page_loads_revision_module_after_controller() {
    let html = suite("docs/docs.html");
    let integration_at = html
        .find("/suite/docs/modules/96_virtual_integration.js")
        .unwrap_or(usize::MAX);
    let revision_at = html
        .find("/suite/docs/modules/94d_virtual_revision.js")
        .unwrap_or(0);
    assert!(
        integration_at != usize::MAX && revision_at > integration_at,
        "94d loads after the controller it decorates"
    );
    let source = suite("docs/modules/94d_virtual_revision.js");
    require_contains(&source, "applySnapshot", "the diff is exported");
    require_contains(&source, "applyRemote", "the remote feed is exported");
    require_contains(
        &source,
        "Object.defineProperty(ctrl.article, \"innerHTML\"",
        "whole-body assignments route through the diff",
    );
}
