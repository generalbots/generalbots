//! BIFF8 (`.xls`) layout scanner.
//!
//! `calamine` exposes values and formulas of a legacy `.xls`, but not the
//! workbook styling (`FONT`/`XF`/`FORMAT`/`PALETTE`), merged ranges, column
//! widths, row heights, panes or sheet protection. This scanner reads the
//! `Workbook` stream of the OLE container once, in record order, and collects
//! exactly those tables so the importer can fill the worksheet model instead of
//! discarding the layout (#3194).
//!
//! Memory is bounded: the stream is read whole only after its length is checked
//! against the import budget, and per-sheet cell/merge maps stop at the same
//! cell cap the OOXML path enforces.

use super::biff8_fields::{boundsheet, font, format_record, palette, read_u16, xf};
use super::biff8_style::StyleTable;
use super::{BinaryImportError, BinaryLimits};
use botsheet_core::types::{MergedCell, SheetProtection};
use std::collections::HashMap;
use std::io::Read;

const REC_BOF: u16 = 0x0809;
const REC_EOF: u16 = 0x000A;
const REC_BOUNDSHEET: u16 = 0x0085;
const REC_FILEPASS: u16 = 0x002F;
const REC_PROTECT: u16 = 0x0012;
const REC_PASSWORD: u16 = 0x0013;
const REC_FONT: u16 = 0x0031;
const REC_FORMAT: u16 = 0x041E;
const REC_XF: u16 = 0x00E0;
const REC_PALETTE: u16 = 0x0092;
const REC_ROW: u16 = 0x0208;
const REC_COLINFO: u16 = 0x007D;
const REC_MERGEDCELLS: u16 = 0x00E5;
const REC_PANE: u16 = 0x0041;
const REC_WINDOW2: u16 = 0x023E;
const REC_BLANK: u16 = 0x0201;
const REC_MULBLANK: u16 = 0x00BE;
const REC_MULRK: u16 = 0x00BD;
/// Cell records whose payload starts with `row, col, xf`.
const CELL_RECORDS: [u16; 7] = [0x0203, 0x0204, 0x00FD, 0x0205, 0x0006, 0x027E, REC_BLANK];

/// BOF substream types (MS-XLS 2.4.21).
const BOF_WORKBOOK_GLOBALS: u16 = 0x0005;
const BOF_CHART: u16 = 0x0020;

/// Sheet-level layout recovered from a worksheet substream.
#[derive(Debug, Clone, Default)]
pub(super) struct SheetLayout {
    pub(super) merges: Vec<MergedCell>,
    pub(super) column_widths: HashMap<u32, u32>,
    pub(super) row_heights: HashMap<u32, u32>,
    pub(super) hidden_rows: Vec<u32>,
    pub(super) hidden_columns: Vec<u32>,
    pub(super) frozen_rows: Option<u32>,
    pub(super) frozen_cols: Option<u32>,
    pub(super) sheet_state: Option<String>,
    pub(super) protection: Option<SheetProtection>,
    /// XF index per `(row, col)`, 0-based, for every cell record that carries
    /// one (including blank cells, which only hold formatting).
    pub(super) cell_xfs: HashMap<(u32, u32), u16>,
}

impl SheetLayout {
    /// A sheet name for a typed limit error, so a refusal names the sheet the
    /// caller has to split.
    pub(super) fn limit_error(
        index: usize,
        names: &[RawSheet],
        build: impl FnOnce(String) -> BinaryImportError,
    ) -> BinaryImportError {
        let name = names
            .get(index)
            .map(|sheet| sheet.name.clone())
            .unwrap_or_default();
        build(name)
    }
}

/// Everything the workbook globals hold.
#[derive(Debug, Clone, Default)]
pub(super) struct Biff8Workbook {
    pub(super) sheets: HashMap<String, SheetLayout>,
    pub(super) styles: StyleTable,
    /// Number of chart substreams seen (the model cannot hold a chart subtree).
    pub(super) charts: usize,
}

/// Reads a BIFF8 `.xls` file.
pub(super) fn read(
    bytes: &[u8],
    limits: &BinaryLimits,
) -> Result<Biff8Workbook, BinaryImportError> {
    let unreadable = |detail: String| BinaryImportError::Unreadable {
        format: "xls",
        detail,
    };
    let mut file = cfb::CompoundFile::open(std::io::Cursor::new(bytes))
        .map_err(|error| unreadable(format!("compound file: {error}")))?;
    let stream_len = {
        let stream = file
            .open_stream("Workbook")
            .map_err(|error| unreadable(format!("workbook stream: {error}")))?;
        stream.len()
    };
    if stream_len > limits.max_stream_bytes {
        return Err(BinaryImportError::StreamTooLarge {
            stream: stream_len,
            limit: limits.max_stream_bytes,
        });
    }
    let capacity = usize::try_from(stream_len.min(limits.max_stream_bytes)).unwrap_or(0);
    let mut data = Vec::with_capacity(capacity);
    {
        let stream = file
            .open_stream("Workbook")
            .map_err(|error| unreadable(format!("workbook stream: {error}")))?;
        stream
            .take(limits.max_stream_bytes)
            .read_to_end(&mut data)
            .map_err(|error| unreadable(format!("workbook stream read: {error}")))?;
    }
    scan(&data, limits)
}

/// A sheet header as it appears in BOUNDSHEET, paired with its substream.
pub(super) struct RawSheet {
    pub(super) name: String,
    pub(super) start: usize,
    pub(super) state: u8,
}

pub(super) struct Scanner<'a> {
    pub(super) limits: &'a BinaryLimits,
    pub(super) styles: StyleTable,
    pub(super) sheets: Vec<RawSheet>,
    pub(super) layouts: Vec<SheetLayout>,
    pub(super) current: Option<usize>,
    pub(super) in_globals: bool,
    pub(super) charts: usize,
    pub(super) encrypted: bool,
    pub(super) max_row: u64,
    pub(super) frozen: bool,
}

pub(super) fn scan(
    bytes: &[u8],
    limits: &BinaryLimits,
) -> Result<Biff8Workbook, BinaryImportError> {
    let mut scanner = Scanner {
        limits,
        styles: StyleTable::default(),
        sheets: Vec::new(),
        layouts: Vec::new(),
        current: None,
        in_globals: true,
        charts: 0,
        encrypted: false,
        max_row: 0,
        frozen: false,
    };
    let mut position = 0usize;
    while position.saturating_add(4) <= bytes.len() {
        let id = read_u16(bytes, position).unwrap_or(REC_EOF);
        let size = usize::from(read_u16(bytes, position + 2).unwrap_or(0));
        let start = position;
        let body_start = position + 4;
        let Some(body_end) = body_start.checked_add(size) else {
            break;
        };
        if body_end > bytes.len() {
            // Truncated record: stop instead of reading past the buffer.
            break;
        }
        scanner.record(id, &bytes[body_start..body_end], start)?;
        position = body_end;
    }
    if scanner.encrypted {
        return Err(BinaryImportError::Unreadable {
            format: "xls",
            detail: "workbook is password protected".to_string(),
        });
    }
    if scanner.max_row > scanner.limits.max_rows {
        return Err(BinaryImportError::TooManyRows {
            rows: scanner.max_row,
            limit: scanner.limits.max_rows,
        });
    }

    let mut sheets = HashMap::new();
    for (index, raw) in scanner.sheets.iter().enumerate() {
        let Some(mut layout) = scanner.layouts.get(index).cloned() else {
            continue;
        };
        layout.sheet_state = match raw.state {
            1 => Some("hidden".to_string()),
            2 => Some("veryHidden".to_string()),
            _ => None,
        };
        sheets.insert(raw.name.clone(), layout);
    }
    Ok(Biff8Workbook {
        sheets,
        styles: scanner.styles,
        charts: scanner.charts,
    })
}

impl Scanner<'_> {
    fn record(&mut self, id: u16, payload: &[u8], start: usize) -> Result<(), BinaryImportError> {
        match id {
            REC_BOF => {
                let kind = read_u16(payload, 2).unwrap_or(BOF_WORKBOOK_GLOBALS);
                match kind {
                    BOF_WORKBOOK_GLOBALS => {
                        self.in_globals = true;
                        self.current = None;
                    }
                    BOF_CHART => self.charts += 1,
                    _ => {
                        self.in_globals = false;
                        self.current = self.sheets.iter().position(|sheet| sheet.start == start);
                        self.frozen = false;
                    }
                }
            }
            REC_EOF => {
                self.current = None;
                self.in_globals = false;
            }
            REC_FILEPASS if self.in_globals => self.encrypted = true,
            REC_BOUNDSHEET if self.in_globals => {
                let entry = match boundsheet(payload) {
                    Some(entry) => entry,
                    None => return Ok(()),
                };
                self.sheets.push(RawSheet {
                    name: entry.name,
                    start: entry.start,
                    state: entry.state,
                });
                self.layouts.push(SheetLayout::default());
            }
            REC_FONT if self.in_globals => {
                if let Some(font) = font(payload) {
                    self.styles.push_font(font);
                }
            }
            REC_FORMAT if self.in_globals => {
                if let Some((id, code)) = format_record(payload) {
                    self.styles.push_format(id, code);
                }
            }
            REC_XF if self.in_globals => self.styles.push_xf(xf(payload)),
            REC_PALETTE if self.in_globals => {
                self.styles.set_palette(palette(payload));
            }
            REC_ROW => {
                self.row(payload)?;
            }
            REC_COLINFO => self.colinfo(payload),
            REC_MERGEDCELLS => self.merged(payload)?,
            REC_PANE => {
                let columns = u32::from(read_u16(payload, 0).unwrap_or(0));
                let rows = u32::from(read_u16(payload, 2).unwrap_or(0));
                let layout = match self.current.and_then(|index| self.layouts.get_mut(index)) {
                    Some(layout) => layout,
                    None => return Ok(()),
                };
                // Without the WINDOW2 freeze flag the values are split sizes in
                // twips, which the model has no field for.
                if self.frozen {
                    layout.frozen_cols = (columns > 0).then_some(columns);
                    layout.frozen_rows = (rows > 0).then_some(rows);
                }
            }
            REC_WINDOW2 => self.frozen = read_u16(payload, 0).unwrap_or(0) & 0x0008 != 0,
            REC_PROTECT => {
                if read_u16(payload, 0).unwrap_or(0) == 1 {
                    let layout = match self.current.and_then(|slot| self.layouts.get_mut(slot)) {
                        Some(layout) => layout,
                        None => return Ok(()),
                    };
                    layout
                        .protection
                        .get_or_insert_with(SheetProtection::default)
                        .protected = true;
                }
            }
            REC_PASSWORD => {
                let hash = read_u16(payload, 0);
                let layout = match self.current.and_then(|slot| self.layouts.get_mut(slot)) {
                    Some(layout) => layout,
                    None => return Ok(()),
                };
                let protection = layout
                    .protection
                    .get_or_insert_with(SheetProtection::default);
                if let Some(hash) = hash {
                    protection.password_hash = Some(format!("{hash:04X}"));
                }
            }
            _ => {
                if CELL_RECORDS.contains(&id) {
                    self.cell(payload)?;
                } else if id == REC_MULRK {
                    self.mul_rk(payload)?;
                } else if id == REC_MULBLANK {
                    self.mul_blank(payload)?;
                }
            }
        }
        Ok(())
    }
}
