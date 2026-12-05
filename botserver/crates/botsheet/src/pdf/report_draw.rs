//! Content-stream rendering of a report page (#3200).
//!
//! One page = title band, the repeated title rows, the body rows of the
//! current band, optional gridlines and the page number. Cell text is produced
//! by the engine's own `display_cell`, so values and number formats match the
//! grid; merged anchors keep their span and covered cells are skipped.

use std::collections::HashMap;

use botsheet_core::engine::formats::display_cell;
use botsheet_core::engine::value::CellValue;
use botsheet_core::types::{CellData, MergedCell, Worksheet};

use super::doc::PdfDoc;
use super::report::{ReportOptions, ReportRange};
use super::report_layout::{Band, Layout};
use super::text::{bold_text_cmd, fit_text, rotated_text_cmd, sized_text_cmd, text_width};

/// Padding between a cell's edge and its text, in points.
const CELL_PAD: f32 = 2.0;
/// Merge spans larger than this are treated as plain cells (hostile import).
const MAX_MERGE_CELLS: u64 = 100_000;

/// Horizontal placement of cell text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Align {
    Left,
    Center,
    Right,
}

/// Merge lookup: covered cells point at their anchor, anchors carry the span.
struct Merges {
    covered: HashMap<(u32, u32), (u32, u32)>,
    spans: HashMap<(u32, u32), MergedCell>,
}

impl Merges {
    fn new(worksheet: &Worksheet) -> Self {
        let mut covered = HashMap::new();
        let mut spans = HashMap::new();
        for merge in worksheet.merged_cells.as_deref().unwrap_or(&[]) {
            if merge.end_row < merge.start_row || merge.end_col < merge.start_col {
                continue;
            }
            let rows = u64::from(merge.end_row - merge.start_row + 1);
            let cols = u64::from(merge.end_col - merge.start_col + 1);
            if rows.saturating_mul(cols) > MAX_MERGE_CELLS {
                continue;
            }
            spans.insert((merge.start_row, merge.start_col), merge.clone());
            for row in merge.start_row..=merge.end_row {
                for col in merge.start_col..=merge.end_col {
                    if (row, col) != (merge.start_row, merge.start_col) {
                        covered.insert((row, col), (merge.start_row, merge.start_col));
                    }
                }
            }
        }
        Self { covered, spans }
    }
}

/// Column positions of one band: the left edge and width of each visible column.
struct Geometry {
    xs: Vec<f32>,
    widths: Vec<f32>,
}

impl Geometry {
    fn new(layout: &Layout, band: Band) -> Self {
        let mut xs = Vec::new();
        let mut widths = Vec::new();
        let mut x = layout.margins.left;
        let last = band.end.min(layout.col_widths.len().saturating_sub(1));
        if band.start <= last {
            for width in &layout.col_widths[band.start..=last] {
                xs.push(x);
                widths.push(*width);
                x += *width;
            }
        }
        Self { xs, widths }
    }

    fn left(&self) -> f32 {
        self.xs.first().copied().unwrap_or(0.0)
    }

    fn right(&self) -> f32 {
        match (self.xs.last(), self.widths.last()) {
            (Some(x), Some(width)) => x + width,
            _ => self.left(),
        }
    }
}

/// Everything a page needs, resolved once per page band.
struct Painter<'a> {
    layout: &'a Layout,
    worksheet: &'a Worksheet,
    merges: &'a Merges,
    geo: Geometry,
}

/// Renders every page of the report and returns the finished PDF bytes.
pub(super) fn render(
    worksheet: &Worksheet,
    range: ReportRange,
    options: &ReportOptions,
) -> Result<Vec<u8>, String> {
    let layout = Layout::new(worksheet, range, options);
    let merges = Merges::new(worksheet);
    let total = layout.page_total();
    let mut doc = PdfDoc::new();
    let mut page_no = 0usize;
    for col_band in &layout.col_bands {
        for row_band in &layout.row_bands {
            page_no += 1;
            let painter = Painter {
                layout: &layout,
                worksheet,
                merges: &merges,
                geo: Geometry::new(&layout, *col_band),
            };
            let content = painter.page(*col_band, *row_band, page_no, total, range);
            doc.add_page(layout.page_w, layout.page_h, content.as_bytes())?;
        }
    }
    Ok(doc.finish())
}

impl Painter<'_> {
    fn page(
        &self,
        col_band: Band,
        row_band: Band,
        page_no: usize,
        total: usize,
        range: ReportRange,
    ) -> String {
        let layout = self.layout;
        let font = layout.font_size;
        let mut stream = String::from("q\n");

        // Title band: the report title on the left, the printed range on the right.
        let title_size = font * 1.15;
        let label = range.to_a1();
        let label_width = text_width(&label, font);
        let title_width = (self.geo.right() - layout.margins.left - label_width - 12.0).max(20.0);
        let title = fit_text(&layout.title, title_size, title_width);
        let baseline = layout.page_h - layout.margins.top - title_size;
        stream.push_str(&bold_text_cmd(
            layout.margins.left,
            baseline,
            title_size,
            &title,
        ));
        stream.push_str(&sized_text_cmd(
            self.geo.right() - label_width,
            baseline,
            font,
            &label,
        ));

        let rule_y = baseline - 5.0;
        stream.push_str(&rule(layout.margins.left, self.geo.right(), rule_y));
        let mut cursor = rule_y - 4.0;

        if !layout.repeat_rows.is_empty() {
            let block = self.draw_rows(col_band, &layout.repeat_rows, cursor);
            if layout.gridlines {
                draw_grid(&mut stream, &self.geo, cursor, &block.heights);
            }
            stream.push_str(&block.text);
            cursor = block.cursor;
            stream.push_str(&rule(layout.margins.left, self.geo.right(), cursor - 1.0));
            cursor -= 4.0;
        }

        let body = body_slice(layout, row_band);
        let block = self.draw_rows(col_band, body, cursor);
        if layout.gridlines {
            draw_grid(&mut stream, &self.geo, cursor, &block.heights);
        }
        stream.push_str(&block.text);

        if layout.page_numbers {
            let label = format!("Page {page_no} of {total}");
            let width = text_width(&label, font);
            let center = (layout.margins.left + self.geo.right()) / 2.0;
            stream.push_str(&sized_text_cmd(
                center - width / 2.0,
                layout.margins.bottom - font,
                font,
                &label,
            ));
        }

        stream.push_str("Q\n");
        stream.push_str(&self.watermark());
        stream
    }

    /// Text for a block of rows, plus the row heights for gridlines.
    fn draw_rows(&self, col_band: Band, rows: &[u32], mut cursor: f32) -> RowBlock {
        let layout = self.layout;
        let font = layout.font_size;
        let mut text = String::new();
        let mut heights = Vec::with_capacity(rows.len());
        let last_col = col_band.end.min(layout.cols.len().saturating_sub(1));
        for row in rows {
            let height = layout
                .row_heights
                .get(row)
                .copied()
                .unwrap_or(font * 2.0);
            heights.push(height);
            let baseline = cursor - height + (height - font) * 0.5 + font * 0.25;
            for index in col_band.start..=last_col {
                let Some(col) = layout.cols.get(index).copied() else {
                    continue;
                };
                if self.merges.covered.contains_key(&(*row, col)) {
                    continue;
                }
                let Some(cell) = lookup(self.worksheet, *row, col) else {
                    continue;
                };
                let value = display_text(cell);
                if value.trim().is_empty() {
                    continue;
                }
                let mut span_end = index;
                if let Some(merge) = self.merges.spans.get(&(*row, col)) {
                    while span_end < last_col {
                        match layout.cols.get(span_end + 1) {
                            Some(next) if *next <= merge.end_col => span_end += 1,
                            _ => break,
                        }
                    }
                }
                let width = layout.span_width(index, span_end);
                let x = self.geo.xs.get(index).copied().unwrap_or(layout.margins.left);
                let avail = (width - 2.0 * CELL_PAD).max(4.0);
                let clipped = fit_text(&value, font, avail);
                let text_start = match align_of(cell) {
                    Align::Left => x + CELL_PAD,
                    Align::Right => x + width - CELL_PAD - text_width(&clipped, font),
                    Align::Center => x + (width - text_width(&clipped, font)) / 2.0,
                };
                text.push_str(&sized_text_cmd(text_start, baseline, font, &clipped));
            }
            cursor -= height;
        }
        RowBlock {
            text,
            heights,
            cursor,
        }
    }

    /// The classification watermark stamped on every page, matching the
    /// workbook export (#3198).
    fn watermark(&self) -> String {
        let Some(text) = self.layout.watermark.as_deref() else {
            return String::new();
        };
        let text = text.trim();
        if text.is_empty() {
            return String::new();
        }
        let size = (self.layout.font_size * 4.0).clamp(24.0, 54.0);
        format!(
            "q\n0.72 0.72 0.72 rg\nBT\n/F1 {size:.1} Tf\n{}ET\nQ\n",
            rotated_text_cmd(self.layout.page_w * 0.16, self.layout.page_h * 0.28, text)
        )
    }
}

/// Text drawn for a block of rows, with the heights gridlines need.
struct RowBlock {
    text: String,
    heights: Vec<f32>,
    cursor: f32,
}

/// The body rows covered by one band.
fn body_slice(layout: &Layout, band: Band) -> &[u32] {
    let end = band.end.min(layout.body_rows.len().saturating_sub(1));
    if layout.body_rows.is_empty() || band.start > end {
        return &[];
    }
    &layout.body_rows[band.start..=end]
}

/// Gridlines for one block: the outer box, column separators and row rules.
fn draw_grid(stream: &mut String, geo: &Geometry, top: f32, heights: &[f32]) {
    if heights.is_empty() || geo.xs.is_empty() {
        return;
    }
    let bottom: f32 = top - heights.iter().sum::<f32>();
    let left = geo.left();
    let right = geo.right();
    stream.push_str(&line(left, bottom, right, bottom));
    stream.push_str(&line(left, top, right, top));
    for (x, width) in geo.xs.iter().zip(geo.widths.iter()) {
        stream.push_str(&line(*x, bottom, *x, top));
        stream.push_str(&line(x + width, bottom, x + width, top));
    }
    let mut y = top;
    for height in heights {
        y -= height;
        stream.push_str(&line(left, y, right, y));
    }
}

/// A stroked horizontal rule in light grey.
fn rule(left: f32, right: f32, y: f32) -> String {
    format!("q\n0.75 w\n0.6 0.6 0.6 RG\n{left:.1} {y:.1} m {right:.1} {y:.1} l S\nQ\n")
}

fn line(x1: f32, y1: f32, x2: f32, y2: f32) -> String {
    format!("q\n0.4 w\n0.82 0.82 0.82 RG\n{x1:.1} {y1:.1} m {x2:.1} {y2:.1} l S\nQ\n")
}

fn lookup<'a>(worksheet: &'a Worksheet, row: u32, col: u32) -> Option<&'a CellData> {
    worksheet.data.get(&format!("{row},{col}"))
}

/// Cell text with engine parity: a typed value is rendered through the engine's
/// formatter, a legacy string value is parsed and formatted the same way.
fn display_text(cell: &CellData) -> String {
    let format = cell.format.as_deref();
    let meaningful = format.is_some_and(|code| {
        let code = code.trim();
        !code.is_empty() && !code.eq_ignore_ascii_case("general")
    });
    match (cell.typed.as_ref(), meaningful) {
        (Some(typed), _) => display_cell(typed, format),
        (None, true) => match cell.value.as_deref() {
            Some(raw) => display_cell(&CellValue::parse(raw), format),
            None => String::new(),
        },
        (None, false) => cell.value.clone().unwrap_or_default(),
    }
}

/// Alignment from the cell style, else the spreadsheet default (numbers right).
fn align_of(cell: &CellData) -> Align {
    match cell
        .style
        .as_ref()
        .and_then(|style| style.text_align.as_deref())
        .map(str::trim)
    {
        Some(align) if align.eq_ignore_ascii_case("right") => Align::Right,
        Some(align) if align.eq_ignore_ascii_case("center") => Align::Center,
        Some(align) if align.eq_ignore_ascii_case("left") => Align::Left,
        _ => match cell.typed.as_ref() {
            Some(typed) if typed.as_number().is_some() => Align::Right,
            Some(_) => Align::Left,
            None => match cell.value.as_deref().map(CellValue::parse) {
                Some(CellValue::Number(_)) => Align::Right,
                _ => Align::Left,
            },
        },
    }
}
