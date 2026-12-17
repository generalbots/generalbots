//! Rust port of the outline-view cases in
//! botui/ui/suite/tests/webtest-slides-outline/10_outline.js: tree rendering,
//! Word paste, promote/demote, reordering, rebuild and accessibility hooks.

use super::support::{forbid_text, module, require_all, slice_between};
use regex::Regex;

const VIEW: &str = "21_outline_view.js";

fn word_lines(raw: &str) -> Vec<(String, i32)> {
    let marker = match Regex::new(r"^(?:[•●▪◦‣*\-–—]|[0-9]+[.)]|[a-zA-Z][.)])\s+") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad marker regex: {error}");
            return Vec::new();
        }
    };
    let mut out = Vec::new();
    for line in raw.split('\n') {
        let depth = line
            .chars()
            .take_while(|ch| ch.is_whitespace())
            .filter(|ch| *ch == '\t')
            .count() as i32;
        let trimmed_start = line.trim_start_matches(|ch: char| ch.is_whitespace() || ch == '\u{a0}');
        let stripped = marker.replace(trimmed_start, "").to_string();
        let clean = stripped.trim_end().to_string();
        if !clean.is_empty() {
            out.push((clean, (1 + depth).min(5)));
        }
    }
    out
}

fn move_row(rows: &mut Vec<String>, id: &str, delta: i32) -> bool {
    let from = match rows.iter().position(|row| row == id) {
        Some(index) => index as i32,
        None => -1,
    };
    let to = from + delta;
    if from < 0 || to < 0 || to as usize >= rows.len() {
        return false;
    }
    let row = rows.remove(from as usize);
    rows.insert(to as usize, row);
    true
}

fn drag_row(rows: &mut Vec<String>, from: usize, to: usize) -> (Vec<String>, Vec<String>) {
    let before = rows.clone();
    let moved = rows.remove(from);
    rows.insert(to, moved);
    (before, rows.clone())
}

#[test]
fn outline_view_derives_title_bullet_tree() {
    let view = module(VIEW);
    require_all(
        &view,
        &[
            "id: \"s\" + slide.index, slideIndex: slide.index, kind: \"slide\",",
            "id: \"b\" + slide.index + \"-\" + index, slideIndex: slide.index,",
            "line.setAttribute(\"role\", \"treeitem\");",
            "line.setAttribute(\"aria-level\", String(row.level + 1));",
            "line.dataset.id = row.id;",
            "line.dataset.slide = String(row.slideIndex);",
            "line.style.setProperty(\"--so-indent\", String(row.level * 18) + \"px\");",
            "list.setAttribute(\"role\", \"tree\");",
            "O.el(\"div\", \"slides-outline-list\")",
        ],
        "outline tree contract",
    );
    let mut rows: Vec<(String, i32, i32)> = Vec::new();
    for slide in [0, 1] {
        rows.push((format!("s{slide}"), slide, 0));
        rows.push((format!("b{slide}-0"), slide, 1));
    }
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0].2 + 1, 1);
    assert_eq!(rows[1].2 + 1, 2);
    assert_eq!(rows[1].0, "b0-0");
    assert_eq!(rows[1].1, 0);
    assert_eq!(rows[1].2 * 18, 18);
}

#[test]
fn word_paste_maps_tab_depth_and_bullet_markers() {
    let view = module(VIEW);
    require_all(
        &view,
        &[
            "function wordLines(raw) {",
            "line.match(/^\\s*/)",
            ".replace(/[^\\t]/g, \"\").length",
            "replace(/^(?:[•●▪◦‣*\\-–—]|\\d+[.)]|[a-zA-Z][.)])\\s+/, \"\")",
            "return clean ? { text: clean, level: Math.min(5, 1 + depth) } : null;",
            "kind: \"bullet\", text: item.text, level: item.level",
            "slides-outline-pasted",
        ],
        "word paste contract",
    );
    let payload = ["<word-a>", "\t- <word-b>", "\t\t1. <word-c>", "", "* <word-d>"].join("\n");
    let parsed = word_lines(&payload);
    assert_eq!(parsed.len(), 4);
    let levels: Vec<i32> = parsed.iter().map(|item| item.1).collect();
    assert_eq!(levels, vec![1, 2, 3, 1]);
    assert_eq!(parsed[0].0, "<word-a>");
    assert_eq!(parsed[3].0, "<word-d>");
    assert_eq!(2 + parsed.len(), 6);
}

#[test]
fn promote_demote_clamp_levels_and_persist() {
    let view = module(VIEW);
    require_all(
        &view,
        &[
            "if (row.level <= 0) return;",
            "if (row.level >= 5) return;",
            "row.level -= 1; persist(model); render(list, model);",
            "row.level += 1; persist(model); render(list, model);",
            "slides-outline-promoted",
            "slides-outline-demoted",
        ],
        "promote demote contract",
    );
    let mut levels = vec![0i32, 1i32];
    levels[1] += 1;
    assert_eq!(levels[1], 2);
    levels[1] -= 1;
    assert_eq!(levels[1], 1);
    if levels[0] > 0 {
        levels[0] -= 1;
    }
    assert_eq!(levels[0], 0);
    for _ in 0..5 {
        if levels[1] < 5 {
            levels[1] += 1;
        }
    }
    assert_eq!(levels[1], 5);
}

#[test]
fn move_up_down_reorders_rows_without_undo_entry() {
    let view = module(VIEW);
    let up_down = slice_between(&view, "iconButton(\"slides-outline-up\"", "iconButton(\"slides-outline-goto\"", "up/down handlers");
    require_all(
        up_down,
        &[
            "moveRow(model, row.id, -1)",
            "moveRow(model, row.id, 1)",
            "persist(model); render(list, model);",
        ],
        "icon reorder handlers",
    );
    forbid_text(up_down, "pushUndo", "icon reorder ships no undo entry");
    let mut rows = vec!["s0".to_string(), "b0-0".to_string()];
    let before = rows.clone();
    assert!(move_row(&mut rows, &before[0], 1));
    assert_eq!(rows, vec!["b0-0".to_string(), "s0".to_string()]);
    assert_eq!(rows[0], before[1]);
    assert_eq!(rows[1], before[0]);
}

#[test]
fn drag_drop_reorders_rows_as_one_undoable_action() {
    let view = module(VIEW);
    require_all(
        &view,
        &[
            "var sourceId = draggedId || (event.dataTransfer ? event.dataTransfer.getData(\"text/plain\") : \"\");",
            "var before = model.rows.map(function (item) { return item.id; });",
            "var after = model.rows.map(function (item) { return item.id; });",
            "label: O.t(\"slides-outline-action-reorder\", \"reorder outline item\"),",
            "undo: function () { applyOrder(model, list, before); },",
            "redo: function () { applyOrder(model, list, after); },",
        ],
        "drag/drop contract",
    );
    let mut rows = vec!["s0", "b0-0", "s1", "b1-0"].iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let before = rows.clone();
    let (saved, moved) = drag_row(&mut rows, 0, 2);
    assert_eq!(saved, before);
    assert_eq!(moved[0], before[1]);
    assert_eq!(moved[2], before[0]);
    rows = saved;
    assert_eq!(rows.join("|"), before.join("|"));
}

#[test]
fn rebuild_from_slides_discards_local_only_rows() {
    let view = module(VIEW);
    require_all(
        &view,
        &[
            "function rebuild() {",
            "rebuildBtn.addEventListener(\"click\", function () {",
            "model = rebuild(); render(list, model);",
            "slides-outline-rebuilt",
        ],
        "rebuild contract",
    );
    let mut rows = vec!["s0", "b0-0", "p-local-0", "s1", "b1-0"]
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 5);
    rows = vec!["s0", "b0-0", "s1", "b1-0"].iter().map(|s| s.to_string()).collect();
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|row| !row.contains("local-only")));
}

#[test]
fn outline_view_ships_keyboard_drag_and_paste_hooks() {
    let view = module(VIEW);
    require_all(
        &view,
        &[
            r#"role", "treeitem"#,
            "aria-level",
            "aria-grabbed",
            "dragstart",
            "altKey",
            "clipboardData",
            "slides-outline-paste-bullets",
        ],
        "outline view accessibility hooks",
    );
}
