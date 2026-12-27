//! #4839 — BIFF12 layout records: rows, columns and hidden flags.

use super::*;
use crate::storage::import_binary::xlsb_records::record;
use botsheet_core::types::ImportFeature;

fn merge_payload(start_row: u32, end_row: u32, start_col: u32, end_col: u32) -> Vec<u8> {
    let mut payload = Vec::new();
    for value in [start_row, end_row, start_col, end_col] {
        payload.extend_from_slice(&value.to_le_bytes());
    }
    payload
}

fn row_header_payload(row: u32, height_twips: u16, flags: u8) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&row.to_le_bytes());
    payload.extend_from_slice(&0u32.to_le_bytes());
    payload.extend_from_slice(&height_twips.to_le_bytes());
    payload.push(0);
    payload.push(flags);
    payload
}

fn col_info_payload(first: u32, last: u32, width: u32, flags: u8) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&first.to_le_bytes());
    payload.extend_from_slice(&last.to_le_bytes());
    payload.extend_from_slice(&width.to_le_bytes());
    payload.extend_from_slice(&0u32.to_le_bytes());
    payload.push(flags);
    payload.push(0);
    payload
}

#[test]
fn row_heights_and_hidden_flags_are_read_from_the_row_header() {
    let mut body = record(BRT_ROW_HDR, &row_header_payload(0, 600, 0));
    body.extend(record(
        BRT_ROW_HDR,
        &row_header_payload(1, 255, ROW_HIDDEN_FLAG),
    ));
    body.extend(record(BRT_ROW_HDR, &row_header_payload(2, 300, 0)));
    let limits = BinaryLimits::for_tests();
    let part = scan_sheet_body(&body, "Data", &limits).unwrap_or_default();
    assert_eq!(part.row_heights.get(&0), Some(&30), "600 twips = 30 pt");
    assert_eq!(
        part.row_heights.get(&1),
        None,
        "the default 255 twips is not stored"
    );
    assert_eq!(part.row_heights.get(&2), Some(&15));
    assert_eq!(part.hidden_rows, vec![1]);
}

#[test]
fn column_widths_and_hidden_columns_expand_ranges() {
    let mut body = record(BRT_COL_INFO, &col_info_payload(1, 3, 7680, 0));
    body.extend(record(
        BRT_COL_INFO,
        &col_info_payload(4, 4, 2048, COL_HIDDEN_FLAG),
    ));
    body.extend(record(BRT_COL_INFO, &col_info_payload(5, 5, 4096, 0)));
    let limits = BinaryLimits::for_tests();
    let part = scan_sheet_body(&body, "Data", &limits).unwrap_or_default();
    for col in 1..=3 {
        assert_eq!(
            part.column_widths.get(&col),
            Some(&30),
            "the range expands to every column"
        );
    }
    assert_eq!(
        part.column_widths.get(&4),
        None,
        "a default-width column is not stored"
    );
    assert_eq!(part.column_widths.get(&5), Some(&16));
    assert_eq!(part.hidden_columns, vec![4]);
}

#[test]
fn out_of_range_column_ranges_are_ignored() {
    let mut body = record(BRT_COL_INFO, &col_info_payload(5, 4, 7680, 0));
    body.extend(record(
        BRT_COL_INFO,
        &col_info_payload(0, MAX_EXCEL_COLS, 7680, COL_HIDDEN_FLAG),
    ));
    body.extend(record(BRT_COL_INFO, &[0u8; 12]));
    let limits = BinaryLimits::for_tests();
    let part = scan_sheet_body(&body, "Data", &limits).unwrap_or_default();
    assert!(part.column_widths.is_empty());
    assert!(part.hidden_columns.is_empty());
}

#[test]
fn out_of_range_row_headers_are_ignored() {
    let mut body = record(
        BRT_ROW_HDR,
        &row_header_payload(MAX_EXCEL_ROWS, 600, ROW_HIDDEN_FLAG),
    );
    let limits = BinaryLimits::for_tests();
    let part = scan_sheet_body(&body, "Data", &limits).unwrap_or_default();
    assert!(part.row_heights.is_empty());
    assert!(part.hidden_rows.is_empty());
}

#[test]
fn the_xlsb_report_no_longer_drops_layout_features() {
    let dropped = crate::storage::import_binary::DROPPED_XLSB;
    for feature in [
        ImportFeature::ColumnWidths,
        ImportFeature::RowHeights,
        ImportFeature::HiddenRowsColumns,
    ] {
        assert!(
            !dropped.iter().any(|(dropped, _)| *dropped == feature),
            "{feature:?} must now be reported as kept, not dropped"
        );
    }
}

#[test]
fn a_merge_outside_its_block_is_ignored() {
    let mut body = record(BRT_MERGE_CELL, &merge_payload(0, 1, 0, 1));
    body.extend(record(BRT_BEGIN_MERGE_CELLS, &[1, 0, 0, 0]));
    body.extend(record(BRT_MERGE_CELL, &merge_payload(2, 3, 0, 1)));
    body.extend(record(BRT_END_MERGE_CELLS, &[]));
    let limits = BinaryLimits::for_tests();
    let part = scan_sheet_body(&body, "Data", &limits).unwrap_or_default();
    assert_eq!(part.merges.len(), 1, "only the in-block merge counts");
    assert_eq!(part.merges[0].start_row, 2);
}

#[test]
fn an_out_of_range_merge_is_refused() {
    assert!(merge_cell(&merge_payload(0, 2_000_000, 0, 1)).is_none());
    assert!(
        merge_cell(&merge_payload(1, 0, 0, 1)).is_none(),
        "reversed rows"
    );
    assert!(merge_cell(&merge_payload(0, 1, 0, 1)).is_some());
    assert!(merge_cell(&[0u8; 12]).is_none(), "short body");
}

#[test]
fn the_merge_cap_is_a_typed_refusal() {
    let mut body = record(BRT_BEGIN_MERGE_CELLS, &[1, 0, 0, 0]);
    for row in 0..3u32 {
        body.extend(record(BRT_MERGE_CELL, &merge_payload(row, row, 0, 1)));
    }
    let mut limits = BinaryLimits::for_tests();
    limits.max_merges_per_sheet = 2;
    let result = scan_sheet_body(&body, "Data", &limits);
    let refused = matches!(
        &result,
        Err(BinaryImportError::TooManyMerges { sheet, limit, .. })
            if sheet == "Data" && *limit == 2
    );
    assert!(refused, "expected a typed merge refusal, got {result:?}");
}

#[test]
fn number_formats_resolve_through_the_cell_xf_table() {
    let mut layout = XlsbLayout::default();
    layout.formats.insert(164, "$#,##0.00".to_string());
    layout.cell_xf_formats = vec![0, 164];
    let mut part = SheetPart::default();
    part.cell_formats.insert((2, 3), 1);
    layout.sheets.insert("Data".to_string(), part);
    assert_eq!(
        layout.format_code("Data", 2, 3).as_deref(),
        Some("$#,##0.00")
    );
    assert_eq!(layout.format_code("Data", 0, 0), None, "no style reference");
    assert_eq!(layout.format_code("Missing", 2, 3), None, "no such sheet");
}
