//! Ported behavioral checks for:
//!   * botui/tests/drive_preview_parse.test.js
//!   * botui/tests/drive_preview_render.test.js
//!
//! The JS tests load the Drive preview modules into a VM with a tiny fake DOM.
//! These checks exercise the Rust reimplementations in `drive_parse` and
//! `drive_render` with the same fixtures and assertions.

#![allow(dead_code)]

use super::drive_parse::{
    classify_cell, column_types, escape_html, format_count, highlight_code, highlight_json,
    highlight_log, parse_csv, truncation_notes, ParseCsvOptions,
};
use super::drive_render::{
    render_drive_csv_preview, render_drive_json_preview, render_drive_markdown_preview,
    render_drive_text_preview, Element, PreviewContext,
};
use super::{read_rel, Checks};
use std::path::Path;

fn rows_of(data: &[&[&str]]) -> Vec<Vec<String>> {
    data.iter()
        .map(|row| row.iter().map(|cell| (*cell).to_string()).collect())
        .collect()
}

fn cols_of(data: &[&str]) -> Vec<String> {
    data.iter().map(|cell| (*cell).to_string()).collect()
}

fn expect_eq<T: PartialEq + std::fmt::Debug>(
    checks: &mut Checks,
    actual: T,
    expected: T,
    label: &str,
) {
    let ok = actual == expected;
    let extra = format!("expected: {expected:?}\n  actual: {actual:?}");
    checks.check_with(ok, label, extra);
}

pub fn drive_preview_parse_checks(root: &Path) -> Checks {
    let mut checks = Checks::new();
    let source = read_rel(root, "botui/ui/suite/drive/modules/08_preview_parse.js");
    checks.check(
        source.contains("root.DrivePreviewParse = {"),
        "module exports DrivePreviewParse",
    );
    checks.check(
        source.contains("parseCsv: parseCsv"),
        "module exports parseCsv",
    );

    let mut result = parse_csv("name,age\nAna,31\nBob,42", ParseCsvOptions::default());
    expect_eq(&mut checks, result.delimiter, ',', "comma is detected");
    expect_eq(
        &mut checks,
        result.rows.clone(),
        rows_of(&[&["name", "age"], &["Ana", "31"], &["Bob", "42"]]),
        "simple rows",
    );
    expect_eq(&mut checks, result.total_rows, 3, "total rows");
    expect_eq(&mut checks, result.columns, 2, "columns");

    result = parse_csv("name,note\n\"Doe, John\",hi", ParseCsvOptions::default());
    expect_eq(
        &mut checks,
        result.body[0][0].clone(),
        "Doe, John".to_string(),
        "quoted comma",
    );
    expect_eq(&mut checks, result.columns, 2, "quoted comma keeps two columns");

    result = parse_csv(
        "a,b\n\"line1\nline2\",x\n\"say \"\"hi\"\"\",y",
        ParseCsvOptions::default(),
    );
    expect_eq(
        &mut checks,
        result.rows[1][0].clone(),
        "line1\nline2".to_string(),
        "quoted newline",
    );
    expect_eq(
        &mut checks,
        result.rows[2][0].clone(),
        "say \"hi\"".to_string(),
        "escaped double quotes",
    );
    expect_eq(
        &mut checks,
        result.total_rows,
        3,
        "quoted newlines do not add rows",
    );

    result = parse_csv("a,b\r\n1,2\r\n", ParseCsvOptions::default());
    expect_eq(
        &mut checks,
        result.rows.clone(),
        rows_of(&[&["a", "b"], &["1", "2"]]),
        "CRLF without phantom row",
    );
    result = parse_csv("a,b\r1,2", ParseCsvOptions::default());
    expect_eq(
        &mut checks,
        result.rows.clone(),
        rows_of(&[&["a", "b"], &["1", "2"]]),
        "lone CR terminates a record",
    );

    result = parse_csv("\u{feff}id,v\n1,", ParseCsvOptions::default());
    expect_eq(
        &mut checks,
        result.header.clone(),
        cols_of(&["id", "v"]),
        "BOM stripped from the header",
    );
    expect_eq(
        &mut checks,
        result.body[0].clone(),
        cols_of(&["1", ""]),
        "trailing empty field kept",
    );
    expect_eq(
        &mut checks,
        classify_cell(""),
        "empty",
        "empty cell type",
    );

    result = parse_csv("a,b,c\n1,2\n3,4,5,6", ParseCsvOptions::default());
    expect_eq(
        &mut checks,
        result.rows[1].clone(),
        cols_of(&["1", "2", "", ""]),
        "short row padded",
    );
    expect_eq(&mut checks, result.columns, 4, "extra column widens the table");
    expect_eq(&mut checks, result.ragged_rows, 2, "ragged rows counted");

    expect_eq(
        &mut checks,
        parse_csv("a;b;c\n1;2;3", ParseCsvOptions::default()).delimiter,
        ';',
        "semicolon detected",
    );
    expect_eq(
        &mut checks,
        parse_csv("a\tb\n1\t2", ParseCsvOptions::default()).delimiter,
        '\t',
        "tab detected",
    );
    expect_eq(
        &mut checks,
        parse_csv("a|b\n1|2", ParseCsvOptions::default()).delimiter,
        '|',
        "pipe detected",
    );
    expect_eq(
        &mut checks,
        parse_csv("a;b\n1;2", ParseCsvOptions::default()).rows[1].clone(),
        cols_of(&["1", "2"]),
        "semicolon splits fields",
    );

    let mut big: Vec<String> = vec!["h1,h2".to_string()];
    for index in 0..1000 {
        big.push(format!("{index},x{index}"));
    }
    result = parse_csv(
        &big.join("\n"),
        ParseCsvOptions::default().max_rows(10),
    );
    expect_eq(
        &mut checks,
        result.shown_rows,
        10,
        "row limit caps rendered rows",
    );
    expect_eq(
        &mut checks,
        result.total_rows,
        1001,
        "row limit still counts every row",
    );
    checks.check(result.truncated_rows, "truncatedRows flag");
    expect_eq(
        &mut checks,
        truncation_notes(&result)[0].clone(),
        "Showing first 9 of 1,000 rows.".to_string(),
        "row note",
    );

    result = parse_csv(
        "a,b,c,d,e\n1,2,3,4,5",
        ParseCsvOptions::default().max_cols(2),
    );
    expect_eq(
        &mut checks,
        result.columns,
        2,
        "column limit caps rendered columns",
    );
    expect_eq(
        &mut checks,
        result.total_cols,
        5,
        "column limit still counts every column",
    );
    checks.check(result.truncated_cols, "truncatedCols flag");
    expect_eq(
        &mut checks,
        truncation_notes(&result)[0].clone(),
        "Showing first 2 of 5 columns.".to_string(),
        "column note",
    );

    let long_csv = ["a,b", "1,2", "3,4", "5,6"].join("\n");
    result = parse_csv(&long_csv, ParseCsvOptions::default().max_chars(10));
    checks.check(result.source_truncated, "character cap flag");
    expect_eq(
        &mut checks,
        result.total_rows,
        2,
        "partial trailing record dropped",
    );
    expect_eq(
        &mut checks,
        result.rows[1].clone(),
        cols_of(&["1", "2"]),
        "complete rows survive the cap",
    );
    checks.check(
        truncation_notes(&result).join(" ").contains("Only the first"),
        "size note",
    );

    expect_eq(&mut checks, classify_cell("42"), "number", "integer");
    expect_eq(
        &mut checks,
        classify_cell("-1.5e3"),
        "number",
        "exponent",
    );
    expect_eq(&mut checks, classify_cell("12%"), "number", "percentage");
    expect_eq(
        &mut checks,
        classify_cell("2026-11-10"),
        "date",
        "ISO date",
    );
    expect_eq(
        &mut checks,
        classify_cell("10/11/2026"),
        "date",
        "day/month/year date",
    );
    expect_eq(&mut checks, classify_cell("true"), "boolean", "boolean");
    expect_eq(&mut checks, classify_cell("  "), "empty", "blank");
    expect_eq(&mut checks, classify_cell("abc"), "text", "text");
    expect_eq(
        &mut checks,
        column_types(&rows_of(&[&["1", "x"], &["2", "y"]]), None),
        cols_of(&["number", "text"]),
        "column types",
    );

    let mut html = highlight_json("{\"a\": 1, \"b\": [true, null], \"s\": \"x\"}");
    checks.check(
        html.contains(r#"class="gb-tok-key""#),
        "json keys coloured",
    );
    checks.check(
        html.contains(r#"class="gb-tok-num""#),
        "json numbers coloured",
    );
    checks.check(
        html.contains(r#"class="gb-tok-bool""#),
        "json booleans coloured",
    );
    html = highlight_json("{\"a\": \"<script>alert(1)</script>\"}");
    checks.check(!html.contains("<script"), "json values escaped");

    html = highlight_code("// note\nconst x = \"a<b\";", "js");
    checks.check(
        html.contains(r#"class="gb-tok-com""#),
        "js comment coloured",
    );
    checks.check(
        html.contains(r#"class="gb-tok-kw""#),
        "js keyword coloured",
    );
    checks.check(
        html.contains(r#"class="gb-tok-str""#),
        "js string coloured",
    );
    checks.check(!html.contains("<b>"), "code text escaped");
    checks.check(
        highlight_code("fn main() {}", "rs").contains(r#"class="gb-tok-kw""#),
        "rust keyword",
    );
    checks.check(
        highlight_code("SELECT * FROM t -- x", "sql").contains(r#"class="gb-tok-com""#),
        "sql comment",
    );
    checks.check(
        highlight_code("# note\nx = 1", "py").contains(r#"class="gb-tok-com""#),
        "python comment",
    );

    html = highlight_log(
        "2026-11-10T10:00:00Z ERROR boom\n2026-11-10 10:00:01 WARN slow",
    );
    checks.check(
        html.contains(r#"class="gb-tok-err""#),
        "error level coloured",
    );
    checks.check(
        html.contains(r#"class="gb-tok-warn""#),
        "warn level coloured",
    );
    checks.check(
        html.contains(r#"class="gb-tok-ts""#),
        "timestamps coloured",
    );

    expect_eq(
        &mut checks,
        escape_html("<img src=x onerror=\"a\">"),
        "&lt;img src=x onerror=&quot;a&quot;&gt;".to_string(),
        "escapeHtml",
    );
    expect_eq(
        &mut checks,
        format_count(12345),
        "12,345".to_string(),
        "thousands separator",
    );
    expect_eq(&mut checks, format_count(7), "7".to_string(), "small count");

    checks
}

pub fn drive_preview_render_checks(root: &Path) -> Checks {
    let mut checks = Checks::new();
    let parse_source = read_rel(root, "botui/ui/suite/drive/modules/08_preview_parse.js");
    let render_source = read_rel(root, "botui/ui/suite/drive/modules/08_preview_render.js");
    checks.check(
        parse_source.contains("root.DrivePreviewParse = {"),
        "parser available to the renderer",
    );
    checks.check(
        render_source.contains("function renderDriveCsvPreview"),
        "csv renderer is present",
    );

    let mut body = Element::new("div", "");
    render_drive_csv_preview(
        &mut body,
        "name,age\n\"Doe, John\",31\nBob,42",
        &PreviewContext::new("people.csv", "csv", Some(42)),
    );
    match body.find_by_class("gb-preview-table") {
        Some(table) => {
            checks.check(true, "table rendered");
            let caption = &table.children[0];
            checks.check(caption.tag_name == "CAPTION", "caption is first");
            checks.check_with(
                caption.text_content.contains("people.csv"),
                "caption names the file",
                caption.text_content.clone(),
            );
            checks.check_with(
                caption.text_content.contains("comma-separated"),
                "caption names the delimiter",
                caption.text_content.clone(),
            );
            checks.check_with(
                caption.text_content.contains("3 rows"),
                "caption counts rows",
                caption.text_content.clone(),
            );

            let header_cells = &table.children[1].children[0].children;
            checks.check(header_cells.len() == 2, "two header cells");
            checks.check(
                header_cells[0].tag_name == "TH"
                    && header_cells[0].scope.as_deref() == Some("col"),
                "scoped headers",
            );
            checks.check_with(
                header_cells[1].text_content == "age",
                "header text",
                header_cells[1].text_content.clone(),
            );

            let rows = &table.children[2].children;
            checks.check_with(
                rows.len() == 2,
                "two body rows",
                rows.len().to_string(),
            );
            checks.check(
                rows[0].children[0].text_content == "Doe, John",
                "quoted comma kept in one cell",
            );
            checks.check(
                rows[0].children[1]
                    .class_name
                    .split(' ')
                    .any(|class| class == "gb-cell-number"),
                "numeric cell marked",
            );
            checks.check(
                rows[0].children[0].inner_html.is_empty(),
                "cells use textContent, never innerHTML",
            );
        }
        None => checks.check(false, "table rendered"),
    }

    let mut big_rows: Vec<String> = vec!["h1,h2".to_string()];
    for index in 0..1000 {
        big_rows.push(format!("{index},x{index}"));
    }
    let big_text = big_rows.join("\n");
    let mut body = Element::new("div", "");
    render_drive_csv_preview(
        &mut body,
        &big_text,
        &PreviewContext::new("big.csv", "csv", Some(9000)),
    );
    match body.find_by_class("gb-preview-notice") {
        Some(notice) => {
            checks.check(true, "notice bar rendered");
            let text = &notice.children[0].text_content;
            checks.check_with(
                text.contains("Showing first 499 of 1,000 rows."),
                "row count notice",
                text.clone(),
            );
            checks.check(
                notice
                    .children
                    .iter()
                    .any(|child| child.text_content == "Download full file"),
                "download action offered",
            );
            checks.check(
                notice
                    .children
                    .iter()
                    .any(|child| child.text_content == "View raw"),
                "raw toggle offered",
            );
        }
        None => {
            checks.check(false, "notice bar rendered");
            checks.check(false, "row count notice");
            checks.check(false, "download action offered");
            checks.check(false, "raw toggle offered");
        }
    }
    match body.find_by_class("gb-preview-raw") {
        Some(raw) => {
            checks.check(raw.hidden == true, "raw view starts hidden");
            checks.check(
                raw.text_content.contains("x999"),
                "raw view keeps the full text",
            );
        }
        None => {
            checks.check(false, "raw view starts hidden");
            checks.check(false, "raw view keeps the full text");
        }
    }

    let mut body = Element::new("div", "");
    render_drive_csv_preview(
        &mut body,
        "a,b\n\"<img src=x onerror=alert(1)>\",2",
        &PreviewContext::new("evil.csv", "csv", Some(10)),
    );
    match body.find_by_class("gb-preview-table") {
        Some(table) => {
            let evil_cell = &table.children[2].children[0].children[0];
            checks.check(
                evil_cell.text_content.starts_with("<img"),
                "markup kept as text",
            );
            checks.check(
                evil_cell.inner_html.is_empty(),
                "markup never reaches innerHTML",
            );
        }
        None => {
            checks.check(false, "markup kept as text");
            checks.check(false, "markup never reaches innerHTML");
        }
    }

    let mut body = Element::new("div", "");
    render_drive_csv_preview(
        &mut body,
        "",
        &PreviewContext::new("empty.csv", "csv", Some(0)),
    );
    match body.find_by_class("gb-preview-error") {
        Some(error) => {
            checks.check(true, "empty CSV shows an error");
            checks.check(
                error.get_attribute("role") == Some("alert"),
                "error is announced",
            );
        }
        None => {
            checks.check(false, "empty CSV shows an error");
            checks.check(false, "error is announced");
        }
    }

    let mut body = Element::new("div", "");
    render_drive_json_preview(
        &mut body,
        "{\"a\": }",
        &PreviewContext::new("broken.json", "json", Some(8)),
    );
    match body.find_by_class("gb-preview-notice") {
        Some(notice) => {
            let text = &notice.children[0].text_content;
            checks.check_with(
                text.contains("Invalid JSON"),
                "invalid JSON explained",
                text.clone(),
            );
        }
        None => checks.check(false, "invalid JSON explained"),
    }
    checks.check(
        body.find_by_class("gb-tok-key").is_none(),
        "no token spans for malformed input",
    );
    checks.check(
        matches!(
            body.find_by_class("gb-preview-pre"),
            Some(pre) if pre.text_content.is_empty()
        ),
        "pre is filled via innerHTML tokens",
    );

    let mut body = Element::new("div", "");
    render_drive_text_preview(
        &mut body,
        "const a = \"x\";\n// done",
        &PreviewContext::new("a.js", "js", Some(20)),
    );
    match body.find_by_class("gb-preview-gutter") {
        Some(gutter) => checks.check_with(
            gutter.text_content == "1\n2",
            "line numbers",
            gutter.text_content.clone(),
        ),
        None => checks.check(false, "line numbers"),
    }
    checks.check(
        matches!(
            body.find_by_class("gb-preview-code"),
            Some(shell) if !shell.class_list_contains("is-wrap")
        ),
        "long lines start unwrapped",
    );
    match body.find_by_class("gb-preview-pre") {
        Some(pre) => {
            checks.check(
                pre.inner_html.contains("gb-tok-kw"),
                "keywords coloured",
            );
            checks.check(
                pre.inner_html.contains("gb-tok-com"),
                "comments coloured",
            );
        }
        None => {
            checks.check(false, "keywords coloured");
            checks.check(false, "comments coloured");
        }
    }

    let mut body = Element::new("div", "");
    render_drive_text_preview(
        &mut body,
        "2026-11-10T10:00:00Z ERROR boom",
        &PreviewContext::new("app.log", "log", Some(30)),
    );
    match body.find_by_class("gb-preview-pre") {
        Some(pre) => {
            checks.check(
                pre.inner_html.contains("gb-tok-err"),
                "log level coloured",
            );
            checks.check(
                pre.inner_html.contains("gb-tok-ts"),
                "log timestamp coloured",
            );
        }
        None => {
            checks.check(false, "log level coloured");
            checks.check(false, "log timestamp coloured");
        }
    }

    let mut body = Element::new("div", "");
    render_drive_markdown_preview(
        &mut body,
        "# Title",
        &PreviewContext::new("r.md", "md", Some(7)),
    );
    match body.find_by_class("gb-preview-notice") {
        Some(notice) => {
            let text = &notice.children[0].text_content;
            checks.check_with(
                text.contains("Markdown rendering is unavailable"),
                "markdown fallback explained",
                text.clone(),
            );
        }
        None => checks.check(false, "markdown fallback explained"),
    }

    let mut body = Element::new("div", "");
    render_drive_text_preview(
        &mut body,
        "line",
        &PreviewContext::new("huge.log", "log", Some(99_999_999)).byte_limited(true),
    );
    match body.find_by_class("gb-preview-notice") {
        Some(notice) => {
            let text = &notice.children[0].text_content;
            checks.check_with(
                text.contains("Showing the first 4 MB of this file."),
                "byte cap note",
                text.clone(),
            );
        }
        None => checks.check(false, "byte cap note"),
    }

    checks
}
