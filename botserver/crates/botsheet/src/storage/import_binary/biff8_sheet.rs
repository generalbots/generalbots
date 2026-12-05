//! Per-sheet BIFF8 records: cells, rows, columns, merges and panes.
//!
//! Split from [`super::biff8`] so each file stays small; the handler set is one
//! `impl Scanner` block that the main record dispatch calls into.

use super::biff8::{Scanner, SheetLayout};
use super::biff8_fields::{read_u16, read_u32};
use super::biff8_style::{DEFAULT_COLUMN_WIDTH, DEFAULT_ROW_HEIGHT_TWIPS};
use super::BinaryImportError;
use botsheet_core::types::MergedCell;

impl Scanner<'_> {
    /// Records the XF of one cell record (`row, col, xf` prefix).
    pub(super) fn cell_xf(&mut self, row: u32, col: u32, xf: u16) -> Result<(), BinaryImportError> {
        self.max_row = self.max_row.max(u64::from(row) + 1);
        let limit = self.limits.max_cells_per_sheet;
        let Some(index) = self.current else {
            return Ok(());
        };
        let layout = match self.layouts.get_mut(index) {
            Some(layout) => layout,
            None => return Ok(()),
        };
        if layout.cell_xfs.len() >= limit && !layout.cell_xfs.contains_key(&(row, col)) {
            let retained = layout.cell_xfs.len();
            return Err(SheetLayout::limit_error(index, &self.sheets, |sheet| {
                BinaryImportError::TooManyCells {
                    sheet,
                    retained,
                    limit,
                }
            }));
        }
        layout.cell_xfs.insert((row, col), xf);
        Ok(())
    }

    pub(super) fn cell(&mut self, payload: &[u8]) -> Result<(), BinaryImportError> {
        let (Some(row), Some(col), Some(xf)) = (
            read_u16(payload, 0),
            read_u16(payload, 2),
            read_u16(payload, 4),
        ) else {
            return Ok(());
        };
        self.cell_xf(u32::from(row), u32::from(col), xf)
    }

    pub(super) fn mul_rk(&mut self, payload: &[u8]) -> Result<(), BinaryImportError> {
        let (Some(row), Some(first)) = (read_u16(payload, 0), read_u16(payload, 2)) else {
            return Ok(());
        };
        // colLast is the trailing u16; the body between holds (xf, rk) pairs.
        let body_end = payload.len().saturating_sub(2);
        let mut offset = 4usize;
        while offset + 6 <= body_end {
            let xf = read_u16(payload, offset).unwrap_or(0);
            let col = u32::from(first) + ((offset - 4) / 6) as u32;
            self.cell_xf(u32::from(row), col, xf)?;
            offset += 6;
        }
        Ok(())
    }

    pub(super) fn mul_blank(&mut self, payload: &[u8]) -> Result<(), BinaryImportError> {
        let (Some(row), Some(first)) = (read_u16(payload, 0), read_u16(payload, 2)) else {
            return Ok(());
        };
        let body_end = payload.len().saturating_sub(2);
        let mut offset = 4usize;
        while offset + 2 <= body_end {
            let xf = read_u16(payload, offset).unwrap_or(0);
            let col = u32::from(first) + ((offset - 4) / 2) as u32;
            self.cell_xf(u32::from(row), col, xf)?;
            offset += 2;
        }
        Ok(())
    }

    pub(super) fn row(&mut self, payload: &[u8]) -> Result<(), BinaryImportError> {
        let (Some(index), Some(height_and_flags)) = (read_u16(payload, 0), read_u16(payload, 6))
        else {
            return Ok(());
        };
        let options = read_u32(payload, 12).unwrap_or(0);
        let height = height_and_flags & 0x7FFF;
        let hidden = options & 0x0020 != 0;
        self.max_row = self.max_row.max(u64::from(index) + 1);
        let layout = match self.current.and_then(|slot| self.layouts.get_mut(slot)) {
            Some(layout) => layout,
            None => return Ok(()),
        };
        if height != DEFAULT_ROW_HEIGHT_TWIPS {
            layout
                .row_heights
                .insert(u32::from(index), u32::from(height) / 20);
        }
        if hidden {
            layout.hidden_rows.push(u32::from(index));
        }
        Ok(())
    }

    pub(super) fn colinfo(&mut self, payload: &[u8]) {
        let (Some(first), Some(last), Some(width)) = (
            read_u16(payload, 0),
            read_u16(payload, 2),
            read_u16(payload, 4),
        ) else {
            return;
        };
        let options = read_u16(payload, 8).unwrap_or(0);
        let hidden = options & 0x0001 != 0;
        let layout = match self.current.and_then(|slot| self.layouts.get_mut(slot)) {
            Some(layout) => layout,
            None => return,
        };
        // A COLINFO range spans columns; cap the expansion at the sheet's cell
        // cap so a bogus range cannot allocate unbounded memory.
        let count = u32::from(last)
            .saturating_sub(u32::from(first))
            .saturating_add(1);
        if count > 16_384 {
            return;
        }
        for col in u32::from(first)..=u32::from(last) {
            if width != DEFAULT_COLUMN_WIDTH {
                layout.column_widths.insert(col, u32::from(width) / 256);
            }
            if hidden {
                layout.hidden_columns.push(col);
            }
        }
    }

    pub(super) fn merged(&mut self, payload: &[u8]) -> Result<(), BinaryImportError> {
        let count = usize::from(read_u16(payload, 0).unwrap_or(0));
        let limit = self.limits.max_merges_per_sheet;
        let Some(index) = self.current else {
            return Ok(());
        };
        let layout = match self.layouts.get_mut(index) {
            Some(layout) => layout,
            None => return Ok(()),
        };
        let total = layout.merges.len().saturating_add(count);
        if total > limit {
            return Err(SheetLayout::limit_error(index, &self.sheets, |sheet| {
                BinaryImportError::TooManyMerges {
                    sheet,
                    count: total,
                    limit,
                }
            }));
        }
        for slot in 0..count {
            let base = 2 + slot * 8;
            let (Some(start_row), Some(end_row), Some(start_col), Some(end_col)) = (
                read_u16(payload, base),
                read_u16(payload, base + 2),
                read_u16(payload, base + 4),
                read_u16(payload, base + 6),
            ) else {
                break;
            };
            layout.merges.push(MergedCell {
                start_row: u32::from(start_row),
                start_col: u32::from(start_col),
                end_row: u32::from(end_row),
                end_col: u32::from(end_col),
            });
        }
        Ok(())
    }
}
