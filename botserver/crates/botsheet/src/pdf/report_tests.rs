//! Report printer expectations: engine parity, repeated headers, page splits,
//! range validation and byte determinism (#3200).

use super::*;
use crate::pdf::report_layout::Layout;
use botsheet_core::engine::value::CellValue;
use botsheet_core::types::{CellData, CellStyle, MergedCell, Worksheet};
use std::collections::HashMap;

fn text(value: &str) -> CellData {
    CellData {
        value: Some(value.to_string()),
        ..CellData::default()
    }
}

fn formatted(value: f64, code: &str) -> CellData {
    CellData {
        value: Some(value.to_string()),
        typed: Some(CellValue::Number(value)),
        format: Some(code.to_string()),
        ..CellData::default()
    }
}

fn aligned(value: &str, align: &str) -> CellData {
    CellData {
        value: Some(value.to_string()),
        style: Some(CellStyle {
            text_align: Some(align.to_string()),
            ..CellStyle::default()
        }),
        ..CellData::default()
    }
}

fn worksheet(data: HashMap<String, CellData>) -> Worksheet {
    Worksheet {
        name: "Report".to_string(),
        data,
        ..Worksheet::default()
    }
}

fn whole(range: (u32, u32, u32, u32)) -> ReportRange {
    ReportRange {
        first_row: range.0,
        last_row: range.1,
        first_col: range.2,
        last_col: range.3,
    }
}

fn pdf_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).to_string()
}

#[test]
fn a_formatted_grid_prints_with_engine_parity() {
    let mut data = HashMap::new();
    data.insert("0,0".to_string(), text("Revenue"));
    data.insert("0,1".to_string(), text("Share"));
    data.insert("1,0".to_string(), formatted(1234.5, "#,##0.00"));
    data.insert("1,1".to_string(), formatted(0.125, "0.0%"));
    data.insert("2,0".to_string(), formatted(45000.0, "yyyy-mm-dd"));
    data.insert("2,1".to_string(), aligned("centered", "center"));
    let mut sheet = worksheet(data);
    sheet.merged_cells = Some(vec![MergedCell {
        start_row: 3,
        start_col: 0,
        end_row: 3,
        end_col: 1,
    }]);
    sheet.data.insert("3,0".to_string(), text("Merged title"));
    sheet.data.insert("3,1".to_string(), text("covered"));

    let pdf = render_report(&sheet, whole((0, 3, 0, 1)), &ReportOptions::default())
        .expect("report should render");
    let text = pdf_text(&pdf);

    // Number formats, dates and percentages come from the engine's formatter.
    assert!(text.contains("(1,234.50)"), "{text}");
    assert!(text.contains("(12.5%)"), "{text}");
    assert!(text.contains("(2023-03-15)"), "{text}");
    // A merge prints its anchor once and never the covered cell.
    assert_eq!(text.matches("(Merged title)").count(), 1, "{text}");
    assert!(!text.contains("(covered)"), "{text}");
    // Portrait A4 by default, with the range in the page header.
    assert!(text.contains("/MediaBox [0 0 595 842]"), "{text}");
    assert!(text.contains("(A1:B4)"), "{text}");
}

#[test]
fn the_title_rows_repeat_on_every_page_and_pages_are_numbered() {
    let mut data = HashMap::new();
    data.insert("0,0".to_string(), text("Header row"));
    for row in 1..=80u32 {
        data.insert(format!("{row},0"), text(&format!("row {row}")));
    }
    let sheet = worksheet(data);
    let options = ReportOptions {
        repeat_rows: Some((0, 0)),
        page_numbers: true,
        ..ReportOptions::default()
    };
    let pdf = render_report(&sheet, whole((0, 80, 0, 0)), &options).expect("report");
    let text = pdf_text(&pdf);

    let pages = text.matches("/Type /Page ").count();
    assert!(pages > 1, "80 rows must split across pages: {pages}");
    assert_eq!(
        text.matches("(Header row)").count(),
        pages,
        "the title row must repeat once per page: {text}"
    );
    assert!(text.contains(&format!("(Page 1 of {pages})")), "{text}");
    assert!(text.contains(&format!("(Page {pages} of {pages})")), "{text}");
}

#[test]
fn a_wide_range_splits_into_column_bands_and_fit_to_width_keeps_one() {
    let mut data = HashMap::new();
    let mut widths = HashMap::new();
    for col in 0..12u32 {
        data.insert(format!("0,{col}"), text(&format!("c{col}")));
        widths.insert(col, 20);
    }
    let mut sheet = worksheet(data);
    sheet.column_widths = Some(widths);

    let fitted = Layout::new(
        &sheet,
        whole((0, 0, 0, 11)),
        &ReportOptions {
            scale: ScaleMode::Fit(1),
            ..ReportOptions::default()
        },
    );
    assert_eq!(fitted.col_bands.len(), 1, "fit-to-width keeps one band");

    let split = Layout::new(
        &sheet,
        whole((0, 0, 0, 11)),
        &ReportOptions {
            scale: ScaleMode::Fit(0),
            ..ReportOptions::default()
        },
    );
    assert!(
        split.col_bands.len() > 1,
        "without fitting the columns must paginate: {:?}",
        split.col_bands
    );
}

#[test]
fn landscape_and_paper_size_drive_the_page_box() {
    let sheet = worksheet(HashMap::from([("0,0".to_string(), text("x"))]));
    let landscape = render_report(
        &sheet,
        whole((0, 0, 0, 0)),
        &ReportOptions {
            landscape: true,
            paper: Paper::Legal,
            ..ReportOptions::default()
        },
    )
    .expect("report");
    assert!(pdf_text(&landscape).contains("/MediaBox [0 0 1008 612]"));
}

#[test]
fn gridlines_add_strokes_when_requested() {
    let sheet = worksheet(HashMap::from([("0,0".to_string(), text("x"))]));
    let plain = render_report(&sheet, whole((0, 0, 0, 0)), &ReportOptions::default())
        .expect("report");
    let ruled = render_report(
        &sheet,
        whole((0, 0, 0, 0)),
        &ReportOptions { gridlines: true, ..ReportOptions::default() },
    )
    .expect("report");
    // The title rule is drawn either way; only the grid strokes use 0.4 w.
    assert!(!pdf_text(&plain).contains("0.4 w"), "no grid strokes by default");
    assert!(pdf_text(&ruled).contains("0.4 w"), "gridlines must stroke");
    assert!(
        pdf_text(&ruled).matches(" l S\n").count() > pdf_text(&plain).matches(" l S\n").count()
    );
}

#[test]
fn invalid_ranges_are_rejected_and_valid_ones_normalize() {
    assert_eq!(ReportRange::parse("bogus"), Err(ReportError::InvalidRange));
    assert_eq!(ReportRange::parse(""), Err(ReportError::InvalidRange));
    assert_eq!(ReportRange::parse("A1:B"), Err(ReportError::InvalidRange));

    let parsed = ReportRange::parse("Sheet2!B2:C3").expect("sheet-qualified range");
    assert_eq!((parsed.first_row, parsed.first_col), (1, 1));
    assert_eq!((parsed.last_row, parsed.last_col), (2, 2));
    assert_eq!(parsed.to_a1(), "B2:C3");
    assert_eq!(parsed.cell_count(), 4);
    assert_eq!(ReportError::InvalidRange.code(), "invalid_range");
}

#[test]
fn the_same_workbook_renders_identical_bytes() {
    let mut data = HashMap::new();
    for row in 0..40u32 {
        data.insert(format!("{row},0"), text(&format!("value {row}")));
        data.insert(format!("{row},1"), formatted(row as f64 * 1.5, "#,##0.00"));
    }
    let sheet = worksheet(data);
    let options = ReportOptions {
        repeat_rows: Some((0, 0)),
        page_numbers: true,
        ..ReportOptions::default()
    };
    let first = render_report(&sheet, whole((0, 39, 0, 1)), &options).expect("report");
    let second = render_report(&sheet, whole((0, 39, 0, 1)), &options).expect("report");
    assert_eq!(first, second, "PDF bytes must be deterministic");
    assert!(pdf_text(&first).starts_with("%PDF-1.4"));
    assert!(pdf_text(&first).ends_with("%%EOF\n"));
}

#[test]
fn hidden_rows_and_columns_never_print() {
    let mut data = HashMap::new();
    data.insert("0,0".to_string(), text("visible"));
    data.insert("0,1".to_string(), text("hidden column"));
    data.insert("1,0".to_string(), text("hidden row"));
    let mut sheet = worksheet(data);
    sheet.hidden_columns = Some(vec![1]);
    sheet.hidden_rows = Some(vec![1]);
    let pdf = render_report(&sheet, whole((0, 1, 0, 1)), &ReportOptions::default())
        .expect("report");
    let text = pdf_text(&pdf);
    assert!(text.contains("(visible)"), "{text}");
    assert!(!text.contains("(hidden column)"), "{text}");
    assert!(!text.contains("(hidden row)"), "{text}");
}
