//! PNG raster export (offline, no external renderer).
//!
//! A slide is rasterised straight from the deck model: background, shapes,
//! charts and text. Text uses the 5x7 bitmap font in `font`, and the file is
//! written by `encode`, so the exporter needs no font file, no network fetch
//! and no helper binary — the output opens in any viewer.

mod encode;
mod font;

use crate::types::{Presentation, Slide, SlideElement};
use encode::encode_png;
use font::{glyph, GLYPH_ADVANCE, GLYPH_HEIGHT};

/// Largest side a PNG may have, so a rasterisation cannot exhaust memory.
const MAX_PNG_SIDE: u32 = 8192;

/// Parses `#rrggbb` / `#rgb` into 8-bit channels; anything else is black.
fn parse_color(text: &str) -> [u8; 3] {
    let hex = text.trim().trim_start_matches('#');
    let channel = |index: usize| -> u8 {
        hex.get(index * 2..index * 2 + 2)
            .and_then(|part| u8::from_str_radix(part, 16).ok())
            .unwrap_or(0)
    };
    if hex.len() >= 6 {
        [channel(0), channel(1), channel(2)]
    } else if hex.len() == 3 {
        let widen = |index: usize| -> u8 {
            let digit = hex.as_bytes()[index];
            let value = (digit as char).to_digit(16).unwrap_or(0) as u8;
            value * 17
        };
        [widen(0), widen(1), widen(2)]
    } else {
        [0, 0, 0]
    }
}

/// A tiny RGBA canvas: one flat buffer, one rect fill, one glyph blit.
struct Canvas {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl Canvas {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![255; width * height * 3],
        }
    }

    fn fill(&mut self, x: f64, y: f64, width: f64, height: f64, color: [u8; 3]) {
        let x0 = x.max(0.0) as usize;
        let y0 = y.max(0.0) as usize;
        let x1 = ((x + width) as usize).min(self.width);
        let y1 = ((y + height) as usize).min(self.height);
        for row in y0..y1 {
            for column in x0..x1 {
                let start = (row * self.width + column) * 3;
                self.pixels[start..start + 3].copy_from_slice(&color);
            }
        }
    }

    fn stroke(&mut self, x: f64, y: f64, width: f64, height: f64, color: [u8; 3], thickness: f64) {
        let t = thickness.max(1.0);
        self.fill(x, y, width, t, color);
        self.fill(x, y + height - t, width, t, color);
        self.fill(x, y, t, height, color);
        self.fill(x + width - t, y, t, height, color);
    }

    fn text(&mut self, text: &str, x: f64, y: f64, size: f64, color: [u8; 3]) {
        let scale = (size / 12.0).max(1.0);
        // Wrapping at the canvas width keeps a long line readable instead of
        // painting it past the right edge.
        let limit = self.max_chars(size).max(8);
        let mut cursor_x = x;
        let mut cursor_y = y;
        let mut column = 0;
        for ch in text.chars() {
            if ch == '\n' || column >= limit {
                cursor_x = x;
                cursor_y += GLYPH_HEIGHT as f64 * scale * 1.4;
                column = 0;
                if ch == '\n' {
                    continue;
                }
            }
            let rows = glyph(ch);
            for (row_index, row) in rows.iter().enumerate() {
                for (glyph_column, bit) in row.chars().enumerate() {
                    if bit != '1' {
                        continue;
                    }
                    let px = cursor_x + glyph_column as f64 * scale;
                    let py = cursor_y + row_index as f64 * scale;
                    self.fill(px, py, scale, scale, color);
                }
            }
            cursor_x += GLYPH_ADVANCE as f64 * scale;
            column += 1;
        }
    }

    /// Longest line the canvas can hold at this size, in characters.
    fn max_chars(&self, size: f64) -> usize {
        let scale = (size / 12.0).max(1.0);
        ((self.width as f64 / (GLYPH_ADVANCE as f64 * scale)).max(4.0)) as usize
    }
}

fn draw_element(canvas: &mut Canvas, element: &SlideElement, scale_x: f64, scale_y: f64) {
    let x = element.x * scale_x;
    let y = element.y * scale_y;
    let width = element.width * scale_x;
    let height = element.height * scale_y;
    let text_color = parse_color(element.style.color.as_deref().unwrap_or("#000000"));
    match element.element_type.as_str() {
        "text" => {
            let text = element.content.text.as_deref().unwrap_or("");
            if text.trim().is_empty() {
                return;
            }
            let size = element.style.font_size.unwrap_or(18.0) * scale_y;
            canvas.text(text, x, y, size, text_color);
            if let Some(stroke) = element.style.stroke.as_deref() {
                canvas.stroke(
                    x,
                    y,
                    width,
                    height,
                    parse_color(stroke),
                    element.style.stroke_width.unwrap_or(1.0) * scale_x,
                );
            }
        }
        "shape" => {
            let fill = parse_color(element.style.fill.as_deref().unwrap_or("#cccccc"));
            canvas.fill(x, y, width, height, fill);
            if let Some(stroke) = element.style.stroke.as_deref() {
                canvas.stroke(
                    x,
                    y,
                    width,
                    height,
                    parse_color(stroke),
                    element.style.stroke_width.unwrap_or(1.0) * scale_x,
                );
            }
        }
        "table" => {
            let Some(table) = element.content.table_data.as_ref() else {
                return;
            };
            let rows = table.cells.len().max(1);
            let row_height = (height / rows as f64).max(1.0);
            for (index, row) in table.cells.iter().enumerate() {
                let line = row
                    .iter()
                    .map(|cell| cell.content.as_str())
                    .collect::<Vec<_>>()
                    .join(" | ");
                canvas.text(
                    &line,
                    x,
                    y + index as f64 * row_height,
                    12.0 * scale_y,
                    text_color,
                );
            }
        }
        "chart" => {
            let Some(chart) = element.content.chart_data.as_ref() else {
                return;
            };
            let title = element.content.text.as_deref().unwrap_or("");
            canvas.text(title, x, y, 16.0 * scale_y, text_color);
            if chart.datasets.is_empty() {
                return;
            }
            let maximum = chart
                .datasets
                .iter()
                .flat_map(|dataset| dataset.data.iter())
                .fold(1.0_f64, |highest, value| highest.max(value.abs()));
            let plot_top = y + 30.0 * scale_y;
            let plot_height = (height - 40.0 * scale_y).max(10.0);
            let columns = chart
                .labels
                .len()
                .max(
                    chart
                        .datasets
                        .iter()
                        .map(|dataset| dataset.data.len())
                        .max()
                        .unwrap_or(0),
                )
                .max(1) as f64;
            let column_width = (width / columns).max(1.0);
            let series_count = chart.datasets.len().max(1) as f64;
            let bar_width = (column_width * 0.7) / series_count;
            for index in 0..columns as usize {
                let bar_x = x + index as f64 * column_width;
                for (series_index, dataset) in chart.datasets.iter().enumerate() {
                    let value = dataset.data.get(index).copied().unwrap_or(0.0);
                    let bar_height = ((value / maximum) * plot_height).max(1.0);
                    canvas.fill(
                        bar_x + column_width * 0.15 + series_index as f64 * bar_width,
                        plot_top + plot_height - bar_height,
                        bar_width,
                        bar_height,
                        parse_color(&dataset.color),
                    );
                }
                let label = chart
                    .labels
                    .get(index)
                    .cloned()
                    .unwrap_or_else(Default::default);
                canvas.text(
                    &label,
                    bar_x,
                    plot_top + plot_height + 4.0 * scale_y,
                    10.0 * scale_y,
                    text_color,
                );
            }
        }
        _ => {}
    }
}

/// Rasterises a slide to an RGB PNG.
///
/// The canvas is the slide's own page scaled to `width`; the height follows the
/// page's aspect ratio, so a deck slide stays 16:9 and a poster comes out tall
/// instead of squashed (#3095).
pub fn export_slide_to_png(slide: &Slide, width: u32) -> Result<Vec<u8>, String> {
    let page = crate::layouts::page_for_slide(slide);
    export_slide_to_png_on_page(slide, width, page)
}

fn export_slide_to_png_on_page(
    slide: &Slide,
    width: u32,
    page: crate::layouts::SlidePage,
) -> Result<Vec<u8>, String> {
    if width == 0 || width > MAX_PNG_SIDE {
        return Err(format!(
            "PNG width must be between 1 and {MAX_PNG_SIDE}, got {width}"
        ));
    }
    let mut output_width = width;
    let mut height = (page.height * f64::from(width) / page.width)
        .round()
        .max(1.0) as u32;
    // A tall sheet at a wide size could ask for a canvas past the limit; shrink
    // both sides to keep the page's ratio inside the bound.
    if height > MAX_PNG_SIDE {
        height = MAX_PNG_SIDE;
        output_width = (f64::from(height) * page.width / page.height)
            .round()
            .max(1.0) as u32;
    }
    let scale = f64::from(output_width) / page.width;
    let mut canvas = Canvas::new(output_width as usize, height as usize);
    let background = parse_color(slide.background.color.as_deref().unwrap_or("#ffffff"));
    canvas.fill(
        0.0,
        0.0,
        f64::from(output_width),
        f64::from(height),
        background,
    );

    for element in &slide.elements {
        draw_element(&mut canvas, element, scale, scale);
    }
    if let Some(media) = &slide.media {
        for item in media {
            if item.media_type != "image" {
                continue;
            }
            // An external picture cannot be fetched offline: the frame is drawn
            // so the layout still reads correctly in the export.
            let fill = parse_color("#e2e8f0");
            let x = item.x * scale;
            let y = item.y * scale;
            canvas.fill(x, y, item.width * scale, item.height * scale, fill);
        }
    }
    Ok(encode_png(&canvas))
}

/// Rasterises one slide by index, so a poster can be exported on its own.
pub fn export_slide_index_to_png(
    presentation: &Presentation,
    slide_index: usize,
    width: u32,
) -> Result<Vec<u8>, String> {
    let slide = presentation
        .slides
        .get(slide_index)
        .ok_or_else(|| "Slide not found".to_string())?;
    let page = crate::layouts::page_for_slide_in(presentation, slide);
    export_slide_to_png_on_page(slide, width, page)
}

/// Exports every slide as its own PNG, in deck order.
pub fn export_deck_to_png(presentation: &Presentation, width: u32) -> Result<Vec<Vec<u8>>, String> {
    let mut pages = Vec::with_capacity(presentation.slides.len());
    for slide in &presentation.slides {
        let page = crate::layouts::page_for_slide_in(presentation, slide);
        pages.push(export_slide_to_png_on_page(slide, width, page)?);
    }
    Ok(pages)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
