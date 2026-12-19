//! Rust port of the preview assertions in
//! botui/ui/suite/tests/webtest-sheet-reporting/11_reporting_more.js
//! (mapped from 55_reporting_preview.js behaviour).

use super::reporting_model::{default_setup, number_to_col};
use super::reporting_print::paginate;
use super::support::{require_all, require_text, suite};
use regex::Regex;

const PREVIEW_SRC: &str = "sheet/js/modules-sheet-advanced/55_reporting_preview.js";

#[derive(Clone, Debug, PartialEq)]
pub struct PageCell {
    pub reference: String,
    pub repeat: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub left: String,
    pub center: String,
    pub right: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PreviewChild {
    Note,
    Summary,
    Article,
    Break,
}

pub fn variant_for(index: i64, variant: &str) -> bool {
    if variant == "first" {
        return index == 0;
    }
    if variant == "even" {
        return index % 2 == 1;
    }
    if variant == "odd" {
        return index % 2 == 0;
    }
    true
}

pub fn repeat_rows_text(value: &str) -> Vec<i64> {
    let raw = value.trim();
    if raw.is_empty() {
        return Vec::new();
    }
    let rx = match Regex::new(r"^([1-9][0-9]*)(?::([1-9][0-9]*))?$") {
        Ok(found) => found,
        Err(_) => return Vec::new(),
    };
    let caps = match rx.captures(raw) {
        Some(found) => found,
        None => return Vec::new(),
    };
    let first_text = match caps.get(1) {
        Some(found) => found.as_str(),
        None => return Vec::new(),
    };
    let first = match first_text.parse::<i64>() {
        Ok(value) => value - 1,
        Err(_) => return Vec::new(),
    };
    let last_text = match caps.get(2) {
        Some(found) => found.as_str(),
        None => first_text,
    };
    let last = match last_text.parse::<i64>() {
        Ok(value) => value - 1,
        Err(_) => return Vec::new(),
    };
    if last < first {
        return Vec::new();
    }
    let mut rows = Vec::new();
    let limit = last.min(first + 20);
    let mut row = first;
    while row <= limit {
        rows.push(row);
        row += 1;
    }
    rows
}

pub fn field_text(field: Option<&str>, sheet_name: &str, file_name: &str, date: &str, index: i64, total: i64) -> String {
    let code = match field {
        Some(text) => text,
        None => "",
    };
    if code.is_empty() {
        return String::new();
    }
    match code {
        "page" => format!("Page {} of {}", index + 1, total),
        "sheet" => format!("Sheet: {sheet_name}"),
        "file" => format!("File: {file_name}"),
        "date" => format!("Date: {date}"),
        other => other.to_string(),
    }
}

pub fn line_for(section: &str, index: i64, setup: &super::reporting_model::PageSetup, sheet_name: &str, total: i64) -> Line {
    let config = if section == "header" { &setup.header } else { &setup.footer };
    let variant = if section == "header" { &setup.header_variant } else { &setup.footer_variant };
    let active = variant_for(index, variant);
    if !active {
        return Line { left: String::new(), center: String::new(), right: String::new() };
    }
    Line {
        left: field_text(Some(config.left.as_str()), sheet_name, "", "", index, total),
        center: field_text(Some(config.center.as_str()), sheet_name, "", "", index, total),
        right: field_text(Some(config.right.as_str()), sheet_name, "", "", index, total),
    }
}

pub fn page_cells(index: i64, plan: &super::reporting_print::Plan, repeat_value: &str) -> Vec<PageCell> {
    let col_pages = plan.col_pages.max(1);
    let row_pages = plan.row_pages.max(1);
    let col_band = match plan.col_breaks.get((index % col_pages) as usize) {
        Some(found) => found,
        None => return Vec::new(),
    };
    let row_index = ((index / col_pages) % row_pages) as usize;
    let row_band = match plan.row_breaks.get(row_index) {
        Some(found) => found,
        None => return Vec::new(),
    };
    let titles = repeat_rows_text(repeat_value);
    let mut cells = Vec::new();
    let last_col = col_band.end.min(col_band.start + 5);
    for row in &titles {
        let mut col = col_band.start;
        while col <= last_col {
            cells.push(PageCell {
                reference: format!("{}{}", number_to_col(col), row + 1),
                repeat: true,
            });
            col += 1;
        }
    }
    let last_row = row_band.end.min(row_band.start + 5);
    let mut row = row_band.start;
    while row <= last_row {
        if !titles.contains(&row) {
            let mut col = col_band.start;
            while col <= last_col {
                cells.push(PageCell {
                    reference: format!("{}{}", number_to_col(col), row + 1),
                    repeat: false,
                });
                col += 1;
            }
        }
        row += 1;
    }
    cells.truncate(80);
    cells
}

pub fn preview_layout(pages: i64) -> Vec<PreviewChild> {
    let mut children = vec![PreviewChild::Note, PreviewChild::Summary];
    for index in 0..pages {
        children.push(PreviewChild::Article);
        if index < pages - 1 {
            children.push(PreviewChild::Break);
        }
    }
    children
}

pub fn article_child_count(repeat_rows: &str) -> usize {
    if repeat_rows.is_empty() { 3 } else { 4 }
}

#[test]
fn reporting_variant_for_visibility_rules() {
    assert!(variant_for(0, "all"));
    assert!(variant_for(1, "all"));
    assert!(variant_for(0, "first"));
    assert!(!variant_for(1, "first"));
    assert!(!variant_for(0, "even"));
    assert!(variant_for(1, "even"));
    assert!(!variant_for(2, "even"));
    assert!(variant_for(0, "odd"));
    assert!(!variant_for(1, "odd"));
    let src = suite(PREVIEW_SRC);
    require_all(
        &src,
        &[
            "function variantFor(index, variant) {",
            "if (variant === \"first\") return index === 0;",
            "if (variant === \"even\") return index % 2 === 1;",
            "if (variant === \"odd\") return index % 2 === 0;",
        ],
        "variantFor contract",
    );
}

#[test]
fn reporting_repeat_rows_parses_and_rejects() {
    assert_eq!(repeat_rows_text(""), Vec::<i64>::new());
    assert_eq!(repeat_rows_text("1"), vec![0]);
    assert_eq!(repeat_rows_text("1:3"), vec![0, 1, 2]);
    assert_eq!(repeat_rows_text("3:2"), Vec::<i64>::new());
    assert_eq!(repeat_rows_text("0:2"), Vec::<i64>::new());
    assert_eq!(repeat_rows_text("abc"), Vec::<i64>::new());
    assert_eq!(repeat_rows_text("1:99").len(), 21);
    let src = suite(PREVIEW_SRC);
    require_all(
        &src,
        &[
            "function repeatRows(value) {",
            "var parts = /^([1-9][0-9]*)(?::([1-9][0-9]*))?$/.exec(raw);",
            "for (var row = first; row <= Math.min(last, first + 20); row++) rows.push(row);",
        ],
        "repeatRows contract",
    );
}

#[test]
fn reporting_field_text_and_line_variants() {
    assert_eq!(field_text(Some("page"), "Budget", "<book>", "2026-01-01", 1, 3), "Page 2 of 3");
    assert_eq!(field_text(Some("sheet"), "Budget", "<book>", "2026-01-01", 0, 3), "Sheet: Budget");
    assert_eq!(field_text(Some("file"), "Budget", "<book>", "2026-01-01", 0, 3), "File: <book>");
    assert_eq!(field_text(Some("date"), "Budget", "<book>", "2026-01-01", 0, 3), "Date: 2026-01-01");
    assert_eq!(field_text(Some("<custom>"), "Budget", "<book>", "2026-01-01", 0, 3), "<custom>");
    assert_eq!(field_text(Some(""), "Budget", "<book>", "2026-01-01", 0, 3), "");
    assert_eq!(field_text(None, "Budget", "<book>", "2026-01-01", 0, 3), "");

    let mut setup = default_setup();
    setup.header.left = "page".to_string();
    setup.header.center = "sheet".to_string();
    setup.footer.right = "page".to_string();
    setup.footer_variant = "first".to_string();
    let header = line_for("header", 0, &setup, "Budget", 2);
    assert_eq!(header.left, "Page 1 of 2");
    assert_eq!(header.center, "Sheet: Budget");
    assert_eq!(header.right, "");
    let first_footer = line_for("footer", 0, &setup, "Budget", 2);
    assert_eq!(first_footer.right, "Page 1 of 2");
    let later_footer = line_for("footer", 1, &setup, "Budget", 2);
    assert_eq!(later_footer, Line { left: String::new(), center: String::new(), right: String::new() });

    let src = suite(PREVIEW_SRC);
    require_all(
        &src,
        &[
            "function fieldText(field, ctx, index, plan) {",
            "var code = String(field == null ? \"\" : field);",
            "if (!code) return \"\";",
            "return t(\"sheet-rpt-field-page\", \"Page {page} of {total}\", { page: index + 1, total: plan.pages });",
            "function lineFor(section, index, ctx, plan) {",
            "var active = variantFor(index, variant);",
        ],
        "fieldText/lineFor contract",
    );
}

#[test]
fn reporting_page_cells_walk_repeat_and_cap() {
    let setup = default_setup();
    let plan = paginate(Some("A1:H60"), &setup);
    let first = page_cells(0, &plan, "");
    assert_eq!(first.len(), 36);
    assert_eq!(first[0].reference, "A1");
    assert_eq!(first[5].reference, "F1");
    assert_eq!(first[first.len() - 1].reference, "F6");
    assert!(first.iter().all(|cell| !cell.repeat));
    let second = page_cells(1, &plan, "");
    assert_eq!(second[0].reference, "A44");
    assert_eq!(second[second.len() - 1].reference, "F49");

    let repeated = page_cells(0, &plan, "1:2");
    assert_eq!(repeated.len(), 36);
    assert_eq!(repeated.iter().filter(|cell| cell.repeat).count(), 12);
    assert_eq!(repeated[0], PageCell { reference: "A1".to_string(), repeat: true });
    assert_eq!(repeated[1], PageCell { reference: "B1".to_string(), repeat: true });
    assert_eq!(repeated[12], PageCell { reference: "A3".to_string(), repeat: false });
    assert_eq!(repeated[13], PageCell { reference: "B3".to_string(), repeat: false });
    assert_eq!(
        page_cells(1, &plan, "1:2").iter().filter(|cell| cell.repeat).count(),
        12
    );
    assert_eq!(page_cells(0, &plan, "1:20").len(), 80);
    assert_eq!(page_cells(99, &plan, ""), page_cells(1, &plan, ""));

    let src = suite(PREVIEW_SRC);
    require_all(
        &src,
        &[
            "function pageCells(index, plan, repeatValue) {",
            "var colBand = plan.colBreaks[index % Math.max(1, plan.colPages)];",
            "var rowBand = plan.rowBreaks[Math.floor(index / Math.max(1, plan.colPages)) % Math.max(1, plan.rowPages)];",
            "return cells.slice(0, 80);",
        ],
        "pageCells contract",
    );
}

#[test]
fn reporting_preview_render_builds_article_per_page_and_breaks() {
    let setup = default_setup();
    let plan = paginate(Some("A1:H60"), &setup);
    assert_eq!(plan.pages, 2);
    let children = preview_layout(plan.pages);
    assert_eq!(children.len(), 5);
    assert_eq!(children[2], PreviewChild::Article);
    assert_eq!(children[3], PreviewChild::Break);
    assert_eq!(children[4], PreviewChild::Article);
    assert_eq!(article_child_count(&plan.repeat_rows), 3);

    let src = suite(PREVIEW_SRC);
    require_all(
        &src,
        &[
            "function render(container, ctx) {",
            "container.textContent = \"\";",
            "var plan = P.paginate(source.area, source.setup);",
            "if (!plan.pages) {",
            "var page = C.element(\"article\", \"ss-rpt-page\");",
            "page.appendChild(lineNode(\"ss-rpt-page-header\", lineFor(\"header\", index, source, plan)));",
            "var grid = C.element(\"div\", \"ss-rpt-page-grid\");",
            "page.appendChild(lineNode(\"ss-rpt-page-footer\", lineFor(\"footer\", index, source, plan)));",
            "container.appendChild(page);",
            "if (index < plan.pages - 1) {",
            "container.appendChild(C.element(\"div\", \"ss-rpt-page-break\", t(\"sheet-rpt-break-label\", \"Page break\")));",
            "return plan;",
        ],
        "preview render contract",
    );
    require_text(&src, "function contextFromState() {", "preview context helper");
    require_text(&src, "fileName: document.title || \"\",", "preview reads document title");
}
