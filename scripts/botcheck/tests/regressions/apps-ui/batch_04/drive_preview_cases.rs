//! Ported behavioral checks for:
//!   * botui/tests/drive_preview_parse.test.js
//!   * botui/tests/drive_preview_render.test.js
//!
//! The JS tests load the Drive preview modules into a VM with a tiny fake DOM.
//! These checks exercise the Rust reimplementations in `drive_parse` and
//! `drive_render` with the same fixtures and assertions.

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

#[path = "drive_preview_cases_part2.rs"]
mod drive_preview_cases_part2;
pub use drive_preview_cases_part2::drive_preview_render_checks;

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

