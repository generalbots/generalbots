//! Hand-encoded two-sheet package exercising both readers without Excel.
use super::*;
use crate::storage::import_binary::{parse_binary_with_limits, xlsb_records::record};
use botsheet_core::types::ImportFeature;
use std::io::{Cursor, Write};

fn bundle(id: u32, relationship: &str, name: &str) -> Vec<u8> {
    let mut body = vec![0; 4];
    body.extend(id.to_le_bytes());
    for text in [relationship, name] {
        body.extend((text.encode_utf16().count() as u32).to_le_bytes());
        for unit in text.encode_utf16() {
            body.extend(unit.to_le_bytes());
        }
    }
    record(0x9c, &body)
}

fn column(first: u32, last: u32, flags: u8) -> Vec<u8> {
    let mut body = Vec::new();
    for word in [first, last, 20 * 256, 0] {
        body.extend(word.to_le_bytes());
    }
    body.extend([flags, 0]);
    record(COLUMN_INFO, &body)
}

fn sheet(custom: bool) -> Vec<u8> {
    let mut body = record(0x81, &[]);
    body.extend(record(
        0x94,
        &[0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0],
    ));
    if custom {
        body.extend(record(0x186, &[]));
        body.extend(column(1, 2, 2));
        body.extend(column(3, 3, 1));
        body.extend(record(0x187, &[]));
    }
    body.extend(record(0x91, &[]));
    for (index, flag) in [(2, 0x20), (3, 0x10)] {
        let mut row = [0; 17];
        row[0] = index;
        row[8..10].copy_from_slice(&600u16.to_le_bytes());
        if custom {
            row[11] = flag;
        }
        body.extend(record(ROW_HEADER, &row));
    }
    let mut cell = vec![3, 0, 0, 0, 0, 0, 0, 0];
    cell.extend(42f64.to_le_bytes());
    body.extend(record(5, &cell));
    body.extend(record(0x92, &[]));
    if custom {
        body.extend(record(BRT_BEGIN_MERGE_CELLS, &1u32.to_le_bytes()));
        body.extend(record(
            BRT_MERGE_CELL,
            &[1, 0, 0, 0, 1, 0, 0, 0, 4, 0, 0, 0, 5, 0, 0, 0],
        ));
        body.extend(record(BRT_END_MERGE_CELLS, &[]));
    }
    body.extend(record(0x82, &[]));
    body
}

#[test]
fn two_sheets_follow_relationships_instead_of_file_order() -> Result<(), Box<dyn std::error::Error>>
{
    assert_eq!(scan_sheet_body(&sheet(true), "Custom", &BinaryLimits::for_tests())?.merges.len(), 1);
    let mut book = record(0x83, &[]);
    book.extend(record(0x8f, &[]));
    book.extend(bundle(1, "rId2", "Default"));
    book.extend(bundle(2, "rId1", "Custom"));
    book.extend(record(0x90, &[]));
    book.extend(record(0x84, &[]));
    let rels = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
      <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.bin"/>
      <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.bin"/>
    </Relationships>"#;
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (path, bytes) in [
        ("docProps/thumbnail.jpeg", vec![0; 8192]),
        ("xl/workbook.bin", book),
        ("xl/_rels/workbook.bin.rels", rels.to_vec()),
        ("xl/worksheets/sheet1.bin", sheet(true)),
        ("xl/worksheets/sheet2.bin", sheet(false)),
    ] {
        zip.start_file(
            path,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )?;
        zip.write_all(&bytes)?;
    }
    let bytes = zip.finish()?.into_inner();
    assert_eq!(crate::storage::detect_spreadsheet_format(&bytes), "xlsb");
    let import = parse_binary_with_limits(&bytes, "xlsb", &BinaryLimits::for_tests())?;
    assert_eq!(import.worksheets.len(), 2);
    let default = &import.worksheets[0];
    assert!(default.row_heights.is_none() && default.column_widths.is_none());
    assert!(default.hidden_rows.is_none() && default.hidden_columns.is_none());
    let custom = &import.worksheets[1];
    assert_eq!(custom.row_heights, Some(HashMap::from([(2, 30)])));
    assert_eq!(
        custom.column_widths,
        Some(HashMap::from([(1, 20), (2, 20)]))
    );
    assert_eq!(custom.hidden_rows, Some(vec![3]));
    assert_eq!(custom.hidden_columns, Some(vec![3]));
    assert_eq!(
        custom
            .data
            .get("3,3")
            .and_then(|cell| cell.value.as_deref()),
        Some("42")
    );
    let merged = custom
        .merged_cells
        .as_ref()
        .and_then(|ranges| ranges.first());
    assert_eq!(
        merged.map(|m| (m.start_row, m.end_row, m.start_col, m.end_col)),
        Some((1, 1, 4, 5))
    );
    for (feature, count) in [
        (ImportFeature::RowHeights, 1),
        (ImportFeature::ColumnWidths, 2),
        (ImportFeature::HiddenRowsColumns, 2),
    ] {
        assert_eq!(import.report.kept_count(feature), count);
        assert_eq!(import.report.drop_reason(feature), None);
    }
    let preview = botooxml::xlsb_preview::preview(&bytes, 1);
    assert!(
        preview.as_ref().is_ok_and(|json| json.contains("[2, 40]")),
        "{preview:?}"
    );
    assert_sibling_round_trip(bytes, import.worksheets)?;
    Ok(())
}

fn assert_sibling_round_trip(
    bytes: Vec<u8>,
    worksheets: Vec<crate::types::Worksheet>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut sheet = crate::storage::create_new_spreadsheet("owner");
    sheet.source_path = Some("drive/layout.xlsb".to_owned());
    sheet.source_bucket = Some("drive".to_owned());
    sheet.source_bytes = Some(bytes.clone());
    sheet.worksheets = worksheets;
    let target = crate::storage::save_back_target(&sheet).ok_or("missing save target")?;
    assert!(!target.in_place);
    assert_eq!(target.path, "drive/layout.gbsheet.xlsx");
    let sibling = crate::storage::produce_xlsx(&sheet)?;
    assert_eq!(sheet.source_bytes.as_deref(), Some(bytes.as_slice()));
    let mut reopened = crate::storage::parse_xlsx_to_worksheets(&sibling.bytes, "xlsx")?;
    assert_eq!(reopened.len(), 2);
    assert!(reopened[0].hidden_rows.is_none());
    assert!(reopened[0].hidden_columns.is_none());
    let custom = &mut reopened[1];
    assert_eq!(custom.name, "Custom");
    assert_eq!(
        custom.row_heights.as_ref().and_then(|h| h.get(&2)),
        Some(&30)
    );
    for index in [1, 2] {
        assert_eq!(
            custom.column_widths.as_ref().and_then(|w| w.get(&index)),
            Some(&20)
        );
    }
    let merged = custom
        .merged_cells
        .as_ref()
        .and_then(|ranges| ranges.first());
    assert_eq!(
        merged.map(|m| (m.start_row, m.end_row, m.start_col, m.end_col)),
        Some((1, 1, 4, 5))
    );
    assert_eq!(custom.hidden_columns.take(), Some(vec![3]));
    assert_eq!(custom.hidden_rows.take(), Some(vec![3]));
    assert_eq!(
        custom
            .data
            .get("3,3")
            .and_then(|cell| cell.value.as_deref()),
        Some("42")
    );
    Ok(())
}

#[test]
fn an_embedded_filename_does_not_turn_xlsx_into_xlsb() -> Result<(), Box<dyn std::error::Error>> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(
        "xl/workbook.xml",
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
    )?;
    zip.write_all(b"<workbook><!-- xl/workbook.bin --></workbook>")?;
    let bytes = zip.finish()?.into_inner();
    assert_eq!(crate::storage::detect_spreadsheet_format(&bytes), "xlsx");
    Ok(())
}

#[test]
fn corrupt_or_over_budget_ranges_are_not_retained() -> Result<(), BinaryImportError> {
    let mut limits = BinaryLimits::for_tests();
    limits.max_cells_per_sheet = 2;
    for (body, reason) in [
        (column(2, 1, 3), DropReason::Malformed),
        (column(0, 16_384, 3), DropReason::Malformed),
        (column(0, 2, 3), DropReason::OverLimit),
        (record(COLUMN_INFO, &[0; 17]), DropReason::Malformed),
        (vec![0x80], DropReason::Malformed),
    ] {
        let part = scan_sheet_body(&body, "Test", &limits)?;
        assert!(part.column_widths.is_empty() && part.hidden_columns.is_empty());
        assert_eq!(part.column_loss, Some(reason));
    }
    Ok(())
}
