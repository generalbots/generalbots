//! Table model, layout, serialization for the docs table port.

use super::table_dom::TableDom;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(super) struct CellRef {
    pub(super) cell: usize,
    pub(super) tag: String,
    pub(super) html: String,
    pub(super) original_html: Option<String>,
    pub(super) scope: String,
    pub(super) row_span: usize,
    pub(super) col_span: usize,
    pub(super) section_tag: String,
    pub(super) attrs: Vec<(String, String)>,
    pub(super) idx: usize,
}

#[derive(Clone, Debug)]
pub(super) struct Placement {
    pub(super) ref_idx: usize,
    pub(super) row: usize,
    pub(super) col: usize,
}

#[derive(Clone, Debug)]
pub(super) struct Section {
    pub(super) tag: String,
    pub(super) node: Option<usize>,
    pub(super) attrs: Vec<(String, String)>,
    pub(super) loose: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Extra {
    pub(super) tag: String,
    pub(super) attrs: Vec<(String, String)>,
    pub(super) html: String,
}

#[derive(Clone, Debug)]
pub(super) struct OrderSlot {
    pub(super) kind: String,
    pub(super) index: usize,
}

#[derive(Clone, Debug)]
pub(super) struct Model {
    pub(super) table: usize,
    pub(super) cells: Vec<CellRef>,
    pub(super) placements: Vec<Placement>,
    pub(super) sections: Vec<Section>,
    pub(super) order: Vec<OrderSlot>,
    pub(super) extras: Vec<Extra>,
    pub(super) row_sections: Vec<String>,
    pub(super) row_section_idx: Vec<usize>,
    pub(super) row_attrs: Vec<Vec<(String, String)>>,
    pub(super) row_els: Vec<usize>,
    pub(super) section_attrs: BTreeMap<String, Vec<(String, String)>>,
    pub(super) cols: usize,
    pub(super) rows: usize,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Occ {
    pub(super) ref_idx: usize,
    pub(super) start: bool,
    pub(super) origin_row: usize,
    pub(super) origin_col: usize,
}

fn span_attr(dom: &TableDom, cell: usize, name: &str) -> usize {
    match dom.get_attr(cell, name) {
        Some(value) => match value.parse::<i64>() {
            Ok(n) if n > 0 => n as usize,
            _ => 1,
        },
        None => 1,
    }
}

fn ref_from_cell(dom: &TableDom, cell: usize, section_tag: &str) -> CellRef {
    let mut html = dom.inner_html(cell);
    if html.is_empty() {
        html = "&nbsp;".to_string();
    }
    CellRef {
        cell,
        tag: if dom.nodes[cell].tag == "th" { "th".to_string() } else { "td".to_string() },
        original_html: Some(html.clone()),
        html,
        scope: dom.attr(cell, "scope"),
        row_span: span_attr(dom, cell, "rowspan"),
        col_span: span_attr(dom, cell, "colspan"),
        section_tag: section_tag.to_string(),
        attrs: dom.attr_list(cell, &["rowspan", "colspan", "scope"]),
        idx: 0,
    }
}

pub(super) fn build_model(dom: &TableDom, table: usize) -> Option<Model> {
    if table >= dom.nodes.len() {
        return None;
    }
    let cell_els = dom.own_cells(table);
    let mut model = Model {
        table,
        cells: Vec::new(),
        placements: Vec::new(),
        sections: Vec::new(),
        order: Vec::new(),
        extras: Vec::new(),
        row_sections: Vec::new(),
        row_section_idx: Vec::new(),
        row_attrs: Vec::new(),
        row_els: Vec::new(),
        section_attrs: BTreeMap::new(),
        cols: 0,
        rows: 0,
    };
    let mut loose_rows = Vec::new();
    for child in &dom.nodes[table].children {
        if dom.nodes[*child].is_text {
            continue;
        }
        let tag = dom.nodes[*child].tag.clone();
        if ["thead", "tbody", "tfoot"].contains(&tag.as_str()) {
            let attrs = dom.attr_list(*child, &[]);
            let sec = Section { tag: tag.clone(), node: Some(*child), attrs: attrs.clone(), loose: false };
            model.order.push(OrderSlot { kind: "section".to_string(), index: model.sections.len() });
            model.sections.push(sec);
            if !model.section_attrs.contains_key(&tag) {
                model.section_attrs.insert(tag, attrs);
            }
        } else if tag == "tr" {
            loose_rows.push(*child);
        } else {
            let extra = Extra {
                tag,
                attrs: dom.attr_list(*child, &[]),
                html: dom.inner_html(*child),
            };
            model.extras.push(extra);
            model.order.push(OrderSlot { kind: "extra".to_string(), index: model.extras.len() - 1 });
        }
    }
    if !loose_rows.is_empty() {
        model.order.push(OrderSlot { kind: "section".to_string(), index: model.sections.len() });
        model.sections.push(Section {
            tag: "tbody".to_string(),
            node: None,
            attrs: Vec::new(),
            loose: true,
        });
    }
    let mut occ: Vec<Vec<bool>> = Vec::new();
    let mut r = 0usize;
    let mut index = 0usize;
    let sections_snapshot = model.sections.clone();
    for (s_idx, sec) in sections_snapshot.iter().enumerate() {
        let rows: Vec<usize> = if sec.loose {
            loose_rows.clone()
        } else {
            match sec.node {
                Some(node) => dom.nodes[node]
                    .children
                    .iter()
                    .filter(|child| !dom.nodes[**child].is_text && dom.nodes[**child].tag == "tr")
                    .cloned()
                    .collect(),
                None => Vec::new(),
            }
        };
        for tr in rows {
            while occ.len() <= r {
                occ.push(Vec::new());
            }
            model.row_sections.push(sec.tag.clone());
            model.row_section_idx.push(s_idx);
            model.row_attrs.push(dom.attr_list(tr, &[]));
            model.row_els.push(tr);
            let mut c = 0usize;
            let cell_rows: Vec<usize> = dom.nodes[tr]
                .children
                .iter()
                .filter(|child| {
                    !dom.nodes[**child].is_text
                        && (dom.nodes[**child].tag == "td" || dom.nodes[**child].tag == "th")
                })
                .cloned()
                .collect();
            for cell in cell_rows {
                while occ[r].get(c).copied() == Some(true) {
                    c += 1;
                }
                let mut cell_ref = ref_from_cell(dom, cell, &sec.tag);
                let dom_index = cell_els.iter().position(|item| *item == cell);
                cell_ref.idx = match dom_index {
                    Some(value) => value,
                    None => index,
                };
                index += 1;
                let ref_idx = model.cells.len();
                model.cells.push(cell_ref.clone());
                model.placements.push(Placement { ref_idx, row: r, col: c });
                for dr in 0..cell_ref.row_span {
                    for dc in 0..cell_ref.col_span {
                        while occ.len() <= r + dr {
                            occ.push(Vec::new());
                        }
                        while occ[r + dr].len() <= c + dc {
                            occ[r + dr].push(false);
                        }
                        occ[r + dr][c + dc] = true;
                    }
                }
                c += cell_ref.col_span;
            }
            r += 1;
        }
    }
    model.rows = r;
    let mut cols = 0usize;
    for row in &occ {
        if row.len() > cols {
            cols = row.len();
        }
    }
    model.cols = cols;
    Some(model)
}

pub(super) fn layout(model: &Model) -> Vec<Vec<Option<Occ>>> {
    let mut occ = vec![vec![None; model.cols]; model.rows];
    for placement in &model.placements {
        let cell_ref = &model.cells[placement.ref_idx];
        for dr in 0..cell_ref.row_span {
            for dc in 0..cell_ref.col_span {
                let rr = placement.row + dr;
                let cc = placement.col + dc;
                if rr < model.rows && cc < model.cols {
                    occ[rr][cc] = Some(Occ {
                        ref_idx: placement.ref_idx,
                        start: dr == 0 && dc == 0,
                        origin_row: placement.row,
                        origin_col: placement.col,
                    });
                }
            }
        }
    }
    occ
}

fn add_class(dom: &mut TableDom, node: usize, name: &str) {
    let current = dom.attr(node, "class");
    if current.split_whitespace().any(|item| item == name) {
        return;
    }
    let next = format!("{} {}", current, name).trim().to_string();
    dom.set_attr(node, "class", &next);
}

fn rows_for_section(model: &Model, section_idx: Option<usize>, fallback_tag: &str) -> Vec<usize> {
    let mut rows = Vec::new();
    for r in 0..model.rows {
        match section_idx {
            Some(s_idx) if !model.row_section_idx.is_empty() => {
                if model.row_section_idx.get(r).copied() == Some(s_idx) {
                    rows.push(r);
                }
            }
            _ => {
                if model.row_sections.get(r).map(|tag| tag.as_str()) == Some(fallback_tag) {
                    rows.push(r);
                }
            }
        }
    }
    rows
}

fn append_section(
    dom: &mut TableDom,
    model: &Model,
    occ: &[Vec<Option<Occ>>],
    section: Option<&Section>,
    section_idx: Option<usize>,
    fallback_tag: &str,
    table: usize,
) {
    let tag = match section {
        Some(sec) => sec.tag.as_str(),
        None => fallback_tag,
    };
    let rows = rows_for_section(model, section_idx, tag);
    if section.is_none() && rows.is_empty() {
        return;
    }
    let section_node = dom.create(tag, &[]);
    let attrs = match section {
        Some(sec) => sec.attrs.clone(),
        None => match model.section_attrs.get(tag) {
            Some(value) => value.clone(),
            None => Vec::new(),
        },
    };
    dom.apply_attrs(section_node, &attrs);
    for r in rows {
        let tr = dom.create("tr", &[]);
        if let Some(row_attrs) = model.row_attrs.get(r) {
            dom.apply_attrs(tr, row_attrs);
        }
        for c in 0..model.cols {
            let entry = match occ.get(r).and_then(|row| row.get(c)) {
                Some(Some(value)) => *value,
                _ => continue,
            };
            if !entry.start {
                continue;
            }
            let cell_ref = &model.cells[entry.ref_idx];
            let cell = dom.create(&cell_ref.tag, &[]);
            dom.apply_attrs(cell, &cell_ref.attrs);
            if cell_ref.row_span > 1 {
                dom.set_attr(cell, "rowspan", &cell_ref.row_span.to_string());
            }
            if cell_ref.col_span > 1 {
                dom.set_attr(cell, "colspan", &cell_ref.col_span.to_string());
            }
            if !cell_ref.scope.is_empty() {
                dom.set_attr(cell, "scope", &cell_ref.scope);
            }
            let html = if cell_ref.html.is_empty() { "&nbsp;" } else { cell_ref.html.as_str() };
            dom.set_inner_html(cell, html);
            dom.append(tr, cell);
        }
        dom.append(section_node, tr);
    }
    dom.append(table, section_node);
}

pub(super) fn model_to_table(dom: &mut TableDom, model: &Model) -> usize {
    let table = dom.create("table", &[]);
    let table_attrs = dom.attr_list(model.table, &[]);
    dom.apply_attrs(table, &table_attrs);
    add_class(dom, table, "docs-table");
    if dom.get_attr(table, "data-docs-tables-id").is_none() {
        dom.set_attr(table, "data-docs-tables-id", "dt-auto-1");
    }
    let occ = layout(model);
    if !model.order.is_empty() {
        for slot in &model.order {
            if slot.kind == "extra" {
                if let Some(extra) = model.extras.get(slot.index) {
                    let node = dom.create(&extra.tag, &[]);
                    dom.apply_attrs(node, &extra.attrs);
                    dom.set_inner_html(node, &extra.html);
                    dom.append(table, node);
                }
            } else if let Some(sec) = model.sections.get(slot.index) {
                append_section(dom, model, &occ, Some(sec), Some(slot.index), &sec.tag, table);
            }
        }
    } else if !model.sections.is_empty() {
        for (index, sec) in model.sections.iter().enumerate() {
            append_section(dom, model, &occ, Some(sec), Some(index), &sec.tag, table);
        }
    } else {
        for tag in ["thead", "tbody", "tfoot"] {
            if rows_for_section(model, None, tag).is_empty() {
                continue;
            }
            let synthetic = Section {
                tag: tag.to_string(),
                node: None,
                attrs: match model.section_attrs.get(tag) {
            Some(value) => value.clone(),
            None => Vec::new(),
        },
                loose: false,
            };
            append_section(dom, model, &occ, Some(&synthetic), None, tag, table);
        }
    }
    table
}

pub(super) fn cell_at(dom: &TableDom, table: usize, row: i64, col: i64) -> Option<usize> {
    if row < 0 || col < 0 {
        return None;
    }
    let model = build_model(dom, table)?;
    let occ = layout(&model);
    let entry = *occ
        .get(row as usize)
        .and_then(|line| line.get(col as usize))
        .and_then(|cell| cell.as_ref())?;
    let cells = dom.own_cells(table);
    cells.get(entry.ref_idx).copied()
}
