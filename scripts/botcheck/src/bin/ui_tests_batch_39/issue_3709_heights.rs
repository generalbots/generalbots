use super::editor::Editor;
use super::heights::{height_index, node_height};
use super::model::Model;
use super::support::{require_contains, suite, synthetic_doc};

fn stamp_heights(editor: &mut Editor, height: i64) {
    for node in &mut editor.mounted {
        node.offset_height = height;
    }
}

#[test]
fn measuring_window_writes_real_heights_into_model() {
    let mut editor = Editor::open(&synthetic_doc(400));
    stamp_heights(&mut editor, 60);
    assert_eq!(
        editor.model.blocks[0].measured_height, 0,
        "the model starts with estimates only"
    );
    let result = editor.measure_heights();
    assert!(result.measured > 3, "every mounted block was measured");
    assert!(result.changed > 3, "measured heights differ from estimates");
    let index = editor.mounted[0].index;
    assert_eq!(
        editor.model.blocks[index].measured_height, 60,
        "the real height is stored"
    );
    assert!(editor.model.blocks[index].measured, "the block is marked measured");
    assert!(editor.model.measured, "the model records that it has measurements");
}

#[test]
fn measured_heights_drive_page_and_offset_index() {
    let mut model = Model::build(&synthetic_doc(3));
    let first = model.blocks[0].clone();
    let estimate = if first.measured_height > 0 {
        first.measured_height
    } else {
        first.height
    };
    assert_eq!(first.height, estimate, "an unmeasured block uses its estimate");
    model.blocks[0].measured_height = 5000;
    model.reindex();
    assert_eq!(model.blocks[0].height, 5000, "reindex prefers the measured height");
    assert_eq!(
        model.blocks[1].start_y, 5000,
        "later blocks start below the measured block"
    );
    assert_eq!(model.blocks[1].page, 1, "the next block moves to the next page");
    assert!(model.page_count >= 3, "the page count follows the measured index");
}

#[test]
fn measurement_keeps_reader_on_same_block_offset() {
    let mut editor = Editor::open(&synthetic_doc(400));
    let top = 200 * 1123;
    editor.render(Some(top), true);
    let count = editor.mounted.len();
    let node = editor.mounted[4.min(count - 1)].clone();
    let index = node.index;
    let block = editor.model.blocks[index].clone();
    let host_top = block.start_y + 12;
    editor.host_scroll_top = host_top;
    editor.render(Some(host_top), true);
    let before = editor.model.blocks[index].start_y;
    stamp_heights(&mut editor, 50);
    let result = editor.measure_heights();
    assert!(result.changed > 3, "the measurement changed the index");
    let kept_index = editor.model.index_of_id(&block.id, index);
    let kept = editor.model.blocks[kept_index].clone();
    assert!(kept.start_y != before, "the anchored block moved in the index");
    assert_eq!(
        editor.host_scroll_top,
        kept.start_y + 12,
        "the host keeps the same 12px offset inside the anchored block"
    );
}

#[test]
fn repeated_measurement_with_equal_heights_is_noop() {
    let mut editor = Editor::open(&synthetic_doc(400));
    stamp_heights(&mut editor, 60);
    editor.measure_heights();
    let scroll = editor.host_scroll_top;
    let first = editor.model.blocks[0].uid;
    stamp_heights(&mut editor, 60);
    let result = editor.measure_heights();
    assert_eq!(result.changed, 0, "equal heights do not rewrite the model");
    assert_eq!(editor.host_scroll_top, scroll, "the reader does not move");
    assert_eq!(editor.model.blocks[0].uid, first, "no block is rebuilt");
}

#[test]
fn height_index_is_sorted_model_projection() {
    let mut model = Model::build(&synthetic_doc(400));
    model.blocks[1].measured_height = 44;
    model.reindex();
    let index = height_index(&model);
    assert_eq!(index.len(), model.blocks.len(), "one entry per top-level block");
    let mut previous = -1i64;
    for entry in &index {
        assert!(entry.start_y >= previous, "offsets are monotonic");
        previous = entry.start_y;
        assert!(entry.end_y >= entry.start_y, "a block never ends before it starts");
        assert!(entry.page < model.page_count.max(1), "every entry carries its page");
    }
    assert_eq!(index[1].height, 44, "the measured height is in the index");
    assert!(index[1].measured, "the entry says it was measured");
    assert_eq!(
        index[index.len() - 1].end_y, model.indexed_height,
        "the last block ends at the indexed height"
    );
}

#[test]
fn node_height_prefers_layout_rect_over_offset_height() {
    assert_eq!(node_height(Some(41.6), 30), 42, "a fractional rect height is rounded");
    assert_eq!(node_height(Some(0.0), 30), 30, "a zero rect falls back to offsetHeight");
    assert_eq!(node_height(None, 0), 0, "no layout height reads as zero");
}

#[test]
fn image_load_triggers_measurement_tick() {
    let html = format!("<figure>Hero image</figure>{}", synthetic_doc(12));
    let mut editor = Editor::open(&html);
    assert_eq!(
        editor.mounted.iter().filter(|node| node.tag == "img").count(),
        1,
        "the mounted window holds the image block"
    );
    let Some(image_pos) = editor.mounted.iter().position(|node| node.tag == "img") else {
        assert!(false, "image node");
        return;
    };
    assert_eq!(
        editor.mounted[image_pos].listeners_load, 1,
        "the load listener is bound at mount"
    );
    editor.mounted[image_pos].offset_height = 320;
    editor.immediate_timeouts = true;
    assert!(editor.dispatch_image_load());
    let block = editor.model.blocks[0].clone();
    assert_eq!(block.measured_height, 320, "the image height reached the model");
    assert_eq!(block.kind, "figure", "the image block keeps its kind");
    assert!(
        editor.model.blocks[1].start_y >= 320,
        "following text starts below the image"
    );
}

#[test]
fn docs_page_loads_measurement_module() {
    let html = suite("docs/docs.html");
    require_contains(
        &html,
        "/suite/docs/modules/94e_virtual_measure.js",
        "the measure module is loaded by the real Docs page",
    );
    let source = suite("docs/modules/94e_virtual_measure.js");
    require_contains(&source, "getBoundingClientRect", "heights come from the layout");
    require_contains(&source, "requestAnimationFrame", "measurement ticks are coalesced");
    require_contains(&source, "querySelectorAll(\"img\")", "image loads are watched");
}
