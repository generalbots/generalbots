//! Table selection, commit environment, replacement and design-state helpers.

use super::table_dom::{parse_table_html, TableDom};
use super::table_model::{build_model, cell_at, layout};

#[derive(Clone, Debug)]
pub(super) struct Range {
    pub(super) intersects: Vec<usize>,
    pub(super) contents: Option<usize>,
    pub(super) node: Option<usize>,
    pub(super) collapsed: bool,
}
pub(super) fn make_range(intersects: &[usize]) -> Range {
    Range {
        intersects: intersects.to_vec(),
        contents: None,
        node: None,
        collapsed: false,
    }
}
#[derive(Clone, Debug)]
pub(super) struct Selection {
    pub(super) ranges: Vec<Range>,
    pub(super) anchor_node: Option<usize>,
    pub(super) focus_node: Option<usize>,
}

impl Selection {
    pub(super) fn new() -> Self {
        Self { ranges: Vec::new(), anchor_node: None, focus_node: None }
    }

    pub(super) fn set_ranges(&mut self, ranges: Vec<Range>) {
        self.ranges = ranges;
    }

    pub(super) fn range_count(&self) -> usize {
        self.ranges.len()
    }

    pub(super) fn range_at(&self, index: usize) -> Option<&Range> {
        self.ranges.get(index)
    }
}
#[derive(Default)]
pub(super) struct Events {
    pub(super) saves: usize,
    pub(super) writes: Vec<String>,
    pub(super) formats: Vec<(String, String)>,
    pub(super) refreshes: Vec<usize>,
}

pub(super) struct TableEnv {
    pub(super) dom: TableDom,
    pub(super) article: usize,
    pub(super) events: Events,
    pub(super) selection: Selection,
    pub(super) exec_command: bool,
}

impl TableEnv {
    pub(super) fn new(exec_command: bool) -> Self {
        let mut dom = TableDom::new();
        let article = dom.create("article", &[("contenteditable", "true")]);
        dom.set_attr(article, "data-doc-id", "doc-1");
        Self {
            dom,
            article,
            events: Events::default(),
            selection: Selection::new(),
            exec_command,
        }
    }

    pub(super) fn attach(&mut self, table: usize) -> usize {
        self.dom.append(self.article, table);
        table
    }
}
pub(super) fn active_table(env: &TableEnv) -> Option<usize> {
    let anchor = env.selection.anchor_node?;
    let cell = env.dom.own_cell(anchor)?;
    if !env.dom.contains(env.article, cell) {
        return None;
    }
    let table = env.dom.closest_tag(cell, &["table"])?;
    if env.dom.contains(env.article, table) {
        Some(table)
    } else {
        None
    }
}

pub(super) struct FoundCell {
    pub(super) table: usize,
    pub(super) cell: usize,
    pub(super) row: usize,
    pub(super) col: usize,
    pub(super) ref_idx: usize,
    pub(super) col_span: usize,
}
pub(super) fn cell_from_selection(env: &TableEnv) -> Option<FoundCell> {
    let table = active_table(env)?;
    let anchor = env.selection.anchor_node?;
    let cell = env.dom.own_cell(anchor)?;
    let cells = env.dom.own_cells(table);
    let idx = cells.iter().position(|item| *item == cell)?;
    let model = build_model(&env.dom, table)?;
    let occ = layout(&model);
    for r in 0..model.rows {
        for c in 0..model.cols {
            if let Some(entry) = occ.get(r).and_then(|line| line.get(c)).and_then(|item| item.as_ref()) {
                if entry.ref_idx == idx {
                    let col_span = match model.cells.get(idx) {
                        Some(cell_ref) => cell_ref.col_span,
                        None => 1,
                    };
                    return Some(FoundCell {
                        table,
                        cell,
                        row: r,
                        col: c,
                        ref_idx: idx,
                        col_span,
                    });
                }
            }
        }
    }
    None
}
pub(super) fn selected_cells(env: &TableEnv, table: usize) -> Vec<usize> {
    let mut found = Vec::new();
    if env.selection.ranges.is_empty() {
        return found;
    }
    let range = &env.selection.ranges[0];
    for cell in env.dom.own_cells(table) {
        let intersects = range.intersects.contains(&cell);
        let anchor_cell = env.selection.anchor_node.and_then(|node| env.dom.own_cell(node));
        let focus_cell = env.selection.focus_node.and_then(|node| env.dom.own_cell(node));
        if intersects || anchor_cell == Some(cell) || focus_cell == Some(cell) {
            found.push(cell);
        }
    }
    found
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SelectionRect {
    pub(super) min_r: i64,
    pub(super) min_c: i64,
    pub(super) max_r: i64,
    pub(super) max_c: i64,
}
pub(super) fn selection_rect(env: &TableEnv, table: usize) -> Option<SelectionRect> {
    let cells = selected_cells(env, table);
    if cells.is_empty() {
        return None;
    }
    let model = build_model(&env.dom, table)?;
    let occ = layout(&model);
    let all_cells = env.dom.own_cells(table);
    let mut indexes = Vec::new();
    for cell in cells {
        if let Some(pos) = all_cells.iter().position(|item| *item == cell) {
            indexes.push(pos);
        }
    }
    let mut min_r = model.rows as i64;
    let mut min_c = model.cols as i64;
    let mut max_r: i64 = -1;
    let mut max_c: i64 = -1;
    for r in 0..model.rows {
        for c in 0..model.cols {
            if let Some(entry) = occ.get(r).and_then(|line| line.get(c)).and_then(|item| item.as_ref()) {
                if indexes.contains(&entry.ref_idx) {
                    min_r = min_r.min(r as i64);
                    min_c = min_c.min(c as i64);
                    max_r = max_r.max(r as i64);
                    max_c = max_c.max(c as i64);
                }
            }
        }
    }
    if max_r < 0 {
        None
    } else {
        Some(SelectionRect { min_r, min_c, max_r, max_c })
    }
}
pub(super) fn focus_cell(env: &mut TableEnv, table: usize, row: i64, col: i64) {
    let cell = match cell_at(&env.dom, table, row, col) {
        Some(value) => value,
        None => return,
    };
    let range = Range {
        intersects: vec![cell],
        contents: Some(cell),
        node: Some(cell),
        collapsed: true,
    };
    env.selection.ranges = vec![range];
}
pub(super) fn replace_table(
    env: &mut TableEnv,
    table: usize,
    new_table: usize,
    focus: Option<(i64, i64)>,
) -> Option<usize> {
    if table >= env.dom.nodes.len() || env.dom.nodes[table].parent.is_none() {
        return None;
    }
    if new_table >= env.dom.nodes.len() {
        return None;
    }
    let id = match env.dom.get_attr(table, "data-docs-tables-id") {
        Some(value) if !value.is_empty() => value,
        _ => "dt-auto-1".to_string(),
    };
    env.dom.set_attr(table, "data-docs-tables-id", &id);
    env.dom.set_attr(new_table, "data-docs-tables-id", &id);
    let html = env.dom.serialize(new_table);
    if html.is_empty() {
        return None;
    }
    let mut committed = false;
    if env.exec_command {
        let range = Range {
            intersects: Vec::new(),
            contents: None,
            node: Some(table),
            collapsed: false,
        };
        env.selection.ranges = vec![range];
        env.events.formats.push(("insertHTML".to_string(), html.clone()));
        let parsed = parse_table_html(&mut env.dom, &html);
        if let (Some(parent), Some(fresh)) = (env.dom.nodes[table].parent, parsed) {
            env.dom.replace_child(parent, table, fresh);
            committed = true;
        }
    }
    if !committed {
        env.events.writes.push(html.clone());
        let parsed = parse_table_html(&mut env.dom, &html);
        if let (Some(parent), Some(fresh)) = (env.dom.nodes[table].parent, parsed) {
            env.dom.replace_child(parent, table, fresh);
        }
    }
    env.events.saves += 1;
    let next = env.dom.query_attr(env.article, "data-docs-tables-id", &id);
    if let (Some((row, col)), Some(next_table)) = (focus, next) {
        focus_cell(env, next_table, row, col);
    }
    if let Some(next_table) = next {
        env.events.refreshes.push(next_table);
    }
    next
}
pub(super) fn cell_text(dom: &TableDom, cell: usize) -> String {
    dom.text_content(cell).replace('\u{a0}', " ").trim().to_string()
}
#[derive(Clone, Copy, Debug)]
struct Preset {
    style: &'static str,
    class_name: &'static str,
    borders: bool,
    banded: bool,
}

const STYLE_CLASSES: &[&str] = &[
    "docs-tbl-style-plain", "docs-tbl-style-grid", "docs-tbl-style-banded",
    "docs-tbl-style-accent", "docs-tbl-style-minimal",
];
const STYLE_ORDER: &[&str] = &["plain", "grid", "banded", "accent", "minimal"];

fn preset(name: &str) -> Preset {
    match name {
        "plain" => Preset { style: "plain", class_name: "docs-tbl-style-plain", borders: false, banded: false },
        "banded" => Preset { style: "banded", class_name: "docs-tbl-style-banded", borders: true, banded: true },
        "accent" => Preset { style: "accent", class_name: "docs-tbl-style-accent", borders: true, banded: false },
        "minimal" => Preset { style: "minimal", class_name: "docs-tbl-style-minimal", borders: true, banded: false },
        _ => Preset { style: "grid", class_name: "docs-tbl-style-grid", borders: true, banded: false },
    }
}

fn is_style_name(name: &str) -> bool {
    STYLE_ORDER.contains(&name)
}

fn classes_of(dom: &TableDom, node: usize) -> Vec<String> {
    dom.attr(node, "class")
        .split_whitespace()
        .map(|value| value.to_string())
        .collect()
}

fn add_class(dom: &mut TableDom, node: usize, name: &str) {
    let current = dom.attr(node, "class");
    if current.split_whitespace().any(|item| item == name) {
        return;
    }
    let next = format!("{current} {name}").trim().to_string();
    dom.set_attr(node, "class", &next);
}

fn remove_class(dom: &mut TableDom, node: usize, name: &str) {
    let remaining: Vec<String> = dom
        .attr(node, "class")
        .split_whitespace()
        .filter(|item| !item.is_empty() && *item != name)
        .map(|item| item.to_string())
        .collect();
    dom.set_attr(node, "class", &remaining.join(" "));
}

fn toggle_class(dom: &mut TableDom, node: usize, name: &str, force: Option<bool>) -> bool {
    let has = dom.attr(node, "class").split_whitespace().any(|item| item == name);
    let want = match force {
        Some(value) => value,
        None => !has,
    };
    if want {
        add_class(dom, node, name);
    } else {
        remove_class(dom, node, name);
    }
    want
}

fn style_of(dom: &TableDom, node: usize) -> String {
    let attr = dom.attr(node, "data-docs-tbl-style");
    if !attr.is_empty() && is_style_name(&attr) {
        return attr;
    }
    let classes = classes_of(dom, node);
    for name in STYLE_ORDER {
        if classes.iter().any(|item| item.as_str() == preset(*name).class_name) {
            return (*name).to_string();
        }
    }
    "grid".to_string()
}

fn boolean_override(dom: &TableDom, node: usize, name: &str) -> Option<bool> {
    match dom.get_attr(node, name).as_deref() {
        Some("1") => Some(true),
        Some("0") => Some(false),
        _ => None,
    }
}
#[derive(Clone, Debug)]
pub(super) struct Design {
    pub(super) style: String,
    pub(super) borders: bool,
    pub(super) banded: bool,
    pub(super) header: bool,
}
pub(super) fn resolve_design(dom: &TableDom, node: usize) -> Design {
    let style = style_of(dom, node);
    let base = preset(&style);
    let classes = classes_of(dom, node);
    let borders_override = boolean_override(dom, node, "data-docs-tbl-borders");
    let banded_override = boolean_override(dom, node, "data-docs-tbl-banded");
    let borders = match borders_override {
        Some(value) => value,
        None => {
            if classes.iter().any(|item| item.as_str() == "docs-tbl-noborders") {
                false
            } else {
                base.borders
            }
        }
    };
    let banded = match banded_override {
        Some(value) => value,
        None => classes.iter().any(|item| item.as_str() == "docs-tbl-banded") || base.banded,
    };
    let header = dom.nodes[node]
        .children
        .iter()
        .any(|child| !dom.nodes[*child].is_text && dom.nodes[*child].tag == "thead");
    Design { style, borders, banded, header }
}
pub(super) fn set_design_state(
    dom: &mut TableDom,
    node: usize,
    style_change: Option<&str>,
    borders_change: Option<bool>,
    banded_change: Option<bool>,
) -> Design {
    let current = resolve_design(dom, node);
    let style = match style_change {
        Some(value) => value.to_string(),
        None => current.style.clone(),
    };
    if is_style_name(&style) {
        if style_change.is_some() {
            let classes = classes_of(dom, node);
            for class_name in STYLE_CLASSES {
                if classes.iter().any(|item| item.as_str() == *class_name) {
                    remove_class(dom, node, class_name);
                }
            }
            add_class(dom, node, preset(&style).class_name);
            dom.set_attr(node, "data-docs-tbl-style", &style);
        }
        let base = preset(&style);
        let borders = match borders_change {
            Some(value) => value,
            None => {
                if style_change.is_some() {
                    base.borders
                } else {
                    current.borders
                }
            }
        };
        let banded = match banded_change {
            Some(value) => value,
            None => {
                if style_change.is_some() {
                    base.banded
                } else {
                    current.banded
                }
            }
        };
        if style_change.is_some() || borders_change.is_some() {
            dom.set_attr(node, "data-docs-tbl-borders", if borders { "1" } else { "0" });
            toggle_class(dom, node, "docs-tbl-noborders", Some(!borders));
            remove_class(dom, node, "docs-tbl-borders");
        }
        if style_change.is_some() || banded_change.is_some() {
            dom.set_attr(node, "data-docs-tbl-banded", if banded { "1" } else { "0" });
            toggle_class(dom, node, "docs-tbl-banded", Some(banded));
        }
    }
    resolve_design(dom, node)
}
