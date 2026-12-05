//! Print layout metrics for a worksheet range (#3200).
//!
//! Turns the workbook model into page geometry: column widths (stored in
//! characters) and row heights (stored in points) become a printable grid, and
//! that grid is split into column and row bands that fit the page box. The
//! numbers here are the only place the printer knows about physical sizes, so
//! the renderer stays a pure content-stream writer.

use std::collections::HashMap;

use botsheet_core::types::Worksheet;

use super::report::{ReportOptions, ReportRange, ScaleMode};

/// Points per inch; sheet margins are stored in inches.
const POINTS_PER_INCH: f32 = 72.0;
/// A stored column width is a character count: `chars * 7px + 5px` at 96 dpi.
const COL_CHAR_PX: f32 = 7.0;
const COL_PAD_PX: f32 = 5.0;
const PX_TO_PT: f32 = 72.0 / 96.0;
const DEFAULT_COL_CHARS: f32 = 13.0;
const MIN_COL_CHARS: f32 = 2.0;
const MAX_COL_CHARS: f32 = 120.0;
/// Default row height (points) and the clamp a stored height is held to.
const DEFAULT_ROW_PT: f32 = 18.0;
const MIN_ROW_PT: f32 = 10.0;
const MAX_ROW_PT: f32 = 240.0;
/// Default page margin (0.5in) when the worksheet has no `<pageMargins>`.
const DEFAULT_MARGIN_IN: f32 = 0.5;
/// Band reserved at the top of every page for the report title.
const TITLE_BAND: f32 = 20.0;
/// Band reserved at the bottom for the page number when one is requested.
const FOOTER_BAND: f32 = 18.0;
/// Body font size before the print scale is applied.
const BASE_FONT: f32 = 8.5;
/// Slack when a scaled band fills the page: without it the rounding error of a
/// fit-to-width scale pushes the last column onto a second page.
const BAND_SLACK: f32 = 0.5;

/// Page margins in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Margins {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

impl Margins {
    fn from_worksheet(worksheet: &Worksheet) -> Self {
        let setup = worksheet.print_setup.as_ref();
        let inch = |value: Option<f64>| {
            let inches = value.unwrap_or(f64::from(DEFAULT_MARGIN_IN)) as f32;
            (inches.clamp(0.0, 4.0)) * POINTS_PER_INCH
        };
        Self {
            left: inch(setup.and_then(|s| s.margin_left)),
            right: inch(setup.and_then(|s| s.margin_right)),
            top: inch(setup.and_then(|s| s.margin_top)),
            bottom: inch(setup.and_then(|s| s.margin_bottom)),
        }
    }
}

/// A contiguous run of indices, inclusive on both ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Band {
    pub start: usize,
    pub end: usize,
}

/// Everything the renderer needs to draw the pages of one report.
pub(super) struct Layout {
    pub page_w: f32,
    pub page_h: f32,
    pub margins: Margins,
    /// Visible columns inside the print range, ascending.
    pub cols: Vec<u32>,
    /// Width in points for each entry of [`Layout::cols`], scale applied.
    pub col_widths: Vec<f32>,
    /// Height in points for every row in the range, scale applied.
    pub row_heights: HashMap<u32, f32>,
    /// Rows repeated at the top of every page, ascending.
    pub repeat_rows: Vec<u32>,
    /// Rows that flow through the page bands, ascending (repeats removed).
    pub body_rows: Vec<u32>,
    pub col_bands: Vec<Band>,
    pub row_bands: Vec<Band>,
    pub font_size: f32,
    pub gridlines: bool,
    pub page_numbers: bool,
    pub title: String,
    pub watermark: Option<String>,
}

impl Layout {
    pub(super) fn new(
        worksheet: &Worksheet,
        range: ReportRange,
        options: &ReportOptions,
    ) -> Self {
        let paper = options.paper.size();
        let (page_w, page_h) = if options.landscape {
            (paper.1, paper.0)
        } else {
            paper
        };
        let margins = Margins::from_worksheet(worksheet);

        let hidden_cols = worksheet.hidden_columns.as_deref().unwrap_or(&[]);
        let hidden_rows = worksheet.hidden_rows.as_deref().unwrap_or(&[]);
        let cols: Vec<u32> = (range.first_col..=range.last_col)
            .filter(|col| !hidden_cols.contains(col))
            .collect();
        let rows: Vec<u32> = (range.first_row..=range.last_row)
            .filter(|row| !hidden_rows.contains(row))
            .collect();

        let repeat_span = options.repeat_rows.filter(|(first, last)| {
            *first <= *last && *first >= range.first_row && *last <= range.last_row
        });
        let (repeat_rows, body_rows): (Vec<u32>, Vec<u32>) = match repeat_span {
            Some((first, last)) => rows
                .iter()
                .copied()
                .partition(|row| *row >= first && *row <= last),
            None => (Vec::new(), rows),
        };

        let unscaled: Vec<f32> = cols.iter().map(|c| column_pt(worksheet, *c)).collect();
        let scale = print_scale(&unscaled, page_w, &margins, options);
        let col_widths: Vec<f32> = unscaled.iter().map(|w| w * scale).collect();
        let row_heights: HashMap<u32, f32> = (range.first_row..=range.last_row)
            .map(|row| (row, row_pt(worksheet, row) * scale))
            .collect();

        let available_w = (page_w - margins.left - margins.right).max(40.0);
        let repeat_h: f32 = repeat_rows
            .iter()
            .filter_map(|row| row_heights.get(row))
            .sum();
        let footer = if options.page_numbers { FOOTER_BAND } else { 2.0 };
        let available_h = (page_h - margins.top - margins.bottom - TITLE_BAND - repeat_h - footer)
            .max(DEFAULT_ROW_PT);

        let col_bands = split(&col_widths, available_w);
        let body_sizes: Vec<f32> = body_rows
            .iter()
            .map(|row| row_heights.get(row).copied().unwrap_or(DEFAULT_ROW_PT))
            .collect();
        let row_bands = split(&body_sizes, available_h);

        let font_size = (BASE_FONT * scale).clamp(4.5, 14.0);
        Self {
            page_w,
            page_h,
            margins,
            cols,
            col_widths,
            row_heights,
            repeat_rows,
            body_rows,
            col_bands,
            row_bands,
            font_size,
            gridlines: options.gridlines,
            page_numbers: options.page_numbers,
            title: options
                .title
                .clone()
                .filter(|title| !title.trim().is_empty())
                .unwrap_or_else(|| worksheet.name.clone()),
            watermark: options.watermark.clone(),
        }
    }

    /// Total number of printed pages (column bands x row bands).
    pub(super) fn page_total(&self) -> usize {
        let cols = self.col_bands.len().max(1);
        let rows = self.row_bands.len().max(1);
        cols * rows
    }

    /// Width of a column slice, used to size a merged cell's text box.
    pub(super) fn span_width(&self, from: usize, to: usize) -> f32 {
        let end = to.min(self.col_widths.len().saturating_sub(1));
        if from > end {
            return 0.0;
        }
        self.col_widths[from..=end].iter().sum()
    }
}

/// Column width in points: characters at 96 dpi converted to the 72 dpi page.
fn column_pt(worksheet: &Worksheet, col: u32) -> f32 {
    let chars = worksheet
        .column_widths
        .as_ref()
        .and_then(|widths| widths.get(&col))
        .map(|chars| *chars as f32)
        .unwrap_or(DEFAULT_COL_CHARS)
        .clamp(MIN_COL_CHARS, MAX_COL_CHARS);
    (chars * COL_CHAR_PX + COL_PAD_PX) * PX_TO_PT
}

/// Row height in points (the model stores points, clamped to a printable band).
fn row_pt(worksheet: &Worksheet, row: u32) -> f32 {
    worksheet
        .row_heights
        .as_ref()
        .and_then(|heights| heights.get(&row))
        .map(|points| *points as f32)
        .unwrap_or(DEFAULT_ROW_PT)
        .clamp(MIN_ROW_PT, MAX_ROW_PT)
}

/// Print scale: fit-to-width shrinks the grid until `fit_to_width` page-widths
/// hold every column; percent mode uses the dialog's percentage verbatim.
fn print_scale(widths: &[f32], page_w: f32, margins: &Margins, options: &ReportOptions) -> f32 {
    let available = (page_w - margins.left - margins.right).max(40.0);
    match options.scale {
        ScaleMode::Percent(percent) => (percent as f32 / 100.0).clamp(0.1, 2.0),
        ScaleMode::Fit(fit_to_width) => {
            let total: f32 = widths.iter().sum();
            if fit_to_width == 0 || total <= 0.0 {
                return 1.0;
            }
            let target = available * fit_to_width as f32;
            (target / total).clamp(0.1, 1.0)
        }
    }
}

/// Splits `sizes` into bands whose sum never exceeds `budget`. A single item
/// wider than the budget still gets its own band so nothing is dropped.
fn split(sizes: &[f32], budget: f32) -> Vec<Band> {
    if sizes.is_empty() {
        return vec![Band { start: 0, end: 0 }];
    }
    let mut bands = Vec::new();
    let mut start = 0usize;
    let mut used = 0.0f32;
    for (index, size) in sizes.iter().enumerate() {
        if index > start && used + size > budget + BAND_SLACK {
            bands.push(Band {
                start,
                end: index - 1,
            });
            start = index;
            used = 0.0;
        }
        used += size;
    }
    bands.push(Band {
        start,
        end: sizes.len() - 1,
    });
    bands
}
