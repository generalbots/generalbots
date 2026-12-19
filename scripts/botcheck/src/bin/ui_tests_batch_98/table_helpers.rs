//! Shared DOM builders for the docs table port.

use super::table_dom::TableDom;
use super::table_model::{build_model, Model, Occ};
use super::table_ops::TableEnv;

pub(super) fn cell(
    dom: &mut TableDom,
    text: &str,
    tag: &str,
    scope: Option<&str>,
    rowspan: Option<usize>,
    colspan: Option<usize>,
    anchor: bool,
) -> (usize, Option<usize>) {
    let node = dom.create(tag, &[]);
    if let Some(value) = scope {
        dom.set_attr(node, "scope", value);
    }
    if let Some(value) = rowspan {
        dom.set_attr(node, "rowspan", &value.to_string());
    }
    if let Some(value) = colspan {
        dom.set_attr(node, "colspan", &value.to_string());
    }
    if anchor {
        let span = dom.create("span", &[("class", "gb-t")]);
        dom.set_inner_html(span, text);
        dom.append(node, span);
        (node, Some(span))
    } else {
        dom.set_inner_html(node, text);
        (node, None)
    }
}

pub(super) fn plain_cell(dom: &mut TableDom, text: &str) -> usize {
    cell(dom, text, "td", None, None, None, false).0
}

pub(super) fn row(dom: &mut TableDom, cells: &[usize], attrs: &[(&str, &str)]) -> usize {
    let tr = dom.create("tr", attrs);
    for item in cells {
        dom.append(tr, *item);
    }
    tr
}

pub(super) fn section(dom: &mut TableDom, tag: &str, rows: &[usize], attrs: &[(&str, &str)]) -> usize {
    let sec = dom.create(tag, attrs);
    for item in rows {
        dom.append(sec, *item);
    }
    sec
}

pub(super) fn table(dom: &mut TableDom, sections: &[usize], attrs: &[(&str, &str)]) -> usize {
    let node = dom.create("table", attrs);
    for item in sections {
        dom.append(node, *item);
    }
    node
}

pub(super) fn grid(dom: &mut TableDom, rows: usize, cols: usize) -> usize {
    let mut body = Vec::new();
    for r in 0..rows {
        let mut cells = Vec::new();
        for c in 0..cols {
            cells.push(plain_cell(dom, &format!("r{r}c{c}")));
        }
        body.push(row(dom, &cells, &[]));
    }
    let tbody = section(dom, "tbody", &body, &[]);
    table(dom, &[tbody], &[])
}

pub(super) fn header_table(dom: &mut TableDom) -> usize {
    let h1 = cell(dom, "H1", "th", Some("col"), None, None, false).0;
    let h2 = cell(dom, "H2", "th", Some("col"), None, None, false).0;
    let head_row = row(dom, &[h1, h2], &[]);
    let head = section(dom, "thead", &[head_row], &[]);
    let a = plain_cell(dom, "A");
    let b = plain_cell(dom, "B");
    let body_row = row(dom, &[a, b], &[]);
    let body = section(dom, "tbody", &[body_row], &[]);
    table(dom, &[head, body], &[])
}

pub(super) fn merged_table(dom: &mut TableDom) -> (usize, usize) {
    let (header, anchor) = cell(dom, "H", "th", Some("col"), None, Some(2), true);
    let header_row = row(dom, &[header], &[]);
    let head = section(dom, "thead", &[header_row], &[]);
    let m = cell(dom, "M", "td", None, Some(2), None, false).0;
    let b = plain_cell(dom, "B");
    let row1 = row(dom, &[m, b], &[]);
    let d = plain_cell(dom, "D");
    let row2 = row(dom, &[d], &[]);
    let body = section(dom, "tbody", &[row1, row2], &[]);
    (table(dom, &[head, body], &[]), match anchor { Some(v) => v, None => 0 })
}

pub(super) fn require_model(env: &TableEnv, table_node: usize) -> Model {
    match build_model(&env.dom, table_node) {
        Some(model) => model,
        None => {
            assert!(false, "table model must build");
            return empty_model(table_node);
        }
    }
}

pub(super) fn empty_model(table_node: usize) -> Model {
    Model {
        table: table_node,
        cells: Vec::new(),
        placements: Vec::new(),
        sections: Vec::new(),
        order: Vec::new(),
        extras: Vec::new(),
        row_sections: Vec::new(),
        row_section_idx: Vec::new(),
        row_attrs: Vec::new(),
        row_els: Vec::new(),
        section_attrs: std::collections::BTreeMap::new(),
        cols: 0,
        rows: 0,
    }
}

pub(super) fn occ_at(occ: &[Vec<Option<Occ>>], r: usize, c: usize) -> Option<Occ> {
    occ.get(r)
        .and_then(|line| line.get(c))
        .and_then(|entry| *entry)
}

pub(super) fn ref_html(model: &Model, entry: Occ) -> String {
    match model.cells.get(entry.ref_idx) {
        Some(cell_ref) => cell_ref.html.clone(),
        None => String::new(),
    }
}

