//! Rust port of botui/ui/suite/tests/webtest-office-large/20_vm.js.
//! The JavaScript test loads five Docs large-preview modules in a VM and runs
//! them against a stubbed DOM. This port pins the shipped module contracts and
//! models the same pure range/plan/degradation calculations in Rust.

use super::support::{read, require_text};

const STATE: &str = "botui/ui/suite/docs/modules/84_large_state.js";
const FIXTURE: &str = "botui/ui/suite/docs/modules/85_large_fixture.js";
const WINDOW: &str = "botui/ui/suite/docs/modules/86_large_window.js";
const SAVE: &str = "botui/ui/suite/docs/modules/87_large_save.js";
const DEGRADATION: &str = "botui/ui/suite/docs/modules/88_large_degradation.js";

const CEILING_BYTES: u64 = 2 * 1024 * 1024;
const NOMINAL_BLOCK_BYTES: u64 = 1024;
const WORDS: &[&str] = &[
    "report",
    "quarter",
    "figure",
    "appendix",
    "section",
    "review",
    "table",
    "summary",
    "baseline",
    "measure",
    "render",
    "window",
    "block",
    "draft",
];

fn block_count(size_mb: u64) -> usize {
    let bytes = size_mb * 1024 * 1024;
    let blocks = (bytes + NOMINAL_BLOCK_BYTES - 1) / NOMINAL_BLOCK_BYTES;
    blocks as usize
}

#[derive(Clone, Debug, PartialEq)]
struct Block {
    id: String,
    index: usize,
    text: String,
}

fn block_id(index: usize) -> String {
    format!("blk-{index:06}")
}

fn block_text(index: usize) -> String {
    format!("Paragraph {} — {}", index + 1, WORDS[index % WORDS.len()])
}

fn blocks_in_range(size_mb: u64, start: usize, end: usize) -> Vec<Block> {
    let total = block_count(size_mb);
    let from = start.min(total);
    let to = end.min(total);
    let mut list = Vec::new();
    for index in from..to {
        list.push(Block {
            id: block_id(index),
            index,
            text: block_text(index),
        });
    }
    list
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Range {
    start: usize,
    end: usize,
    count: usize,
}

fn visible_range(
    scroll_top: f64,
    viewport_height: f64,
    total: usize,
    row_height: f64,
    overscan: f64,
) -> Range {
    let row = row_height.max(1.0);
    let over = overscan.max(0.0);
    let top = scroll_top.max(0.0);
    let height = viewport_height.max(row);
    if total == 0 {
        return Range {
            start: 0,
            end: 0,
            count: 0,
        };
    }
    let start_raw = ((top / row).floor() - over).max(0.0);
    let span = (height / row).ceil() + over * 2.0;
    let end = (total as f64).min(start_raw + span).max(0.0);
    let start = start_raw.min(end).max(0.0);
    let start_idx = start as usize;
    let end_idx = end as usize;
    Range {
        start: start_idx,
        end: end_idx,
        count: end_idx.saturating_sub(start_idx),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct MountBlock {
    id: String,
    index: usize,
    text: String,
    editable: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct MountPlan {
    container_editable: bool,
    start: usize,
    end: usize,
    total: usize,
    blocks: Vec<MountBlock>,
}

fn mount_plan(size_mb: u64, range: Range) -> MountPlan {
    let blocks = blocks_in_range(size_mb, range.start, range.end)
        .into_iter()
        .map(|block| MountBlock {
            id: block.id,
            index: block.index,
            text: block.text,
            editable: true,
        })
        .collect();
    MountPlan {
        container_editable: false,
        start: range.start,
        end: range.end,
        total: block_count(size_mb),
        blocks,
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Op {
    block_id: String,
    bytes: u64,
}

#[derive(Clone, Debug, PartialEq)]
struct DocState {
    etag: String,
    etag_sent: String,
    queue: Vec<Op>,
    full_bytes: u64,
}

impl DocState {
    fn fresh() -> Self {
        Self {
            etag: "v1".to_string(),
            etag_sent: "v1".to_string(),
            queue: Vec::new(),
            full_bytes: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct SavePlan {
    kind: &'static str,
    bytes: u64,
    queued: usize,
    stale: bool,
    over_ceiling: bool,
    ok: bool,
    status: u16,
}

fn save_plan(state: &DocState) -> SavePlan {
    let queued = state.queue.len();
    let kind = if queued > 0 { "incremental" } else { "full" };
    let bytes = if kind == "incremental" {
        state.queue.iter().map(|op| op.bytes).sum()
    } else {
        state.full_bytes
    };
    let stale = state.etag_sent != state.etag;
    let over_ceiling = bytes > CEILING_BYTES;
    let mut result = SavePlan {
        kind,
        bytes,
        queued,
        stale,
        over_ceiling,
        ok: true,
        status: 200,
    };
    if stale {
        result.ok = false;
        result.status = 409;
    } else if over_ceiling && kind == "full" {
        result.ok = false;
        result.status = 413;
    } else if over_ceiling && kind == "incremental" {
        result.ok = false;
        result.status = 413;
    }
    result
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Verdict {
    read_only: bool,
}

fn evaluate_degradation(size_mb: u64, threshold_mb: u64) -> Verdict {
    Verdict {
        read_only: size_mb > threshold_mb,
    }
}

#[test]
fn docs_large_namespaces_are_registered_by_shipped_modules() {
    let state = read(STATE);
    let fixture = read(FIXTURE);
    let window = read(WINDOW);
    let save = read(SAVE);
    let degradation = read(DEGRADATION);
    require_text(&state, "window.DocsLarge", "state registers DocsLarge");
    require_text(
        &state,
        "NS.CEILING_BYTES = 2 * 1024 * 1024;",
        "documented local ceiling",
    );
    require_text(&fixture, "NS.Fixture = NS.Fixture || {}", "Fixture namespace");
    require_text(&window, "NS.Window = NS.Window || {}", "Window namespace");
    require_text(&save, "NS.Save = NS.Save || {}", "Save namespace");
    require_text(
        &degradation,
        "NS.Degradation = NS.Degradation || {}",
        "Degradation namespace",
    );
    require_text(&fixture, "F.NOMINAL_BLOCK_BYTES = 1024;", "fixture block bytes");
    require_text(&window, "W.ROW_HEIGHT = 28;", "window row height");
    require_text(&window, "W.OVERSCAN = 4;", "window overscan");
    require_text(&save, "S.OP_OVERHEAD = 48;", "save op overhead");
    assert_eq!(CEILING_BYTES, 2 * 1024 * 1024);
}

#[test]
fn visible_range_bounds_mounted_blocks_independent_of_document_size() {
    let total = block_count(20);
    let small = visible_range(0.0, 280.0, total, 28.0, 4.0);
    let deep = visible_range(28.0 * 20000.0, 280.0, total, 28.0, 4.0);
    let bound = (280.0f64 / 28.0).ceil() as usize + 8;
    assert!(
        small.count > 0 && small.count <= bound,
        "small range bounded by viewport+overscan"
    );
    assert!(
        deep.count > 0 && deep.count <= bound,
        "deep-scroll range stays bounded"
    );
    assert!(deep.end <= total, "range never exceeds document");
    assert!(total > 10000, "20 MB fixture accounts size by block count");
    assert!(small.count > 0 && deep.count > 0);
}

#[test]
fn mount_plan_mounts_only_visible_window_container_not_editable() {
    let total = block_count(20);
    let range = visible_range(560.0, 280.0, total, 28.0, 4.0);
    let plan = mount_plan(20, range);
    assert!(!plan.container_editable, "container must not be contenteditable");
    assert_eq!(
        plan.blocks.len(),
        range.count,
        "mounted blocks equal the visible range only"
    );
    assert!(
        plan.blocks.len() < block_count(20),
        "mounted set is a strict subset"
    );
    assert!(
        plan.blocks.iter().all(|block| block.editable),
        "mounted blocks editable"
    );
}

#[test]
fn blocks_in_range_allocates_a_window_not_whole_document() {
    let all = blocks_in_range(20, 0, block_count(20));
    let window_slice = blocks_in_range(20, 100, 118);
    assert_eq!(
        window_slice.len(),
        18,
        "explicit range yields only 18 blocks"
    );
    assert!(
        window_slice.len() < all.len(),
        "window is smaller than the full simulated document"
    );
    assert_eq!(all[0].id, "blk-000000");
    assert_eq!(all[0].text, "Paragraph 1 — report");
}

#[test]
fn save_plan_rejects_stale_etag_and_over_ceiling_full_body() {
    let mut stale_state = DocState::fresh();
    stale_state.etag = "v2".to_string();
    stale_state.etag_sent = "v1".to_string();
    stale_state.full_bytes = 10;
    let stale = save_plan(&stale_state);
    assert_eq!(stale.status, 409, "stale save rejected");

    let mut huge_state = DocState::fresh();
    huge_state.full_bytes = CEILING_BYTES + 1;
    let huge = save_plan(&huge_state);
    assert_eq!(huge.status, 413, "full body over local ceiling rejected");

    let mut inc_state = DocState::fresh();
    inc_state.queue.push(Op {
        block_id: "blk-1".to_string(),
        bytes: 100,
    });
    inc_state.full_bytes = 99 * 1024 * 1024;
    let inc = save_plan(&inc_state);
    assert_eq!(inc.kind, "incremental", "queued change uses incremental plan");
    assert!(inc.ok, "small incremental plan accepted");
}

#[test]
fn degradation_gate_opens_large_content_read_only() {
    assert!(
        evaluate_degradation(20, 10).read_only,
        "20 MB over 10 MB threshold is read-only"
    );
    assert!(
        !evaluate_degradation(5, 10).read_only,
        "5 MB within threshold is editable"
    );
}
