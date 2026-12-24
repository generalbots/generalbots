//! Deterministic hand-authored fixtures shared by native and WASM tests.

use crate::display_list::*;
use crate::text::TextDirection;
use crate::units::ScaleMetadata;

/// Fixed-point logical coordinate scale: one CSS pixel is 1000 units.
pub const NORMALIZED_UNITS_PER_CSS_PX: f64 = 1_000.0;

/// Magic prefix for the bounded native/WASM display-list parity payload.
pub const DISPLAY_LIST_PARITY_MAGIC: [u8; 8] = *b"GBDLP001";
/// Bound for the serialized parity output buffer (same order as bridge).
pub const MAX_DISPLAY_LIST_MESSAGE_BYTES: usize = 1 << 20;

/// Builds a hand-authored scene with every display-list record kind.
pub fn hand_authored_scene() -> RenderOutput {
    let scale = Some(ScaleMetadata::unity());
    let mut list = DisplayList::empty();
    list.pages.push(Page {
        id: PageId(1),
        bounds_css_px: Rect::new(0.0, 0.0, 800.0, 600.0),
        scale,
    });
    list.viewports.push(Viewport {
        page: PageId(1),
        origin_css_px: Point { x_css_px: 0.0, y_css_px: 0.0 },
        size_css_px: Size { width_css_px: 800.0, height_css_px: 600.0 },
        zoom: 1.0,
        scale,
    });
    list.transforms.push(TransformRecord {
        id: 10,
        transform: Transform::translate(12.0, 24.0),
    });
    list.clips.push(Clip {
        id: 11,
        rect_css_px: Rect::new(0.0, 0.0, 800.0, 600.0),
        radius_css_px: 0.0,
    });
    list.text_runs.push(TextRun {
        id: 1,
        text: "Portable".to_string(),
        font_family: "Helvetica".to_string(),
        font_size_css_px: 16.0,
        direction: TextDirection::Ltr,
        glyphs: vec![
            Glyph {
                glyph_index: 1,
                cluster_byte_offset: 0,
                advance_css_px: 9.0,
                x_offset_css_px: 0.0,
                y_offset_css_px: 0.0,
            },
            Glyph {
                glyph_index: 2,
                cluster_byte_offset: 1,
                advance_css_px: 8.0,
                x_offset_css_px: 0.0,
                y_offset_css_px: 0.0,
            },
        ],
        bounds_css_px: Rect::new(12.0, 24.0, 120.0, 20.0),
        baseline_css_px: 40.0,
        transform_id: Some(10),
        clip_id: Some(11),
    });
    list.paths.push(Path {
        id: 2,
        commands: vec![
            PathCommand::MoveTo(Point { x_css_px: 12.0, y_css_px: 60.0 }),
            PathCommand::LineTo(Point { x_css_px: 100.0, y_css_px: 60.0 }),
        ],
        fill: None,
        stroke: Some(Stroke {
            color: Color { r: 0, g: 0, b: 0, a: 255 },
            width_css_px: 1.0,
        }),
        bounds_css_px: Rect::new(12.0, 60.0, 88.0, 1.0),
        transform_id: None,
        clip_id: None,
    });
    list.images.push(Image {
        id: 3,
        bounds_css_px: Rect::new(12.0, 80.0, 160.0, 90.0),
        image_id: "fixture-image".to_string(),
        crop: Some(ImageCrop {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
        }),
        alt: "fixture".to_string(),
        transform_id: None,
        clip_id: None,
    });
    if let Ok(hit) = HitRect::expand(1, Rect::new(12.0, 24.0, 120.0, 20.0), 4.0) {
        list.hit_rects.push(hit);
    }
    list.accessibility.push(Accessibility {
        node: 1,
        role: "text-run".to_string(),
        label: "Portable".to_string(),
        description: Some("hand-authored fixture".to_string()),
        hidden: false,
    });
    list.diagnostics.push(RenderDiagnostic {
        code: "fixture".to_string(),
        message: "hand-authored deterministic scene".to_string(),
        approximate: false,
    });
    RenderOutput {
        display_list: list,
        source_revision: 1,
        approximations: Vec::new(),
    }
}

/// Rounds to integer thousandths of a CSS pixel, rejecting non-finite or
/// overflowing coordinates. This is a test/normalization helper only, never
/// an authored dimension conversion.
pub fn fixed_css_milli(value: f64) -> Result<i64, DisplayListError> {
    if !value.is_finite() {
        return Err(DisplayListError::NonFinite("normalized coordinate"));
    }
    let scaled = value * NORMALIZED_UNITS_PER_CSS_PX;
    if !scaled.is_finite() || scaled.abs() > 9.0e15 {
        return Err(DisplayListError::Overflow("normalized coordinate"));
    }
    Ok(scaled.round() as i64)
}

fn push_rect(out: &mut Vec<i64>, rect: Rect) -> Result<(), DisplayListError> {
    out.push(fixed_css_milli(rect.x_css_px)?);
    out.push(fixed_css_milli(rect.y_css_px)?);
    out.push(fixed_css_milli(rect.width_css_px)?);
    out.push(fixed_css_milli(rect.height_css_px)?);
    Ok(())
}

fn push_point(out: &mut Vec<i64>, point: Point) -> Result<(), DisplayListError> {
    out.push(fixed_css_milli(point.x_css_px)?);
    out.push(fixed_css_milli(point.y_css_px)?);
    Ok(())
}

/// Normalizes every logical coordinate of a scene to fixed thousandths.
pub fn normalize_scene(output: &RenderOutput) -> Result<Vec<i64>, DisplayListError> {
    output.validate()?;
    let mut out = Vec::new();
    let list = &output.display_list;
    for page in &list.pages {
        out.push(i64::from(page.id.0));
        push_rect(&mut out, page.bounds_css_px)?;
    }
    for viewport in &list.viewports {
        out.push(i64::from(viewport.page.0));
        push_point(&mut out, viewport.origin_css_px)?;
        out.push(fixed_css_milli(viewport.size_css_px.width_css_px)?);
        out.push(fixed_css_milli(viewport.size_css_px.height_css_px)?);
        out.push(fixed_css_milli(viewport.zoom)?);
    }
    for record in &list.transforms {
        out.push(record.id as i64);
        for value in [
            record.transform.a,
            record.transform.b,
            record.transform.c,
            record.transform.d,
            record.transform.e_css_px,
            record.transform.f_css_px,
        ] {
            out.push(fixed_css_milli(value)?);
        }
    }
    for clip in &list.clips {
        out.push(clip.id as i64);
        push_rect(&mut out, clip.rect_css_px)?;
        out.push(fixed_css_milli(clip.radius_css_px)?);
    }
    for run in &list.text_runs {
        out.push(run.id as i64);
        push_rect(&mut out, run.bounds_css_px)?;
        out.push(fixed_css_milli(run.font_size_css_px)?);
        out.push(fixed_css_milli(run.baseline_css_px)?);
        for glyph in &run.glyphs {
            out.push(i64::from(glyph.glyph_index));
            out.push(i64::from(glyph.cluster_byte_offset));
            out.push(fixed_css_milli(glyph.advance_css_px)?);
        }
    }
    for path in &list.paths {
        out.push(path.id as i64);
        push_rect(&mut out, path.bounds_css_px)?;
    }
    for image in &list.images {
        out.push(image.id as i64);
        push_rect(&mut out, image.bounds_css_px)?;
    }
    for hit in &list.hit_rects {
        out.push(hit.node as i64);
        push_rect(&mut out, hit.authored_bounds_css_px)?;
        push_rect(&mut out, hit.hit_bounds_css_px)?;
        out.push(fixed_css_milli(hit.expanded_css_px)?);
    }
    Ok(out)
}

fn digest_normalized(normalized: &[i64]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for value in normalized {
        for byte in value.to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    hash
}

/// Stable FNV-1a 64-bit digest over normalized coordinates.
pub fn scene_digest(output: &RenderOutput) -> Result<u64, DisplayListError> {
    let normalized = normalize_scene(output)?;
    Ok(digest_normalized(&normalized))
}

/// Serializes the shared hand-authored fixture parity payload:
/// magic + digest (u64 LE) + coordinate count (u32 LE) + i64 LE coordinates.
/// The same bytes are produced by native tests and the target-gated WASM
/// `gb_display_list_digest` output buffer.
pub fn display_list_parity_payload() -> Result<Vec<u8>, DisplayListError> {
    let normalized = normalize_scene(&hand_authored_scene())?;
    let digest = digest_normalized(&normalized);
    let count = u32::try_from(normalized.len())
        .map_err(|_| DisplayListError::Overflow("display list coordinate count"))?;
    let capacity = 8usize
        .checked_add(8)
        .and_then(|size| size.checked_add(4))
        .and_then(|size| normalized.len().checked_mul(8).and_then(|items| size.checked_add(items)))
        .ok_or(DisplayListError::Overflow("display list payload"))?;
    if capacity > MAX_DISPLAY_LIST_MESSAGE_BYTES {
        return Err(DisplayListError::Overflow("display list payload"));
    }
    let mut payload = Vec::with_capacity(capacity);
    payload.extend_from_slice(&DISPLAY_LIST_PARITY_MAGIC);
    payload.extend_from_slice(&digest.to_le_bytes());
    payload.extend_from_slice(&count.to_le_bytes());
    for value in normalized {
        payload.extend_from_slice(&value.to_le_bytes());
    }
    Ok(payload)
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod tests;
