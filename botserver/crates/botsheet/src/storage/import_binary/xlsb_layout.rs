//! BIFF12 (`.xlsb`) layout scanner.
//!
//! `calamine` reads `.xlsb` cell values and formulas but exposes no layout at
//! all. This scanner walks the BIFF12 record streams the reader ignores —
//! `xl/workbook.bin` (sheet list), `xl/styles.bin` (number formats) and each
//! `xl/worksheets/*.bin` (merged ranges, column widths, row heights, hidden
//! rows/columns and per-cell style reference) — and maps them onto the
//! worksheet model (#3194, #4839).
//!
//! Everything is defensive: a record with an unexpected length, an unknown
//! sheet part or a missing relationship is skipped, never guessed. When the
//! mapping cannot be established the caller keeps values/formulas and reports
//! the layout features as dropped.

use super::biff8_style::{
    builtin_format_code, DEFAULT_COLUMN_WIDTH, DEFAULT_ROW_HEIGHT_TWIPS,
};
use super::xlsb_records::{read_u16, read_u32, records, wide_string};
use super::{BinaryImportError, BinaryLimits};
use botsheet_core::types::MergedCell;
use std::collections::HashMap;
use std::io::{Read, Seek};

const BRT_ROW_HDR: u16 = 0x0000;
const BRT_BLANK: u16 = 0x0001;
const BRT_LAST_CELL: u16 = 0x000B;
const BRT_BUNDLE_SH: u16 = 0x009C;
const BRT_END_BUNDLE_SHS: u16 = 0x0090;
const BRT_MERGE_CELL: u16 = 0x00B0;
const BRT_BEGIN_MERGE_CELLS: u16 = 0x00B1;
const BRT_END_MERGE_CELLS: u16 = 0x00B2;
const BRT_COL_INFO: u16 = 0x003C;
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
/// `BrtRowHdr` grbit bits (MS-XLSB 2.4.756): fCollapsed, fDyZero (hidden),
/// fUnsynced (custom height) and fGhostDirty follow the three outline bits.
const ROW_HIDDEN_FLAG: u8 = 0x10;
/// `BrtColInfo` grbit bit 0 is fHidden.
const COL_HIDDEN_FLAG: u8 = 0x01;

/// Layout recovered from one worksheet part.
#[derive(Debug, Clone, Default)]
pub(super) struct SheetPart {
    pub(super) merges: Vec<MergedCell>,
    /// Number-format id per `(row, col)`, 0-based.
    pub(super) cell_formats: HashMap<(u32, u32), u16>,
    /// Column width in character units per column index, 0-based.
    pub(super) column_widths: HashMap<u32, u32>,
    /// Row height in points per row index, 0-based.
    pub(super) row_heights: HashMap<u32, u32>,
    pub(super) hidden_rows: Vec<u32>,
    pub(super) hidden_columns: Vec<u32>,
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
    let relationships = read_relationships(&mut archive);
    let mut layout = XlsbLayout::default();
    read_styles(&mut archive, &mut layout);
    for (name, path) in read_sheet_list(&mut archive, &relationships) {
        let Some(body) = open_part(&mut archive, &path) else {
            continue;
        };
        let part = scan_sheet_body(body.as_slice(), &name, limits)?;
        layout.sheets.insert(name, part);
    }
    Ok(layout)
}

fn open_part<R: Read + Seek>(archive: &mut zip::ZipArchive<R>, path: &str) -> Option<Vec<u8>> {
    let mut entry = archive.by_name(path).ok()?;
    if entry.size() > MAX_PART_BYTES {
        return None;
    }
    let mut body = Vec::with_capacity(usize::try_from(entry.size()).unwrap_or(0));
    entry.read_to_end(&mut body).ok()?;
    Some(body)
}

/// `Id` → `Target` for the workbook part.
fn read_relationships<R: Read + Seek>(archive: &mut zip::ZipArchive<R>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Some(body) = open_part(archive, "xl/_rels/workbook.bin.rels") else {
        return map;
    };
    let text = String::from_utf8_lossy(&body);
    for chunk in text.split("<Relationship").skip(1) {
        let Some(tag_end) = chunk.find('>') else {
            continue;
        };
        let Some(tag) = chunk.get(..tag_end) else {
            continue;
        };
        if let (Some(id), Some(target)) = (attribute(tag, "Id"), attribute(tag, "Target")) {
            map.insert(id, target);
        }
    }
    map
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)?.checked_add(needle.len())?;
    let rest = tag.get(start..)?;
    let end = rest.find('"')?;
    Some(rest.get(..end)?.to_string())
}

/// Sheet order and part path, from `BrtBundleSh` in `xl/workbook.bin`.
fn read_sheet_list<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    relationships: &HashMap<String, String>,
) -> Vec<(String, String)> {
    let mut sheets = Vec::new();
    let Some(body) = open_part(archive, "xl/workbook.bin") else {
        return sheets;
    };
    for (kind, payload) in records(&body) {
        match kind {
            BRT_END_BUNDLE_SHS => break,
            BRT_BUNDLE_SH => {
                // hsState(4), iTabID(4), relId (XLWideString), name (XLWideString)
                let Some((rel_id, after_rel)) = wide_string(payload, 8) else {
                    continue;
                };
                let Some((name, _)) = wide_string(payload, after_rel) else {
                    continue;
                };
                let Some(target) = relationships.get(&rel_id) else {
                    continue;
                };
                sheets.push((name, normalise_part_path(target)));
            }
            _ => {}
        }
    }
    sheets
}

/// A relationship target is relative to `xl/`; absolute targets start with `/`.
fn normalise_part_path(target: &str) -> String {
    match target.strip_prefix('/') {
        Some(stripped) => stripped.to_string(),
        None => format!("xl/{target}"),
    }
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
    for (kind, payload) in records(body) {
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
            BRT_COL_INFO => apply_col_info(&mut part, payload),
            BRT_ROW_HDR => {
                if let Some(value) = read_u32(payload, 0) {
                    row = value;
                    apply_row_header(&mut part, value, payload);
                }
            }
            BRT_BLANK..=BRT_LAST_CELL => {
                let (Some(col), Some(style)) = (read_u32(payload, 0), read_u32(payload, 4)) else {
                    continue;
                };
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
    Ok(part)
}

/// One `BrtRowHdr`: `rw`(4), `ixfe`(4), `miyRw`(2), reserved(1), grbit(2).
/// The height is stored in twips and the model wants points (twips / 20),
/// matching the BIFF8 scanner and skipping the default row height.
fn apply_row_header(part: &mut SheetPart, row: u32, payload: &[u8]) {
    if row >= MAX_EXCEL_ROWS {
        return;
    }
    if let Some(raw_height) = read_u16(payload, 8) {
        let height = raw_height & 0x7FFF;
        if height != DEFAULT_ROW_HEIGHT_TWIPS {
            part.row_heights.insert(row, u32::from(height) / 20);
        }
    }
    let flags = payload.get(11).copied().unwrap_or(0);
    if flags & ROW_HIDDEN_FLAG != 0 {
        part.hidden_rows.push(row);
    }
}

/// One `BrtColInfo`: `colFirst`(4), `colLast`(4), `coldx`(4), `ixfe`(4),
/// grbit(2). Widths are stored in 1/256 character units; a column range is
/// expanded per column, bounded by the Excel column limit so a bogus range
/// cannot allocate unbounded memory.
fn apply_col_info(part: &mut SheetPart, payload: &[u8]) {
    let (Some(first), Some(last), Some(raw_width), Some(flags)) = (
        read_u32(payload, 0),
        read_u32(payload, 4),
        read_u32(payload, 8),
        payload.get(16).copied(),
    ) else {
        return;
    };
    if first > last || last >= MAX_EXCEL_COLS {
        return;
    }
    let hidden = flags & COL_HIDDEN_FLAG != 0;
    let custom_width = raw_width != u32::from(DEFAULT_COLUMN_WIDTH);
    if !hidden && !custom_width {
        return;
    }
    for col in first..=last {
        if custom_width {
            part.column_widths.insert(col, raw_width / 256);
        }
        if hidden {
            part.hidden_columns.push(col);
        }
    }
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
mod tests;
