//! Shape, text and placeholder painting for the offline PDF exporter.

use crate::types::SlideElement;

use super::{
    begin_rotation, parse_pdf_color, pdf_escape, pdf_fill_color, pdf_number, pdf_stroke_color,
};

type Rgb = (f32, f32, f32);

pub(super) struct TextBox<'a> {
    pub text: &'a str,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub font_size: f32,
    pub color: Rgb,
    pub bold: bool,
    pub align: &'a str,
    pub valign: &'a str,
    pub padding: f32,
}

fn is_combining_mark(character: char) -> bool {
    matches!(
        character as u32,
        0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
            | 0xFE20..=0xFE2F
    )
}

fn is_variation_selector(character: char) -> bool {
    matches!(character as u32, 0xFE00..=0xFE0F | 0xE0100..=0xE01EF)
}

fn is_emoji_modifier(character: char) -> bool {
    matches!(character as u32, 0x1F3FB..=0x1F3FF)
}

fn is_regional_indicator(character: char) -> bool {
    matches!(character as u32, 0x1F1E6..=0x1F1FF)
}

/// Split text into user-perceived characters so wrapping never cuts a
/// combining sequence, emoji cluster or flag pair in half (#4186).
fn grapheme_clusters(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        let mut cluster = String::new();
        let first = chars[index];
        cluster.push(first);
        index += 1;
        if is_regional_indicator(first)
            && index < chars.len()
            && is_regional_indicator(chars[index])
        {
            cluster.push(chars[index]);
            index += 1;
        }
        let mut after_zwj = first == '\u{200D}';
        while index < chars.len() {
            let next = chars[index];
            if is_combining_mark(next) || is_variation_selector(next) || is_emoji_modifier(next) {
                cluster.push(next);
                index += 1;
                after_zwj = next == '\u{200D}';
            } else if next == '\u{200D}' {
                cluster.push(next);
                index += 1;
                after_zwj = true;
            } else if after_zwj {
                cluster.push(next);
                index += 1;
                after_zwj = false;
            } else {
                break;
            }
        }
        out.push(cluster);
    }
    out
}

fn is_numeric_token(token: &str) -> bool {
    token.chars().any(|character| character.is_ascii_digit())
}

fn estimate_width(text: &str, size: f32, bold: bool) -> f32 {
    grapheme_clusters(text).len() as f32 * size * if bold { 0.56 } else { 0.52 }
}

fn wrap_lines(text: &str, max_width: f32, size: f32, bold: bool) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        if paragraph.is_empty() {
            lines.push(String::new());
            continue;
        }
        let clusters = grapheme_clusters(paragraph);
        let mut tokens: Vec<(String, bool)> = Vec::new();
        let mut cursor = 0usize;
        while cursor < clusters.len() {
            let is_space = clusters[cursor]
                .chars()
                .all(|character| character == ' ' || character == '\t');
            let start = cursor;
            while cursor < clusters.len() {
                let same = clusters[cursor]
                    .chars()
                    .all(|character| character == ' ' || character == '\t');
                if same != is_space {
                    break;
                }
                cursor += 1;
            }
            tokens.push((clusters[start..cursor].concat(), is_space));
        }
        let mut line = String::new();
        let mut line_width = 0.0_f32;
        for (token, is_space) in tokens {
            let token_width = estimate_width(&token, size, bold);
            if is_space {
                if line.is_empty() {
                    continue;
                }
                line.push_str(&token);
                line_width += token_width;
                continue;
            }
            if !line.is_empty()
                && line_width + token_width > max_width
                && !line.trim_end().is_empty()
            {
                lines.push(line.trim_end().to_string());
                line.clear();
                line_width = 0.0;
            }
            if line.is_empty() && token_width > max_width && !is_numeric_token(&token) {
                let mut piece = String::new();
                let mut piece_width = 0.0_f32;
                for cluster in grapheme_clusters(&token) {
                    let cluster_width = estimate_width(&cluster, size, bold);
                    if !piece.is_empty() && piece_width + cluster_width > max_width {
                        lines.push(std::mem::take(&mut piece));
                        piece_width = 0.0;
                    }
                    piece.push_str(&cluster);
                    piece_width += cluster_width;
                }
                line = piece;
                line_width = piece_width;
            } else {
                line.push_str(&token);
                line_width += token_width;
            }
        }
        lines.push(line.trim_end().to_string());
    }
    lines
}

pub(super) fn draw_text_box(out: &mut String, text: &TextBox<'_>, page_height: f32) {
    if text.text.trim().is_empty() {
        return;
    }
    let size = if text.font_size.is_finite() && text.font_size > 0.0 {
        text.font_size.clamp(4.0, 300.0)
    } else {
        12.0
    };
    let padding = if text.padding.is_finite() {
        text.padding.max(0.0)
    } else {
        0.0
    };
    let max_width = (text.width - padding * 2.0).max(8.0);
    let lines = wrap_lines(text.text, max_width, size, text.bold);
    if lines.is_empty() {
        return;
    }
    let line_height = size * 1.2;
    let total_height = line_height * lines.len() as f32;
    let offset = match text.valign {
        "middle" | "center" => ((text.height - total_height) / 2.0).max(0.0),
        "bottom" | "end" => (text.height - total_height).max(0.0),
        _ => 0.0,
    };
    let font = if text.bold { "F2" } else { "F1" };
    for (index, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let line_width = estimate_width(line, size, text.bold);
        let x = match text.align {
            "center" | "centre" | "middle" => {
                text.x + ((text.width - line_width) / 2.0).max(0.0)
            }
            "right" | "end" => text.x + text.width - line_width - padding,
            _ => text.x + padding,
        }
        .max(text.x + padding);
        let baseline_y = text.y + offset + size * 0.8 + index as f32 * line_height;
        let pdf_y = page_height - baseline_y;
        out.push_str(&format!(
            "BT /{font} {:.1} Tf {} 1 0 0 1 {} {} Tm ({}) Tj ET\n",
            size,
            pdf_fill_color(text.color),
            pdf_number(x),
            pdf_number(pdf_y),
            pdf_escape(line)
        ));
    }
}

fn style_color(value: Option<&str>, fallback: Rgb) -> Rgb {
    value.and_then(parse_pdf_color).unwrap_or(fallback)
}

fn ellipse_path(cx: f32, cy: f32, rx: f32, ry: f32) -> String {
    let k = 0.552_284_75_f32;
    format!(
        "{} {} m {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c h ",
        pdf_number(cx + rx),
        pdf_number(cy),
        pdf_number(cx + rx),
        pdf_number(cy + k * ry),
        pdf_number(cx + k * rx),
        pdf_number(cy + ry),
        pdf_number(cx),
        pdf_number(cy + ry),
        pdf_number(cx - k * rx),
        pdf_number(cy + ry),
        pdf_number(cx - rx),
        pdf_number(cy + k * ry),
        pdf_number(cx - rx),
        pdf_number(cy),
        pdf_number(cx - rx),
        pdf_number(cy - k * ry),
        pdf_number(cx - k * rx),
        pdf_number(cy - ry),
        pdf_number(cx),
        pdf_number(cy - ry),
        pdf_number(cx + k * rx),
        pdf_number(cy - ry),
        pdf_number(cx + rx),
        pdf_number(cy - k * ry),
        pdf_number(cx + rx),
        pdf_number(cy)
    )
}

fn push_curve(path: &mut String, c1: (f32, f32), c2: (f32, f32), end: (f32, f32)) {
    path.push_str(&format!(
        "{} {} {} {} {} {} c ",
        pdf_number(c1.0),
        pdf_number(c1.1),
        pdf_number(c2.0),
        pdf_number(c2.1),
        pdf_number(end.0),
        pdf_number(end.1)
    ));
}

fn rounded_rect_path(x: f32, bottom: f32, width: f32, height: f32, radius: f32) -> String {
    let r = radius.min(width / 2.0).min(height / 2.0).max(0.0);
    if r < 0.01 {
        return format!(
            "{} {} {} {} re ",
            pdf_number(x),
            pdf_number(bottom),
            pdf_number(width),
            pdf_number(height)
        );
    }
    let k = 0.552_284_75 * r;
    let x0 = x;
    let x1 = x + width;
    let y0 = bottom;
    let y1 = bottom + height;
    let mut path = String::new();
    path.push_str(&format!(
        "{} {} m ",
        pdf_number(x0 + r),
        pdf_number(y0)
    ));
    path.push_str(&format!("{} {} l ", pdf_number(x1 - r), pdf_number(y0)));
    push_curve(
        &mut path,
        (x1 - r + k, y0),
        (x1, y0 + r - k),
        (x1, y0 + r),
    );
    path.push_str(&format!("{} {} l ", pdf_number(x1), pdf_number(y1 - r)));
    push_curve(
        &mut path,
        (x1, y1 - r + k),
        (x1 - r + k, y1),
        (x1 - r, y1),
    );
    path.push_str(&format!("{} {} l ", pdf_number(x0 + r), pdf_number(y1)));
    push_curve(
        &mut path,
        (x0 + r - k, y1),
        (x0, y1 - r + k),
        (x0, y1 - r),
    );
    path.push_str(&format!("{} {} l ", pdf_number(x0), pdf_number(y0 + r)));
    push_curve(
        &mut path,
        (x0, y0 + r - k),
        (x0 + r - k, y0),
        (x0 + r, y0),
    );
    path.push_str("h ");
    path
}

pub(super) fn paint_path(
    out: &mut String,
    path: &str,
    fill: Option<Rgb>,
    stroke: Option<Rgb>,
    stroke_width: f32,
) {
    if fill.is_none() && stroke.is_none() {
        return;
    }
    out.push_str("q ");
    if let Some(rgb) = fill {
        out.push_str(&format!("{} ", pdf_fill_color(rgb)));
    }
    if let Some(rgb) = stroke {
        let width = if stroke_width.is_finite() && stroke_width > 0.0 {
            stroke_width.clamp(0.25, 1000.0)
        } else {
            1.0
        };
        out.push_str(&format!(
            "{} {} w ",
            pdf_stroke_color(rgb),
            pdf_number(width)
        ));
    }
    out.push_str(path);
    let paint = match (fill.is_some(), stroke.is_some()) {
        (true, true) => "B",
        (true, false) => "f",
        (false, true) => "S",
        (false, false) => "n",
    };
    out.push_str(&format!(" {paint} Q\n"));
}

fn draw_painted_element(
    out: &mut String,
    element: &SlideElement,
    page_height: f32,
    shape_type: &str,
) {
    let rotated = begin_rotation(out, element, page_height);
    let x = element.x as f32;
    let width = element.width.max(0.0) as f32;
    let height = element.height.max(0.0) as f32;
    let top = page_height - element.y as f32;
    let bottom = page_height - (element.y + element.height) as f32;
    let fill = element.style.fill.as_deref().and_then(parse_pdf_color);
    let stroke = element
        .style
        .stroke
        .as_deref()
        .and_then(parse_pdf_color)
        .or_else(|| {
            if shape_type == "line" {
                element.style.color.as_deref().and_then(parse_pdf_color)
            } else {
                None
            }
        });
    let stroke_width = element.style.stroke_width.unwrap_or(1.0) as f32;
    if shape_type == "line" {
        if let Some(color) = stroke {
            let (end_x, end_y) = (x + width, top - height);
            let path = format!(
                "{} {} m {} {} l ",
                pdf_number(x),
                pdf_number(top),
                pdf_number(end_x),
                pdf_number(end_y)
            );
            paint_path(out, &path, None, Some(color), stroke_width);
        }
    } else if fill.is_some() || stroke.is_some() {
        let radius = element
            .style
            .border_radius
            .filter(|value| value.is_finite() && *value > 0.0)
            .map(|value| value as f32)
            .unwrap_or_else(|| {
                if matches!(shape_type, "rounded" | "roundrect" | "roundRect" | "round") {
                    12.0
                } else {
                    0.0
                }
            });
        let path = match shape_type {
            "circle" | "ellipse" | "oval" => ellipse_path(
                x + width / 2.0,
                bottom + height / 2.0,
                width / 2.0,
                height / 2.0,
            ),
            "triangle" => format!(
                "{} {} m {} {} l {} {} l h ",
                pdf_number(x + width / 2.0),
                pdf_number(top),
                pdf_number(x),
                pdf_number(bottom),
                pdf_number(x + width),
                pdf_number(bottom)
            ),
            "diamond" => format!(
                "{} {} m {} {} l {} {} l {} {} l h ",
                pdf_number(x + width / 2.0),
                pdf_number(top),
                pdf_number(x + width),
                pdf_number(bottom + height / 2.0),
                pdf_number(x + width / 2.0),
                pdf_number(bottom),
                pdf_number(x),
                pdf_number(bottom + height / 2.0)
            ),
            _ => rounded_rect_path(x, bottom, width, height, radius),
        };
        paint_path(out, &path, fill, stroke, stroke_width);
    }
    let text = element.content.text.as_deref().unwrap_or("");
    if !text.trim().is_empty() {
        let color = style_color(element.style.color.as_deref(), (0.0, 0.0, 0.0));
        let boxed = TextBox {
            text,
            x,
            y: element.y as f32,
            width,
            height,
            font_size: element.style.font_size.unwrap_or(18.0) as f32,
            color,
            bold: element
                .style
                .font_weight
                .as_deref()
                .is_some_and(|weight| weight.eq_ignore_ascii_case("bold")),
            align: element.style.text_align.as_deref().unwrap_or("left"),
            valign: element.style.vertical_align.as_deref().unwrap_or("middle"),
            padding: 4.0,
        };
        draw_text_box(out, &boxed, page_height);
    }
    if rotated {
        out.push_str("Q\n");
    }
}

pub(super) fn draw_element_commands(
    out: &mut String,
    element: &SlideElement,
    page_height: f32,
    theme: &crate::types::PresentationTheme,
) {
    match element.element_type.as_str() {
        "shape" => draw_painted_element(
            out,
            element,
            page_height,
            element.content.shape_type.as_deref().unwrap_or("rectangle"),
        ),
        "table" => super::table::draw_table_commands(out, element, page_height, theme),
        "chart" => super::chart::draw_chart_commands(out, element, page_height, theme),
        "unsupported" => draw_painted_element(out, element, page_height, "rounded"),
        _ => draw_painted_element(out, element, page_height, "rectangle"),
    }
}
