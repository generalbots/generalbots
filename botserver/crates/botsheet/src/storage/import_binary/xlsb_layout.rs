//! BIFF12 (`.xlsb`) layout scanner.
//!
//! `calamine` reads `.xlsb` cell values and formulas but exposes no layout at
//! all. This scanner walks the BIFF12 record streams the reader ignores —
//! `xl/workbook.bin` (sheet list), `xl/styles.bin` (number formats) and each
//! `xl/worksheets/*.bin` (merged ranges, per-cell style reference) — and maps
//! them onto the worksheet model (#3194).
//!
//! Everything is defensive: a record with an unexpected length, an unknown
//! sheet part or a missing relationship is skipped, never guessed. When the
//! mapping cannot be established the caller keeps values/formulas and reports
//! the layout features as dropped.

use super::biff8_style::builtin_format_code;
use super::{BinaryImportError, BinaryLimits};
use botooxml::xlsb_layout::{decode_xlsb_layout, LayoutError, COLUMN_INFO, ROW_HEADER};
use botooxml::xlsb_records::{read_u16, read_u32, records, wide_string};
use botsheet_core::types::{DropReason, MergedCell};
use std::collections::{BTreeSet, HashMap};
use std::io::{Read, Seek};

const BRT_BLANK: u16 = 0x0001;
const BRT_LAST_CELL: u16 = 0x000B;
const BRT_MERGE_CELL: u16 = 0x00B0;
const BRT_BEGIN_MERGE_CELLS: u16 = 0x00B1;
const BRT_END_MERGE_CELLS: u16 = 0x00B2;
const BRT_FMT: u16 = 0x002C;
const BRT_XF: u16 = 0x002F;
const BRT_BEGIN_FMTS: u16 = 0x0267;
const BRT_END_FMTS: u16 = 0x0268;
const BRT_BEGIN_CELL_XFS: u16 = 0x0269;
const BRT_END_CELL_XFS: u16 = 0x026A;

/// A single part larger than this is not a worksheet we can scan cheaply.
const MAX_PART_BYTES: u64 = 32 * 1024 * 1024;
/// A logical Excel limit; anything outside it is corrupt data, not a merge.
const MAX_EXCEL_ROWS: u32 = 1_048_576;
const MAX_EXCEL_COLS: u32 = 16_384;

/// Layout recovered from one worksheet part.
#[derive(Debug, Clone, Default)]
pub(super) struct SheetPart {
    pub(super) row_heights: HashMap<u32, u32>,
    pub(super) column_widths: HashMap<u32, u32>,
    pub(super) hidden_rows: BTreeSet<u32>,
    pub(super) hidden_columns: BTreeSet<u32>,
    pub(super) row_loss: Option<DropReason>,
    pub(super) column_loss: Option<DropReason>,
    pub(super) merges: Vec<MergedCell>,
    /// Number-format id per `(row, col)`, 0-based.
    pub(super) cell_formats: HashMap<(u32, u32), u16>,
}

/// Layout recovered from the whole `.xlsb` package, keyed by sheet name.
#[derive(Debug, Clone, Default)]
pub(super) struct XlsbLayout {
    pub(super) sheets: HashMap<String, SheetPart>,
    formats: HashMap<u16, String>,
    /// Number-format id per cell XF index (`BrtBeginCellXFs` order).
    cell_xf_formats: Vec<u16>,
}

impl XlsbLayout {
    /// The number-format code a cell's style reference resolves to, when it is
    /// not `General`.
    #[must_use]
    pub(super) fn format_code(&self, sheet: &str, row: u32, col: u32) -> Option<String> {
        let part = self.sheets.get(sheet)?;
        let style = *part.cell_formats.get(&(row, col))?;
        let id = *self.cell_xf_formats.get(usize::try_from(style).ok()?)?;
        let code = match self.formats.get(&id) {
            Some(code) => code.clone(),
            None => builtin_format_code(id)?,
        };
        if code.is_empty() || code.eq_ignore_ascii_case("general") {
            return None;
        }
        Some(code)
    }
}

/// Reads a `.xlsb` package. Missing parts degrade to an empty layout: the
/// caller still has values and formulas from `calamine`.
pub(super) fn read(bytes: &[u8], limits: &BinaryLimits) -> Result<XlsbLayout, BinaryImportError> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|error| {
        BinaryImportError::Unreadable {
            format: "xlsb",
            detail: format!("package: {error}"),
        }
    })?;
    let mut layout = XlsbLayout::default();
    read_styles(&mut archive, &mut layout);
    let workbook = open_part(&mut archive, "xl/workbook.bin").unwrap_or_default();
    let rels = open_part(&mut archive, "xl/_rels/workbook.bin.rels").unwrap_or_default();
    for (name, path) in botooxml::xlsb_records::worksheets(&workbook, &rels) {
        let Some(body) = open_part(&mut archive, &path) else {
            continue;
        };
        let part = scan_sheet_body(body.as_slice(), &name, limits)?;
        layout.sheets.insert(name, part);
    }
    Ok(layout)
}

fn open_part<R: Read + Seek>(archive: &mut zip::ZipArchive<R>, path: &str) -> Option<Vec<u8>> {
    let entry = archive.by_name(path).ok()?;
    if entry.size() > MAX_PART_BYTES {
        return None;
    }
    let mut body = Vec::with_capacity(usize::try_from(entry.size()).unwrap_or(0));
    entry.take(MAX_PART_BYTES + 1).read_to_end(&mut body).ok()?;
    if body.len() as u64 > MAX_PART_BYTES {
        return None;
    }
    Some(body)
}

fn read_styles<R: Read + Seek>(archive: &mut zip::ZipArchive<R>, layout: &mut XlsbLayout) {
    let Some(body) = open_part(archive, "xl/styles.bin") else {
        return;
    };
    // `BrtBeginFmts`/`BrtBeginCellXFs` announce a count; the records themselves
    // follow as top-level `BrtFmt`/`BrtXF` records, exactly like every other
    // BIFF12 block. Style XFs live in their own block and are ignored.
    let mut pending_formats = 0usize;
    let mut pending_cell_xfs = 0usize;
    for (kind, payload) in records(&body) {
        match kind {
            BRT_BEGIN_FMTS => pending_formats = record_count(payload),
            BRT_END_FMTS => pending_formats = 0,
            BRT_BEGIN_CELL_XFS => pending_cell_xfs = record_count(payload),
            BRT_END_CELL_XFS => pending_cell_xfs = 0,
            BRT_FMT if pending_formats > 0 => {
                pending_formats -= 1;
                if let Some((id, code)) = fmt_record(payload) {
                    layout.formats.insert(id, code);
                }
            }
            BRT_XF if pending_cell_xfs > 0 => {
                pending_cell_xfs -= 1;
                // BrtXF: parent XF (2), number format (2), font (2), …
                if let Some(id) = read_u16(payload, 2) {
                    layout.cell_xf_formats.push(id);
                }
            }
            _ => {}
        }
    }
}

/// The element count a `BrtBegin*` record announces, bounded to a sane size.
fn record_count(payload: &[u8]) -> usize {
    usize::try_from(read_u32(payload, 0).unwrap_or(0))
        .unwrap_or(0)
        .min(65_536)
}

/// One `BrtFmt`: format id (2) then the code as an `XLWideString`.
fn fmt_record(payload: &[u8]) -> Option<(u16, String)> {
    let id = read_u16(payload, 0)?;
    let (code, _) = wide_string(payload, 2)?;
    Some((id, code))
}

/// Merged ranges and per-cell style references of one worksheet part.
fn scan_sheet_body(
    body: &[u8],
    sheet: &str,
    limits: &BinaryLimits,
) -> Result<SheetPart, BinaryImportError> {
    let mut part = SheetPart::default();
    let mut row = 0u32;
    let mut inside_merges = false;
    let mut remaining = limits.max_cells_per_sheet;
    let mut stream = records(body);
    for (kind, payload) in stream.by_ref() {
        match kind {
            BRT_BEGIN_MERGE_CELLS => inside_merges = true,
            BRT_END_MERGE_CELLS => inside_merges = false,
            BRT_MERGE_CELL => {
                // A merge record is only trusted inside its block, with the
                // exact 16-byte UncheckedRfX body and in-range coordinates.
                if !inside_merges {
                    continue;
                }
                let Some(merge) = merge_cell(payload) else {
                    continue;
                };
                if part.merges.len() >= limits.max_merges_per_sheet {
                    return Err(BinaryImportError::TooManyMerges {
                        sheet: sheet.to_string(),
                        count: part.merges.len() + 1,
                        limit: limits.max_merges_per_sheet,
                    });
                }
                part.merges.push(merge);
            }
            ROW_HEADER | COLUMN_INFO => {
                let (sizes, hidden, loss) = if kind == ROW_HEADER {
                    row = read_u32(payload, 0).unwrap_or(MAX_EXCEL_ROWS);
                    (
                        &mut part.row_heights,
                        &mut part.hidden_rows,
                        &mut part.row_loss,
                    )
                } else {
                    (
                        &mut part.column_widths,
                        &mut part.hidden_columns,
                        &mut part.column_loss,
                    )
                };
                match decode_xlsb_layout(kind, payload, limits.max_rows, &mut remaining) {
                    Ok(span) => {
                        for index in span.first..=span.last {
                            if let Some(size) = span.size {
                                sizes.insert(index, size);
                            } else {
                                sizes.remove(&index);
                            }
                            if span.hidden {
                                hidden.insert(index);
                            } else {
                                hidden.remove(&index);
                            }
                        }
                    }
                    Err(LayoutError::OverLimit) => *loss = Some(DropReason::OverLimit),
                    Err(_) => *loss = Some(DropReason::Malformed),
                }
            }
            BRT_BLANK..=BRT_LAST_CELL => {
                let (Some(col), Some(style)) = (read_u32(payload, 0), read_u32(payload, 4)) else {
                    continue;
                };
                if row >= MAX_EXCEL_ROWS
                    || u64::from(row) >= limits.max_rows
                    || col >= MAX_EXCEL_COLS
                {
                    continue;
                }
                if part.cell_formats.len() >= limits.max_cells_per_sheet {
                    return Err(BinaryImportError::TooManyCells {
                        sheet: sheet.to_string(),
                        retained: part.cell_formats.len(),
                        limit: limits.max_cells_per_sheet,
                    });
                }
                if let Ok(style) = u16::try_from(style) {
                    part.cell_formats.insert((row, col), style);
                }
            }
            _ => {}
        }
    }
    if stream.has_unread_bytes() {
        part.row_loss = Some(DropReason::Malformed);
        part.column_loss = Some(DropReason::Malformed);
    }
    Ok(part)
}

fn merge_cell(payload: &[u8]) -> Option<MergedCell> {
    if payload.len() != 16 {
        return None;
    }
    let start_row = read_u32(payload, 0)?;
    let end_row = read_u32(payload, 4)?;
    let start_col = read_u32(payload, 8)?;
    let end_col = read_u32(payload, 12)?;
    if start_row > end_row
        || start_col > end_col
        || end_row >= MAX_EXCEL_ROWS
        || end_col >= MAX_EXCEL_COLS
    {
        return None;
    }
    Some(MergedCell {
        start_row,
        start_col,
        end_row,
        end_col,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::import_binary::xlsb_records::record;

    fn merge_payload(start_row: u32, end_row: u32, start_col: u32, end_col: u32) -> Vec<u8> {
        let mut payload = Vec::new();
        for value in [start_row, end_row, start_col, end_col] {
            payload.extend_from_slice(&value.to_le_bytes());
        }
        payload
    }

    #[test]
    fn recovers_explicit_dimensions_and_hidden_flags_from_sheet_records(
    ) -> Result<(), BinaryImportError> {
        let mut row = [0u8; 17];
        row[..4].copy_from_slice(&2u32.to_le_bytes());
        row[8..10].copy_from_slice(&600u16.to_le_bytes());
        row[11] = 0x20;
        let mut body = record(ROW_HEADER, &row);
        row[..4].copy_from_slice(&3u32.to_le_bytes());
        row[11] = 0x10;
        body.extend(record(ROW_HEADER, &row));

        let mut columns = [0u8; 18];
        columns[..4].copy_from_slice(&1u32.to_le_bytes());
        columns[4..8].copy_from_slice(&2u32.to_le_bytes());
        columns[8..12].copy_from_slice(&(20u32 * 256).to_le_bytes());
        columns[16] = 0x02;
        body.extend(record(COLUMN_INFO, &columns));
        columns[..4].copy_from_slice(&3u32.to_le_bytes());
        columns[4..8].copy_from_slice(&3u32.to_le_bytes());
        columns[16] = 0x01;
        body.extend(record(COLUMN_INFO, &columns));

        let part = scan_sheet_body(&body, "Data", &BinaryLimits::for_tests())?;
        assert_eq!(part.row_heights, HashMap::from([(2, 30)]));
        assert_eq!(part.column_widths, HashMap::from([(1, 20), (2, 20)]));
        assert_eq!(part.hidden_rows, BTreeSet::from([3]));
        assert_eq!(part.hidden_columns, BTreeSet::from([3]));
        assert_eq!((part.row_loss, part.column_loss), (None, None));
        Ok(())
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
}

#[cfg(test)]
#[path = "xlsb_layout_regression.rs"]
mod regression;
