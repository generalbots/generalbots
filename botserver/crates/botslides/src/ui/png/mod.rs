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
            let Some(first) = chart.datasets.first() else {
                return;
            };
            let maximum = first
                .data
                .iter()
                .fold(1.0_f64, |highest, value| highest.max(value.abs()));
            let plot_top = y + 30.0 * scale_y;
            let plot_height = (height - 40.0 * scale_y).max(10.0);
            let columns = first.data.len().max(1) as f64;
            let column_width = (width / columns).max(1.0);
            for (index, value) in first.data.iter().enumerate() {
                let bar_height = ((value / maximum) * plot_height).max(1.0);
                let bar_x = x + index as f64 * column_width;
                canvas.fill(
                    bar_x + column_width * 0.15,
                    plot_top + plot_height - bar_height,
                    column_width * 0.7,
                    bar_height,
                    parse_color(&first.color),
                );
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
mod tests {
    use super::*;
    use crate::utils::create_default_theme;

    fn text_element(text: &str, x: f64, y: f64, size: f64) -> SlideElement {
        crate::types::SlideElement {
            id: "t1".to_string(),
            element_type: "text".to_string(),
            x,
            y,
            width: 400.0,
            height: 60.0,
            rotation: 0.0,
            content: crate::types::ElementContent {
                alt: None,
                text: Some(text.to_string()),
                html: None,
                src: None,
                crop: None,
                shape_type: None,
                chart_data: None,
                table_data: None,
            },
            style: crate::types::ElementStyle {
                fill: None,
                stroke: None,
                stroke_width: None,
                opacity: None,
                shadow: None,
                font_family: None,
                font_size: Some(size),
                font_weight: None,
                font_style: None,
                text_align: None,
                vertical_align: None,
                color: Some("#101820".to_string()),
                line_height: None,
                border_radius: None,
            },
            animations: vec![],
            z_index: 1,
            locked: false,
        }
    }

    #[test]
    fn the_png_starts_with_the_png_signature_and_ends_with_iend() {
        let theme = create_default_theme();
        let slide = crate::utils::create_content_slide(&theme);
        let png = export_slide_to_png(&slide, 640).expect("png");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        // The file ends with the IEND chunk's CRC, so look for the chunk type.
        assert!(
            png.windows(4).any(|window| window == b"IEND"),
            "the file carries the IEND chunk"
        );
    }

    #[test]
    fn the_height_follows_the_sixteen_by_nine_ratio() {
        let theme = create_default_theme();
        let slide = crate::utils::create_content_slide(&theme);
        let png = export_slide_to_png(&slide, 960).expect("png");
        // IHDR carries width and height as big-endian u32 at bytes 16..24.
        let width = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
        let height = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
        assert_eq!(width, 960);
        assert_eq!(height, 540);
    }

    #[test]
    fn a_zero_width_is_refused() {
        let theme = create_default_theme();
        let slide = crate::utils::create_content_slide(&theme);
        assert!(export_slide_to_png(&slide, 0).is_err());
    }

    #[test]
    fn every_letter_of_the_alphabet_has_a_glyph() {
        for ch in 'A'..='Z' {
            assert!(glyph(ch).iter().any(|row| row.contains('1')), "{ch}");
        }
        for ch in '0'..='9' {
            assert!(glyph(ch).iter().any(|row| row.contains('1')), "{ch}");
        }
    }

    #[test]
    fn an_unknown_character_is_a_blank_glyph() {
        assert!(!glyph('\u{2603}').iter().any(|row| row.contains('1')));
    }

    #[test]
    fn a_chart_slide_rasterises_its_bars() {
        let theme = create_default_theme();
        let chart = crate::layouts::placeholder_chart();
        let slide = crate::layouts::create_chart_slide(&theme, &chart);
        let png = export_slide_to_png(&slide, 960).expect("png");
        assert!(png.len() > 1000, "the bars add pixels: {}", png.len());
    }

    #[test]
    fn text_is_rasterised_into_the_canvas() {
        let mut slide = crate::utils::create_blank_slide(&create_default_theme());
        slide.elements.push(text_element("HELLO", 20.0, 20.0, 24.0));
        let png = export_slide_to_png(&slide, 320).expect("png");
        assert!(png.len() > 500);
    }

    #[test]
    fn the_deck_export_yields_one_png_per_slide() {
        let presentation = crate::types::Presentation {
            id: "p".to_string(),
            name: "p".to_string(),
            owner_id: "o".to_string(),
            slides: vec![
                crate::utils::create_title_slide(&create_default_theme()),
                crate::utils::create_content_slide(&create_default_theme()),
            ],
            theme: create_default_theme(),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            source_bucket: None,
            source_path: None,
            slide_size: None,
            classification: None,
        };
        let pages = export_deck_to_png(&presentation, 320).expect("pages");
        assert_eq!(pages.len(), 2);
        for page in pages {
            assert_eq!(&page[..8], b"\x89PNG\r\n\x1a\n");
        }
    }

    #[test]
    fn a_poster_rasterises_on_a_tall_print_page() {
        let theme = create_default_theme();
        let slide = crate::layouts::create_poster_slide(&theme);
        let png = export_slide_to_png(&slide, 640).expect("png");
        let width = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
        let height = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
        assert_eq!(width, 640);
        assert!(
            height > width,
            "the poster page is portrait: {width}x{height}"
        );
        let ratio = f64::from(height) / f64::from(width);
        assert!(
            (ratio - crate::layouts::A_SERIES_RATIO).abs() < 0.01,
            "the poster keeps the print ratio, got {ratio}"
        );
    }
}
