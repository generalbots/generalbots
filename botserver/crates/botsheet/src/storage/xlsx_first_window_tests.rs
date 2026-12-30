//! #3701 — the first-viewport reader must stay bounded and describe its stop.

use super::*;

const ROWS: u32 = 4_000;
const COLS: u32 = 50;

/// A dense workbook (200,000 cells) whose first 60 rows carry distinguishable
/// text and whose last cell is a sentinel no preview window may touch.
fn large_workbook() -> Vec<u8> {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let worksheet = workbook.add_worksheet();
    worksheet.set_name("Data").expect("sheet name");
    for row in 0..ROWS {
        for col in 0..COLS {
            let column = col as u16;
            if row < 60 && col < 8 {
                worksheet
                    .write_string(row, column, format!("cell {row}-{col}"))
                    .expect("text cell");
            } else {
                worksheet
                    .write_number(row, column, f64::from(row * 100 + col))
                    .expect("number cell");
            }
        }
    }
    worksheet
        .write_string(ROWS - 1, (COLS - 1) as u16, "sentinel-beyond-window")
        .expect("sentinel");
    workbook.save_to_buffer().expect("xlsx bytes")
}

fn small_workbook() -> Vec<u8> {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let worksheet = workbook.add_worksheet();
    for row in 0..3 {
        for col in 0..3 {
            worksheet
                .write_number(row, col as u16, f64::from(row * 10 + col))
                .expect("cell");
        }
    }
    workbook.save_to_buffer().expect("xlsx bytes")
}

#[test]
fn reads_only_the_requested_window_and_marks_continuation() {
    let bytes = large_workbook();
    let range = XlsxWindowRange::bounded(0, 0, 59, 7).expect("valid range");
    let window = read_first_window(&bytes, 0, range).expect("window");

    assert_eq!(window.worksheet_name, "Data");
    assert_eq!(
        window.cells.get("0,0").and_then(|cell| cell.value.clone()),
        Some("cell 0-0".to_string())
    );
    assert_eq!(
        window.cells.get("59,7").and_then(|cell| cell.value.clone()),
        Some("cell 59-7".to_string())
    );
    assert!(!window.cells.contains_key("60,0"), "row past the window");
    assert!(!window.cells.contains_key("0,8"), "column past the window");
    assert!(!window.cells.contains_key("3999,49"), "sentinel not read");
    assert!(window.truncated, "the workbook continues after the window");
    assert!(!window.complete());
    assert_eq!(window.continuation.next_row, Some(60));
    assert_eq!(window.continuation.next_col, Some(8));
    assert!(window.rows_examined <= 61, "rows read: {}", window.rows_examined);
    assert!(
        window.cells_examined < 10_000,
        "cells inspected: {}",
        window.cells_examined
    );
    assert!(window.cells.len() <= 60 * 8, "window cells: {}", window.cells.len());
    assert!(
        window.shared_strings_examined <= 60 * 8,
        "shared strings read: {}",
        window.shared_strings_examined
    );
    assert!(
        window.cells.len() < (ROWS * COLS) as usize / 10,
        "the preview never materialised the workbook"
    );
}

#[test]
fn a_middle_viewport_skips_earlier_rows_without_building_them() {
    let bytes = large_workbook();
    let range = XlsxWindowRange::bounded(2_000, 0, 2_059, 3).expect("valid range");
    let window = read_first_window(&bytes, 0, range).expect("window");

    assert_eq!(
        window.cells.get("2000,0").and_then(|cell| cell.value.clone()),
        Some("200000".to_string())
    );
    assert_eq!(
        window.cells.get("2059,3").and_then(|cell| cell.value.clone()),
        Some("205903".to_string())
    );
    assert!(!window.cells.contains_key("0,0"), "earlier rows not materialised");
    assert!(window.truncated);
    assert_eq!(window.continuation.next_row, Some(2_060));
    assert_eq!(window.continuation.next_col, Some(4));
    assert!(window.rows_examined <= 2_061);
    assert!(
        window.cells_examined < ROWS * COLS,
        "the scan stopped before the last row; inspected {} of {}",
        window.cells_examined,
        ROWS * COLS
    );
}

#[test]
fn reports_complete_when_the_window_reaches_the_end() {
    let bytes = small_workbook();
    let range = XlsxWindowRange::bounded(0, 0, 9, 9).expect("valid range");
    let window = read_first_window(&bytes, 0, range).expect("window");

    assert!(!window.truncated);
    assert!(window.complete());
    assert_eq!(window.continuation.next_row, None);
    assert_eq!(window.continuation.next_col, None);
    assert_eq!(window.rows_examined, 3);
    assert_eq!(window.cells.len(), 9);
}

#[test]
fn preview_is_triggered_only_above_a_full_import_limit() {
    let bytes = large_workbook();
    assert_eq!(needs_first_window(&bytes, 1, 250_000), Ok(true), "byte cap");
    assert_eq!(needs_first_window(&bytes, u64::MAX, 1), Ok(true), "row cap");
    assert!(
        matches!(needs_first_window(&small_workbook(), u64::MAX, 250_000), Ok(false)),
        "a workbook inside every cap keeps the full import"
    );
    assert!(needs_first_window(b"not a zip", u64::MAX, 250_000).is_err());
}

/// Minimal valid-enough OOXML package: the preview scanner only needs the
/// workbook metadata, relationship target and one worksheet part.
pub(super) fn synthetic_rows_workbook(rows: u32, cols: u32) -> Vec<u8> {
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>",
    );
    for row in 0..rows {
        xml.push_str(&format!("<row r=\"{}\">", row + 1));
        for col in 0..cols {
            let mut name = String::new();
            let mut value = col + 1;
            while value > 0 {
                let rem = (value - 1) % 26;
                name.insert(0, (b'A' + rem as u8) as char);
                value = (value - 1) / 26;
            }
            xml.push_str(&format!(
                "<c r=\"{name}{}\"><v>{}</v></c>",
                row + 1,
                row * 100 + col
            ));
        }
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData></worksheet>");
    let workbook = r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in [
        ("xl/workbook.xml", workbook),
        ("xl/_rels/workbook.xml.rels", rels),
        ("xl/worksheets/sheet1.xml", xml.as_str()),
    ] {
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(name, options).expect("zip entry");
        zip.write_all(body.as_bytes()).expect("zip body");
    }
    zip.finish().expect("zip finish").into_inner()
}

#[test]
fn narrow_50k_workbook_takes_bounded_preview_and_keeps_formula_workbook_full() {
    let narrow = synthetic_rows_workbook(50_000, 3);
    assert_eq!(
        needs_first_window(&narrow, u64::MAX, 250_000),
        Ok(true),
        "50,000 narrow rows must not take the 150k-cell full import path"
    );
    let small = synthetic_rows_workbook(2, 2);
    assert_eq!(
        needs_first_window(&small, u64::MAX, 250_000),
        Ok(false),
        "small formula-capable workbooks keep the full import"
    );
}

#[test]
fn deep_row_window_skips_rows_without_materialising_them() {
    let bytes = synthetic_rows_workbook(50_000, 3);
    let range = XlsxWindowRange::bounded(49_989, 0, 50_000, 2).expect("valid deep range");
    let window = read_first_window(&bytes, 0, range).expect("deep window");

    assert_eq!(
        window.cells.get("49989,0").and_then(|cell| cell.value.clone()),
        Some("4998900".to_string())
    );
    assert_eq!(
        window.cells.get("49999,2").and_then(|cell| cell.value.clone()),
        Some("4999902".to_string())
    );
    assert_eq!(window.cells.len(), 11 * 3, "only the requested window cells");
    assert_eq!(window.cells_examined, 11 * 3);
    assert!(!window.pending);
    assert!(!window.truncated, "the last row completes the sheet");
    assert!(window.rows_examined >= 50_000);
    assert!(
        window.shared_strings_examined == 0,
        "numeric deep window never loads shared strings"
    );
}

#[test]
fn window_ranges_are_capped_before_any_scan() {
    assert!(XlsxWindowRange::bounded(0, 0, MAX_WINDOW_ROWS, 0).is_none());
    assert!(XlsxWindowRange::bounded(0, 0, 0, MAX_WINDOW_COLS).is_none());
    assert!(XlsxWindowRange::bounded(2, 0, 1, 0).is_none());
    assert!(XlsxWindowRange::bounded(0, 0, 59, 31).is_some());
}

#[test]
fn preview_marker_is_server_only() {
    let mut sheet = Spreadsheet {
        id: "sheet".to_string(),
        name: "Preview".to_string(),
        owner_id: "user".to_string(),
        worksheets: vec![Worksheet::default()],
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        named_ranges: None,
        external_links: None,
        source_bucket: Some("gbo".to_string()),
        source_path: Some("users/user/a.xlsx".to_string()),
        source_bytes: Some(vec![1, 2, 3]),
        acl: HashMap::new(),
    };
    mark_preview(&mut sheet);
    assert!(is_preview_sheet(&sheet));
    strip_preview_details(&mut sheet);
    assert!(!is_preview_sheet(&sheet));
    assert!(sheet.source_bytes.is_none());
}


#[test]
fn deep_row_window_is_not_stopped_by_earlier_skipped_cells() {
    // 31_252 rows × 8 columns is just past the 250,000-cell scan budget that
    // used to be consumed by rows before the requested window.
    let rows = 31_252usize;
    let cols = 8usize;
    let mut xml = String::from("<worksheet><sheetData>");
    for row in 0..rows {
        xml.push_str(&format!("<row r=\"{}\">", row + 1));
        for col in 0..cols {
            xml.push_str(&format!(
                "<c r=\"{}{}\"><v>{}</v></c>",
                (b'A' + col as u8) as char,
                row + 1,
                row * 100 + col
            ));
        }
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData></worksheet>");
    let range = XlsxWindowRange::bounded(31_192, 0, 31_251, 7).expect("valid range");
    let mut cells = HashMap::new();
    let mut shared_refs = Vec::new();
    let mut stats = ScanStats::default();
    super::scan::scan_worksheet(
        std::io::BufReader::new(std::io::Cursor::new(xml.into_bytes())),
        range,
        &mut cells,
        &mut shared_refs,
        &mut stats,
    )
    .expect("scan");
    assert!(!stats.scan_budget_hit, "skipped rows must not consume the window budget");
    assert_eq!(
        cells.get("31251,7").and_then(|cell| cell.value.clone()),
        Some("3125107".to_string())
    );
    assert!(stats.cells_examined < MAX_SCAN_CELLS);
}

#[test]
fn scan_budget_stop_reports_explicit_pending_state() {
    let mut xml = String::from("<worksheet><sheetData><row r=\"1\">");
    for _ in 0..250_001 {
        xml.push_str("<c/>");
    }
    xml.push_str("</row></sheetData></worksheet>");
    let range = XlsxWindowRange::bounded(0, 0, 0, 255).expect("valid range");
    let mut cells = HashMap::new();
    let mut shared_refs = Vec::new();
    let mut stats = ScanStats::default();
    super::scan::scan_worksheet(
        std::io::BufReader::new(std::io::Cursor::new(xml.into_bytes())),
        range,
        &mut cells,
        &mut shared_refs,
        &mut stats,
    )
    .expect("scan");
    assert!(stats.scan_budget_hit);
    let window = XlsxFirstWindow {
        worksheet_index: 0,
        worksheet_name: "Data".to_string(),
        sheets: Vec::new(),
        cells,
        truncated: true,
        pending: true,
        continuation: WindowContinuation { next_row: Some(0), next_col: None },
        rows_examined: stats.rows_examined,
        cells_examined: stats.cells_examined,
        shared_strings_examined: 0,
    };
    assert!(!window.complete());
    assert_eq!(window.status(), "pending");
}

#[test]
fn deep_row_skips_empty_cells_before_the_window_budget() {
    let mut xml = String::from("<worksheet><sheetData><row r=\"1\">");
    for _ in 0..250_001 {
        xml.push_str("<c/>");
    }
    xml.push_str("</row><row r=\"2\"><c r=\"B2\"><v>7</v></c></row></sheetData></worksheet>");
    let range = XlsxWindowRange::bounded(1, 1, 1, 1).expect("valid range");
    let mut cells = HashMap::new();
    let mut shared_refs = Vec::new();
    let mut stats = ScanStats::default();
    super::scan::scan_worksheet(
        std::io::BufReader::new(std::io::Cursor::new(xml.into_bytes())),
        range,
        &mut cells,
        &mut shared_refs,
        &mut stats,
    )
    .expect("scan");
    assert!(!stats.scan_budget_hit, "cells before the window are not charged");
    assert_eq!(
        cells.get("1,1").and_then(|cell| cell.value.clone()),
        Some("7".to_string())
    );
}

#[test]
fn empty_cells_past_the_column_window_still_mark_continuation() {
    let xml = b"<worksheet><sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c><c r=\"B1\"/></row></sheetData></worksheet>";
    let range = XlsxWindowRange::bounded(0, 0, 0, 0).expect("valid range");
    let mut cells = HashMap::new();
    let mut shared_refs = Vec::new();
    let mut stats = ScanStats::default();
    super::scan::scan_worksheet(
        std::io::BufReader::new(std::io::Cursor::new(xml.to_vec())),
        range,
        &mut cells,
        &mut shared_refs,
        &mut stats,
    )
    .expect("scan");
    assert!(stats.has_more_cols);
}

#[test]
fn push_limited_truncates_on_utf8_boundaries_without_exceeding_budget() {
    let mut target = String::new();
    let fits = "é".repeat(MAX_CELL_TEXT / 2);
    let mut truncated = false;
    super::scan::push_limited(&mut target, &fits, &mut truncated);
    assert!(!truncated);
    assert_eq!(target.len(), MAX_CELL_TEXT);

    let mut target = String::new();
    let over = format!("{}a", "é".repeat(MAX_CELL_TEXT / 2));
    let mut truncated = false;
    super::scan::push_limited(&mut target, &over, &mut truncated);
    assert!(truncated);
    assert!(target.len() <= MAX_CELL_TEXT);
    assert!(target.chars().all(|ch| ch == 'é'));
}
