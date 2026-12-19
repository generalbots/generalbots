//! Port of `botui/ui/suite/tests/webtest-docs-large/10_fixture_window.js` (#2533).

use super::support::{require_match, require_text, suite};
use regex::Regex;
use serde_json::json;
use std::collections::BTreeMap;

const WORDS: &[&str] = &[
    "report", "quarter", "figure", "appendix", "section", "review", "table",
    "summary", "baseline", "measure", "render", "window", "block", "draft",
];

#[derive(Clone, Debug, PartialEq)]
struct Block {
    id: String,
    index: i64,
    text: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Visible {
    start: i64,
    end: i64,
    count: i64,
}

#[derive(Clone, Debug, PartialEq)]
struct PlanBlock {
    id: String,
    index: i64,
    text: String,
    editable: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Plan {
    container_editable: bool,
    start: i64,
    end: i64,
    total: i64,
    blocks: Vec<PlanBlock>,
}

#[derive(Default)]
struct Host {
    attrs: BTreeMap<String, String>,
    children: Vec<HostNode>,
}

#[derive(Default)]
struct HostNode {
    attrs: BTreeMap<String, String>,
    text: String,
}

fn bytes_for_mb(size_mb: i64) -> usize {
    (size_mb * 1024 * 1024) as usize
}

fn block_count(size_mb: i64) -> usize {
    (bytes_for_mb(size_mb) + 1023) / 1024
}

fn manifest(size_mb: i64) -> serde_json::Value {
    let mb = size_mb;
    json!({
        "sizeMb": mb,
        "blockCount": block_count(mb),
        "nominalBytes": bytes_for_mb(mb),
        "nominalBlockBytes": 1024,
    })
}

fn block_id(index: i64) -> String {
    let n = index.max(0);
    format!("blk-{n:06}")
}

fn block_text(index: i64) -> String {
    let n = index.max(0) as usize;
    format!("Paragraph {} — {}", n + 1, WORDS[n % WORDS.len()])
}

fn blocks_in_range(size_mb: i64, start: i64, end: i64) -> Vec<Block> {
    let total = block_count(size_mb) as i64;
    let from = start.max(0);
    let to = end.min(total);
    let mut list = Vec::new();
    if from < to {
        for index in from..to {
            list.push(Block { id: block_id(index), index, text: block_text(index) });
        }
    }
    list
}

fn visible_range(
    scroll_top: i64,
    viewport_height: i64,
    total: i64,
    row_height: i64,
    overscan: i64,
) -> Visible {
    let row = (if row_height == 0 { 28 } else { row_height }).max(1);
    let over = overscan.max(0);
    let top = scroll_top.max(0);
    let height = (if viewport_height == 0 { row } else { viewport_height }).max(row);
    let count = total.max(0);
    if count == 0 {
        return Visible { start: 0, end: 0, count: 0 };
    }
    let mut start = (top / row - over).max(0);
    let span = (height + row - 1) / row + over * 2;
    let end = (start + span).min(count);
    start = start.max(0).min(end);
    Visible { start, end, count: end - start }
}

fn mount_plan(size_mb: i64, range: &Visible) -> Plan {
    let blocks = blocks_in_range(size_mb, range.start, range.end)
        .into_iter()
        .map(|block| PlanBlock {
            id: block.id,
            index: block.index,
            text: block.text,
            editable: true,
        })
        .collect();
    Plan {
        container_editable: false,
        start: range.start,
        end: range.end,
        total: block_count(size_mb) as i64,
        blocks,
    }
}

fn substitute(template: &str, params: &[(&str, String)]) -> String {
    let mut out = template.to_string();
    for (name, value) in params {
        let pattern = format!(r"\{{\s*\$?{name}\s*\}}");
        let rx = match Regex::new(&pattern) {
            Ok(rx) => rx,
            Err(_) => continue,
        };
        out = rx.replace_all(&out, value.as_str()).into_owned();
    }
    out
}

fn label(plan: &Plan) -> String {
    substitute(
        "Mounted range: { $s }–{ $e } of { $t }",
        &[
            ("s", plan.start.to_string()),
            ("e", plan.end.to_string()),
            ("t", plan.total.to_string()),
        ],
    )
}

fn mount(host: &mut Host, plan: &Plan, editable: bool) {
    host.children.clear();
    let enabled = editable;
    for block in &plan.blocks {
        let mut attrs = BTreeMap::new();
        attrs.insert("data-block-id".to_string(), block.id.clone());
        let editable_value = if enabled && block.editable { "true" } else { "false" };
        attrs.insert("contenteditable".to_string(), editable_value.to_string());
        host.children.push(HostNode { attrs, text: block.text.clone() });
    }
}

#[test]
fn large_10_fixture_sizes_map_to_block_counts_and_bytes() {
    let fixture = suite("docs/modules/85_large_fixture.js");
    require_text(&fixture, "F.NOMINAL_BLOCK_BYTES = 1024;", "nominal block bytes");
    require_text(&fixture, "function bytesForMb(sizeMb) { return Math.round(Number(sizeMb) * 1024 * 1024); }", "bytesForMb");
    require_text(&fixture, "return Math.ceil(bytesForMb(sizeMb) / F.NOMINAL_BLOCK_BYTES);", "blockCount");
    assert_eq!(bytes_for_mb(5), 5 * 1024 * 1024);
    assert_eq!(bytes_for_mb(10), 10 * 1024 * 1024);
    assert_eq!(bytes_for_mb(20), 20 * 1024 * 1024);
    assert_eq!(block_count(5), 5120);
    assert_eq!(block_count(10), 10240);
    assert_eq!(block_count(20), 20480);
    assert_eq!(
        manifest(10),
        json!({"sizeMb": 10, "blockCount": 10240, "nominalBytes": 10485760, "nominalBlockBytes": 1024})
    );
}

#[test]
fn large_10_fixture_block_ids_and_text_are_deterministic() {
    let fixture = suite("docs/modules/85_large_fixture.js");
    let pattern = WORDS
        .iter()
        .map(|word| format!("\"{word}\""))
        .collect::<Vec<_>>()
        .join(r#"\s*,\s*"#);
    require_match(&fixture, &pattern, "fixture word cycle");
    require_text(&fixture, "while (tail.length < 6) tail = \"0\" + tail;", "six-digit id padding");
    require_text(&fixture, "return \"blk-\" + tail;", "block id prefix");
    assert_eq!(block_id(0), "blk-000000");
    assert_eq!(block_id(20478), "blk-020478");
    assert_eq!(block_id(-3), "blk-000000");
    assert_eq!(block_text(0), "Paragraph 1 — report");
    assert_eq!(block_text(13), "Paragraph 14 — draft");
    assert_eq!(block_text(14), "Paragraph 15 — report");
    assert!(block_text(20479).len() < 40);
}

#[test]
fn large_10_fixture_materialises_only_requested_range() {
    let fixture = suite("docs/modules/85_large_fixture.js");
    require_text(&fixture, "var from = Math.max(0, Math.floor(start) || 0);", "range start clamp");
    require_text(&fixture, "var to = Math.min(total, Math.floor(end) || 0);", "range end clamp");
    let first = blocks_in_range(5, 0, 3);
    assert_eq!(first.len(), 3);
    assert_eq!(first[0].id, "blk-000000");
    assert_eq!(first[2].index, 2);
    assert_eq!(blocks_in_range(5, -5, 3).len(), 3);
    assert_eq!(blocks_in_range(5, 10, 99999).len(), 5110);
    let tail = blocks_in_range(20, 20478, 20480);
    assert_eq!(tail.len(), 2);
    assert_eq!(tail[1].id, "blk-020479");
}

#[test]
fn large_10_window_visible_range_stays_bounded() {
    let window = suite("docs/modules/86_large_window.js");
    require_text(&window, "W.ROW_HEIGHT = 28;", "row height");
    require_text(&window, "W.OVERSCAN = 4;", "overscan");
    require_text(&window, "var start = Math.max(0, Math.floor(top / row) - over);", "window start formula");
    require_text(&window, "var span = Math.ceil(height / row) + over * 2;", "window span formula");
    require_text(&window, "var end = Math.min(count, start + span);", "window end clamp");
    let small = visible_range(0, 168, 5120, 28, 4);
    let large = visible_range(0, 168, 20480, 28, 4);
    assert_eq!(small.count, 14);
    assert_eq!(large.count, 14);
    assert!(large.count <= 14 && small.count <= 14);
    let middle = visible_range(2800, 168, 20480, 28, 4);
    assert_eq!(middle.start, 96);
    assert_eq!(middle.end, 110);
    assert_eq!(middle.count, 14);
    assert_eq!(visible_range(0, 168, 0, 28, 4), Visible { start: 0, end: 0, count: 0 });
    assert_eq!(visible_range(-100, 0, 100, 28, 4), Visible { start: 0, end: 9, count: 9 });
}

#[test]
fn large_10_window_mount_plan_keeps_ids_and_container_non_editable() {
    let window = suite("docs/modules/86_large_window.js");
    require_text(&window, "containerEditable: false,", "container never editable");
    require_text(&window, "editable: true", "blocks individually editable");
    let range = visible_range(2800, 168, 20480, 28, 4);
    let plan = mount_plan(20, &range);
    assert!(!plan.container_editable);
    assert_eq!(plan.total, 20480);
    assert_eq!(plan.blocks.len(), 14);
    assert_eq!(plan.blocks[0].id, "blk-000096");
    assert_eq!(plan.blocks[13].id, "blk-000109");
    assert!(plan.blocks.iter().all(|block| block.editable));
    assert_eq!(label(&plan), "Mounted range: 96–110 of 20480");
    require_text(&window, "return tr(\"docs-large-window\", \"Mounted range: { $s }–{ $e } of { $t }\",", "label key and template");
}

#[test]
fn large_10_window_mount_writes_blocks_with_scoped_editable() {
    let window = suite("docs/modules/86_large_window.js");
    require_text(&window, "host.textContent = \"\";", "remount clears host");
    require_text(&window, "node.setAttribute(\"data-block-id\", block.id);", "block id attribute");
    require_text(&window, "node.setAttribute(\"contenteditable\", enabled && block.editable ? \"true\" : \"false\");", "scoped contenteditable");
    require_text(&window, "host.appendChild(node);", "block appended");
    let plan = mount_plan(20, &visible_range(2800, 168, 20480, 28, 4));
    let mut host = Host::default();
    mount(&mut host, &plan, true);
    assert_eq!(host.children.len(), 14);
    assert_eq!(host.attrs.get("contenteditable"), None);
    assert_eq!(host.children[0].attrs.get("data-block-id").map(|s| s.as_str()), Some("blk-000096"));
    assert_eq!(host.children[0].attrs.get("contenteditable").map(|s| s.as_str()), Some("true"));
    assert!(host.children[0].text.starts_with("Paragraph 97 —"));
    mount(&mut host, &plan, false);
    assert_eq!(host.children.len(), 14);
    assert_eq!(host.children[0].attrs.get("contenteditable").map(|s| s.as_str()), Some("false"));
}
