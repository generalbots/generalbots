//! #4180 — deep first-window reads must keep valid worksheet XML around the
//! skipped-row slice (open/close tags and preamble preserved).

use super::tests::synthetic_rows_workbook;
use super::*;

fn package(worksheet_xml: &str, shared_strings: Option<&str>) -> Vec<u8> {
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    let workbook = r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut entries: Vec<(&str, &str)> = vec![
        ("xl/workbook.xml", workbook),
        ("xl/_rels/workbook.xml.rels", rels),
        ("xl/worksheets/sheet1.xml", worksheet_xml),
    ];
    if let Some(strings) = shared_strings {
        entries.push(("xl/sharedStrings.xml", strings));
    }
    for (name, body) in entries {
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(name, options).expect("zip entry");
        zip.write_all(body.as_bytes()).expect("zip body");
    }
    zip.finish().expect("zip finish").into_inner()
}

#[test]
fn deep_last_row_and_crossing_eof_on_50k_narrow_sheet_are_well_formed() {
    let bytes = synthetic_rows_workbook(50_000, 3);
    let last = XlsxWindowRange::bounded(49_999, 0, 49_999, 2).expect("last row range");
    let window = read_first_window(&bytes, 0, last).expect("last row window");
    assert_eq!(window.cells.len(), 3);
    assert_eq!(
        window.cells.get("49999,0").and_then(|cell| cell.value.clone()),
        Some("4999900".to_string())
    );
    assert_eq!(
        window.cells.get("49999,2").and_then(|cell| cell.value.clone()),
        Some("4999902".to_string())
    );
    assert_eq!(window.cells_examined, 3);
    assert_eq!(window.rows_examined, 50_000);
    assert!(window.complete(), "the final row is a complete window");
    assert_eq!(window.continuation.next_row, None);

    let crossing = XlsxWindowRange::bounded(49_989, 0, 50_001, 2).expect("crossing range");
    let window = read_first_window(&bytes, 0, crossing).expect("crossing EOF window");
    assert_eq!(window.cells.len(), 11 * 3);
    assert_eq!(window.cells_examined, 11 * 3);
    assert_eq!(window.rows_examined, 50_000);
    assert!(window.complete(), "crossing EOF completes at the final row");
    assert_eq!(window.continuation.next_row, None);

    let past = XlsxWindowRange::bounded(50_100, 0, 50_159, 2).expect("past EOF range");
    let window = read_first_window(&bytes, 0, past).expect("past EOF window");
    assert!(window.cells.is_empty(), "past EOF returns no cells");
    assert_eq!(window.cells_examined, 0);
    assert_eq!(window.rows_examined, 50_000);
    assert!(window.complete());
    assert!(!window.pending);
    assert_eq!(window.continuation.next_row, None);
}

#[test]
fn deep_window_keeps_continuation_before_the_last_row() {
    let bytes = synthetic_rows_workbook(50_000, 3);
    let range = XlsxWindowRange::bounded(49_989, 0, 49_997, 2).expect("partial deep range");
    let window = read_first_window(&bytes, 0, range).expect("partial deep window");
    assert_eq!(window.cells.len(), 9 * 3);
    assert_eq!(window.cells_examined, 9 * 3);
    assert!(window.truncated);
    assert!(!window.complete());
    assert_eq!(window.continuation.next_row, Some(49_998));
    assert_eq!(window.continuation.next_col, None);

    let next = XlsxWindowRange::bounded(49_998, 0, 49_999, 2).expect("next range");
    let window = read_first_window(&bytes, 0, next).expect("next window");
    assert_eq!(window.cells.len(), 2 * 3);
    assert_eq!(
        window.cells.get("49998,0").and_then(|cell| cell.value.clone()),
        Some("4999800".to_string())
    );
    assert_eq!(
        window.cells.get("49999,2").and_then(|cell| cell.value.clone()),
        Some("4999902".to_string())
    );
    assert!(window.complete());
}

#[test]
fn deep_window_on_wide_8_column_50k_sheet_stays_bounded() {
    let bytes = synthetic_rows_workbook(50_000, 8);
    let range = XlsxWindowRange::bounded(49_988, 0, 50_000, 7).expect("wide deep range");
    let window = read_first_window(&bytes, 0, range).expect("wide deep window");
    assert_eq!(window.cells.len(), 12 * 8);
    assert_eq!(window.cells_examined, 12 * 8);
    assert_eq!(
        window.cells.get("49988,7").and_then(|cell| cell.value.clone()),
        Some("4998807".to_string())
    );
    assert_eq!(
        window.cells.get("49999,7").and_then(|cell| cell.value.clone()),
        Some("4999907".to_string())
    );
    assert!(!window.cells.contains_key("0,0"));
    assert!(window.complete());
    assert_eq!(window.rows_examined, 50_000);
    assert_eq!(window.shared_strings_examined, 0);
}

#[test]
fn deep_window_preserves_shared_strings_formulas_and_style_attrs() {
    let worksheet = r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><dimension ref="A1:C123"/><sheetViews><sheetView workbookViewId="0"/></sheetViews><sheetData><row r="1"><c r="A1" t="s" s="1"><v>0</v></c></row><row r='2'><c r='A2'><v>1</v></c></row><row r='123' spans='1:3' ht='18'><c r="A123" t="s" s="4"><v>1</v></c><c r="B123" s="2"><f>SUM(A1:A2)</f><v>3</v></c><c r="C123" s="3"><v>42</v></c></row></sheetData></worksheet>"#;
    let strings = r#"<?xml version="1.0" encoding="UTF-8"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="2" uniqueCount="2"><si><t>first</t></si><si><t>hello &amp; &lt;deep&gt;</t></si></sst>"#;
    let bytes = package(worksheet, Some(strings));
    let range = XlsxWindowRange::bounded(122, 0, 122, 2).expect("quoted multi-char row range");
    let window = read_first_window(&bytes, 0, range).expect("shared/formula deep window");

    assert_eq!(window.cells.len(), 3);
    assert_eq!(
        window.cells.get("122,0").and_then(|cell| cell.value.clone()),
        Some("hello & <deep>".to_string())
    );
    let formula = window.cells.get("122,1").expect("formula cell");
    assert_eq!(formula.value.clone(), Some("3".to_string()));
    assert_eq!(formula.formula.clone(), Some("=SUM(A1:A2)".to_string()));
    assert_eq!(
        window.cells.get("122,2").and_then(|cell| cell.value.clone()),
        Some("42".to_string())
    );
    assert!(
        window.shared_strings_examined <= 2,
        "only referenced shared strings are examined: {}",
        window.shared_strings_examined
    );
    assert!(window.complete());
    assert!(window.cells.len() < 10, "earlier rows are not materialised");
}

#[test]
fn deep_windows_on_short_and_empty_sheets_report_complete_or_past_end() {
    let short = package(
        r#"<worksheet><sheetData><row r="1"><c r="A1"><v>10</v></c></row><row r="2"><c r="A2"><v>20</v></c></row><row r="3"><c r="A3"><v>30</v></c></row></sheetData></worksheet>"#,
        None,
    );
    let past = XlsxWindowRange::bounded(10, 0, 20, 0).expect("past short range");
    let window = read_first_window(&short, 0, past).expect("past short sheet");
    assert!(window.cells.is_empty());
    assert_eq!(window.rows_examined, 3);
    assert!(window.complete());
    assert!(!window.truncated);

    let tail = XlsxWindowRange::bounded(1, 0, 2, 0).expect("short tail range");
    let window = read_first_window(&short, 0, tail).expect("short tail");
    assert_eq!(window.cells.len(), 2);
    assert_eq!(
        window.cells.get("1,0").and_then(|cell| cell.value.clone()),
        Some("20".to_string())
    );
    assert_eq!(
        window.cells.get("2,0").and_then(|cell| cell.value.clone()),
        Some("30".to_string())
    );
    assert_eq!(window.rows_examined, 3);
    assert!(window.complete());

    for empty_xml in [
        r#"<worksheet><sheetData/></worksheet>"#,
        r#"<worksheet><sheetData></sheetData></worksheet>"#,
    ] {
        let empty = package(empty_xml, None);
        let range = XlsxWindowRange::bounded(5, 0, 9, 0).expect("empty range");
        let window = read_first_window(&empty, 0, range).expect("empty deep window");
        assert!(window.cells.is_empty());
        assert_eq!(window.rows_examined, 0);
        assert!(window.complete());
        assert!(!window.pending);
    }
}

#[test]
fn malformed_deep_worksheet_still_refuses_honestly() {
    let malformed = r#"<worksheet><sheetData><row r="1"><c r="A1"><v>1</v></c></row><row r="10"><c r="A10"><v>10</v></c></wrong></row></sheetData></worksheet>"#;
    let bytes = package(malformed, None);
    let range = XlsxWindowRange::bounded(9, 0, 9, 0).expect("malformed range");
    let error = read_first_window(&bytes, 0, range).expect_err("malformed XML must fail");
    assert!(
        error.contains("worksheet XML is not readable"),
        "unexpected error: {error}"
    );
}
