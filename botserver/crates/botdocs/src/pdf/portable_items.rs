//! Item and geometry conversion helpers for the Docs PDF display-list adapter.

use super::PdfDisplayListError;
use crate::pdf::model::{Line, PlacedImage, Rule, Segment};
use crate::pdf::text::measure;
use botooxml::display_list::{
    Accessibility, Color, DisplayList, Glyph, Image as DisplayImage, NodeId, PageId,
    Path as DisplayPath, PathCommand, Point, Rect, Stroke, TextRun,
};
use botooxml::text::TextDirection;
use botooxml::units::{points_to_css_px, CSS_PX_PER_POINT};

const RULE_STROKE_COLOR: Color = Color {
    r: 128,
    g: 128,
    b: 128,
    a: 255,
};

pub(super) fn page_id(index: usize) -> Result<PageId, PdfDisplayListError> {
    let ordinal = index.checked_add(1).ok_or(PdfDisplayListError::TooManyPages)?;
    let raw = u32::try_from(ordinal).map_err(|_| PdfDisplayListError::TooManyPages)?;
    Ok(PageId(raw))
}

fn next_node_id(next_id: &mut NodeId) -> Result<NodeId, PdfDisplayListError> {
    let id = *next_id;
    *next_id = id.checked_add(1).ok_or(PdfDisplayListError::TooManyNodes)?;
    Ok(id)
}

pub(super) fn to_f64(value: f32, label: &'static str) -> Result<f64, PdfDisplayListError> {
    let converted = f64::from(value);
    if converted.is_finite() {
        Ok(converted)
    } else {
        Err(PdfDisplayListError::InvalidGeometry(label))
    }
}

fn signed_points_to_css_px(value_pt: f64, label: &'static str) -> Result<f64, PdfDisplayListError> {
    if !value_pt.is_finite() {
        return Err(PdfDisplayListError::InvalidGeometry(label));
    }
    let converted = value_pt * CSS_PX_PER_POINT;
    if converted.is_finite() {
        Ok(converted)
    } else {
        Err(PdfDisplayListError::InvalidGeometry(label))
    }
}

pub(super) fn length_points_to_css_px(
    value_pt: f64,
    label: &'static str,
) -> Result<f64, PdfDisplayListError> {
    if !value_pt.is_finite() || value_pt < 0.0 {
        return Err(PdfDisplayListError::InvalidGeometry(label));
    }
    Ok(points_to_css_px(value_pt)?)
}

fn font_family_for(segment: &Segment) -> &'static str {
    if segment.mono {
        "Courier"
    } else if segment.bold {
        "Helvetica-Bold"
    } else if segment.italic {
        "Helvetica-Oblique"
    } else {
        "Helvetica"
    }
}

fn line_role(line: &Line) -> String {
    line.tag
        .as_ref()
        .map(|tag| tag.name())
        .unwrap_or_else(|| "P".to_string())
}

fn segment_measure_pt(segment: &Segment, size_pt: f32) -> f64 {
    f64::from(measure(
        &segment.text,
        size_pt,
        segment.bold,
        segment.mono,
    ))
}

fn build_glyphs(
    text: &str,
    size_pt: f32,
    bold: bool,
    mono: bool,
    width_scale: f64,
) -> Result<Vec<Glyph>, PdfDisplayListError> {
    let mut glyphs = Vec::new();
    for (byte_offset, ch) in text.char_indices() {
        let mut buffer = [0u8; 4];
        let encoded = ch.encode_utf8(&mut buffer);
        let advance_pt = f64::from(measure(encoded, size_pt, bold, mono)) * width_scale;
        let advance_css_px = length_points_to_css_px(advance_pt, "glyph advance")?;
        let cluster_byte_offset = u32::try_from(byte_offset)
            .map_err(|_| PdfDisplayListError::InvalidGeometry("glyph cluster offset"))?;
        glyphs.push(Glyph {
            glyph_index: 0,
            cluster_byte_offset,
            advance_css_px,
            x_offset_css_px: 0.0,
            y_offset_css_px: 0.0,
        });
    }
    Ok(glyphs)
}

fn push_text_run(
    list: &mut DisplayList,
    next_id: &mut NodeId,
    line: &Line,
    text: &str,
    font_family: &str,
    font_size_css_px: f64,
    bounds: Rect,
    baseline_css_px: f64,
    glyphs: Vec<Glyph>,
) -> Result<(), PdfDisplayListError> {
    let id = next_node_id(next_id)?;
    let hidden = text.trim().is_empty();
    list.text_runs.push(TextRun {
        id,
        text: text.to_string(),
        font_family: font_family.to_string(),
        font_size_css_px,
        direction: TextDirection::Ltr,
        glyphs,
        bounds_css_px: bounds,
        baseline_css_px,
        transform_id: None,
        clip_id: None,
    });
    list.accessibility.push(Accessibility {
        node: id,
        role: line_role(line),
        label: text.to_string(),
        description: line.link.as_ref().map(|target| format!("link:#{target}")),
        hidden,
    });
    Ok(())
}

pub(super) fn add_line(
    list: &mut DisplayList,
    next_id: &mut NodeId,
    page_height_pt: f64,
    line: &Line,
    has_glyphs: &mut bool,
) -> Result<(), PdfDisplayListError> {
    let x_pt = to_f64(line.x, "line x")?;
    let y_pt = to_f64(line.y, "line y")?;
    let size_pt = to_f64(line.size, "line size")?;
    if size_pt <= 0.0 {
        return Err(PdfDisplayListError::InvalidGeometry("line size"));
    }
    let width_pt = to_f64(line.width, "line width")?;
    if width_pt < 0.0 {
        return Err(PdfDisplayListError::InvalidGeometry("line width"));
    }
    let font_size_css_px = length_points_to_css_px(size_pt, "line size")?;
    let baseline_css_px = signed_points_to_css_px(page_height_pt - y_pt, "line baseline")?;
    let top_css_px = baseline_css_px - font_size_css_px;

    if line.segments.is_empty() {
        let width_css_px = length_points_to_css_px(width_pt, "line width")?;
        let left_css_px = signed_points_to_css_px(x_pt, "line x")?;
        push_text_run(
            list,
            next_id,
            line,
            "",
            "Helvetica",
            font_size_css_px,
            Rect::new(left_css_px, top_css_px, width_css_px, font_size_css_px),
            baseline_css_px,
            Vec::new(),
        )?;
        return Ok(());
    }

    let measures: Vec<f64> = line
        .segments
        .iter()
        .map(|segment| segment_measure_pt(segment, line.size))
        .collect();
    let measured_total: f64 = measures.iter().sum();
    let width_scale = if measured_total > 0.0 && width_pt > 0.0 {
        width_pt / measured_total
    } else if measured_total > 0.0 {
        1.0
    } else {
        0.0
    };
    let mut offset_pt = 0.0_f64;
    for (segment, measured_pt) in line.segments.iter().zip(measures) {
        let segment_width_pt = measured_pt * width_scale;
        let left_css_px = signed_points_to_css_px(x_pt + offset_pt, "line x")?;
        let width_css_px = length_points_to_css_px(segment_width_pt, "segment width")?;
        let glyphs = build_glyphs(
            &segment.text,
            line.size,
            segment.bold,
            segment.mono,
            width_scale,
        )?;
        if !glyphs.is_empty() {
            *has_glyphs = true;
        }
        push_text_run(
            list,
            next_id,
            line,
            &segment.text,
            font_family_for(segment),
            font_size_css_px,
            Rect::new(left_css_px, top_css_px, width_css_px, font_size_css_px),
            baseline_css_px,
            glyphs,
        )?;
        offset_pt += segment_width_pt;
    }
    Ok(())
}

pub(super) fn add_image(
    list: &mut DisplayList,
    next_id: &mut NodeId,
    page_id: PageId,
    page_height_pt: f64,
    image_index: usize,
    image: &PlacedImage,
) -> Result<(), PdfDisplayListError> {
    let x_pt = to_f64(image.x, "image x")?;
    let y_pt = to_f64(image.y, "image y")?;
    let width_pt = to_f64(image.width, "image width")?;
    let height_pt = to_f64(image.height, "image height")?;
    let left_css_px = signed_points_to_css_px(x_pt, "image x")?;
    let top_css_px = signed_points_to_css_px(
        page_height_pt - (y_pt + height_pt),
        "image top",
    )?;
    let width_css_px = length_points_to_css_px(width_pt, "image width")?;
    let height_css_px = length_points_to_css_px(height_pt, "image height")?;
    let id = next_node_id(next_id)?;
    let label = if image.alt.trim().is_empty() {
        "[image]".to_string()
    } else {
        image.alt.clone()
    };
    list.images.push(DisplayImage {
        id,
        bounds_css_px: Rect::new(left_css_px, top_css_px, width_css_px, height_css_px),
        image_id: format!("pdf-p{}-img{}", page_id.0, image_index + 1),
        crop: None,
        alt: image.alt.clone(),
        transform_id: None,
        clip_id: None,
    });
    list.accessibility.push(Accessibility {
        node: id,
        role: "Figure".to_string(),
        label,
        description: None,
        hidden: false,
    });
    Ok(())
}

pub(super) fn add_rule(
    list: &mut DisplayList,
    next_id: &mut NodeId,
    page_height_pt: f64,
    rule: &Rule,
) -> Result<(), PdfDisplayListError> {
    let x_pt = to_f64(rule.x, "rule x")?;
    let y_pt = to_f64(rule.y, "rule y")?;
    let width_pt = to_f64(rule.width, "rule width")?;
    let height_pt = to_f64(rule.height, "rule height")?;
    let stroke_pt = to_f64(rule.stroke, "rule stroke width")?;
    let left_css_px = signed_points_to_css_px(x_pt, "rule x")?;
    let top_css_px = signed_points_to_css_px(
        page_height_pt - (y_pt + height_pt),
        "rule top",
    )?;
    let width_css_px = length_points_to_css_px(width_pt, "rule width")?;
    let height_css_px = length_points_to_css_px(height_pt, "rule height")?;
    let stroke_width_css_px = length_points_to_css_px(stroke_pt, "rule stroke width")?;
    let right_css_px = left_css_px + width_css_px;
    let bottom_css_px = top_css_px + height_css_px;
    let id = next_node_id(next_id)?;
    list.paths.push(DisplayPath {
        id,
        commands: vec![
            PathCommand::MoveTo(Point {
                x_css_px: left_css_px,
                y_css_px: top_css_px,
            }),
            PathCommand::LineTo(Point {
                x_css_px: right_css_px,
                y_css_px: top_css_px,
            }),
            PathCommand::LineTo(Point {
                x_css_px: right_css_px,
                y_css_px: bottom_css_px,
            }),
            PathCommand::LineTo(Point {
                x_css_px: left_css_px,
                y_css_px: bottom_css_px,
            }),
            PathCommand::Close,
        ],
        fill: None,
        stroke: Some(Stroke {
            color: RULE_STROKE_COLOR,
            width_css_px: stroke_width_css_px,
        }),
        bounds_css_px: Rect::new(left_css_px, top_css_px, width_css_px, height_css_px),
        transform_id: None,
        clip_id: None,
    });
    list.accessibility.push(Accessibility {
        node: id,
        role: "Rule".to_string(),
        label: String::new(),
        description: None,
        hidden: true,
    });
    Ok(())
}
