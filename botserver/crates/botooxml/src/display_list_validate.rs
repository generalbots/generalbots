use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::units::{require_scale, ScaleMetadata, UnitError};

impl DisplayList {
    /// Validates schema version, finite bounded geometry, scale metadata,
    /// references, glyph clusters and hit-target separation.
    pub fn validate(&self) -> Result<(), DisplayListError> {
        if self.version != DISPLAY_LIST_VERSION {
            return Err(DisplayListError::UnsupportedVersion(self.version));
        }
        let mut pages = BTreeSet::new();
        for page in &self.pages {
            if !pages.insert(page.id) {
                return Err(DisplayListError::DuplicatePageId(page.id.0));
            }
            validate_rect(&page.bounds_css_px, "page bounds")?;
            if page.bounds_css_px.width_css_px <= 0.0 || page.bounds_css_px.height_css_px <= 0.0 {
                return Err(DisplayListError::EmptyGeometry("page bounds"));
            }
            validate_scale(page.scale, "page")?;
        }
        for viewport in &self.viewports {
            if !pages.contains(&viewport.page) {
                return Err(DisplayListError::UnknownPage(viewport.page.0));
            }
            check_finite(viewport.origin_css_px.x_css_px, "viewport origin x")?;
            check_finite(viewport.origin_css_px.y_css_px, "viewport origin y")?;
            check_finite(viewport.size_css_px.width_css_px, "viewport width")?;
            check_finite(viewport.size_css_px.height_css_px, "viewport height")?;
            if viewport.size_css_px.width_css_px <= 0.0 || viewport.size_css_px.height_css_px <= 0.0 {
                return Err(DisplayListError::EmptyGeometry("viewport"));
            }
            check_finite(viewport.zoom, "viewport zoom")?;
            if viewport.zoom <= 0.0 {
                return Err(DisplayListError::Negative("viewport zoom"));
            }
            validate_scale(viewport.scale, "viewport")?;
        }
        let mut transform_ids = BTreeSet::new();
        for record in &self.transforms {
            if !transform_ids.insert(record.id) {
                return Err(DisplayListError::DuplicateNodeId(record.id));
            }
            validate_transform(&record.transform)?;
        }
        let mut clip_ids = BTreeSet::new();
        for clip in &self.clips {
            if !clip_ids.insert(clip.id) {
                return Err(DisplayListError::DuplicateNodeId(clip.id));
            }
            validate_rect(&clip.rect_css_px, "clip rect")?;
            if clip.rect_css_px.width_css_px < 0.0 || clip.rect_css_px.height_css_px < 0.0 {
                return Err(DisplayListError::Negative("clip rect"));
            }
            check_finite(clip.radius_css_px, "clip radius")?;
            if clip.radius_css_px < 0.0 {
                return Err(DisplayListError::Negative("clip radius"));
            }
        }
        let mut node_ids = BTreeSet::new();
        let mut authored_bounds: BTreeMap<NodeId, Rect> = BTreeMap::new();
        for run in &self.text_runs {
            register_node(&mut node_ids, run.id)?;
            validate_rect(&run.bounds_css_px, "text run bounds")?;
            check_finite(run.font_size_css_px, "font size")?;
            if run.font_size_css_px <= 0.0 {
                return Err(DisplayListError::EmptyGeometry("font size"));
            }
            check_finite(run.baseline_css_px, "text baseline")?;
            validate_ref(run.transform_id, &transform_ids, "transform")?;
            validate_ref(run.clip_id, &clip_ids, "clip")?;
            for glyph in &run.glyphs {
                check_finite(glyph.advance_css_px, "glyph advance")?;
                check_finite(glyph.x_offset_css_px, "glyph x offset")?;
                check_finite(glyph.y_offset_css_px, "glyph y offset")?;
                if glyph.cluster_byte_offset as usize > run.text.len() {
                    return Err(DisplayListError::InvalidGlyphCluster(glyph.cluster_byte_offset));
                }
            }
            authored_bounds.insert(run.id, run.bounds_css_px);
        }
        for path in &self.paths {
            register_node(&mut node_ids, path.id)?;
            validate_rect(&path.bounds_css_px, "path bounds")?;
            validate_ref(path.transform_id, &transform_ids, "transform")?;
            validate_ref(path.clip_id, &clip_ids, "clip")?;
            if let Some(stroke) = path.stroke {
                check_finite(stroke.width_css_px, "stroke width")?;
                if stroke.width_css_px < 0.0 {
                    return Err(DisplayListError::Negative("stroke width"));
                }
            }
            for command in &path.commands {
                validate_path_command(command)?;
            }
            authored_bounds.insert(path.id, path.bounds_css_px);
        }
        for image in &self.images {
            register_node(&mut node_ids, image.id)?;
            validate_rect(&image.bounds_css_px, "image bounds")?;
            validate_ref(image.transform_id, &transform_ids, "transform")?;
            validate_ref(image.clip_id, &clip_ids, "clip")?;
            if let Some(crop) = image.crop {
                for (label, value) in [
                    ("crop left", crop.left),
                    ("crop top", crop.top),
                    ("crop right", crop.right),
                    ("crop bottom", crop.bottom),
                ] {
                    check_finite(value, label)?;
                    if !(0.0..=1.0).contains(&value) {
                        return Err(DisplayListError::InvalidImageCrop);
                    }
                }
                if crop.left + crop.right > 1.0 || crop.top + crop.bottom > 1.0 {
                    return Err(DisplayListError::InvalidImageCrop);
                }
            }
            authored_bounds.insert(image.id, image.bounds_css_px);
        }
        for hit in &self.hit_rects {
            if !node_ids.contains(&hit.node) {
                return Err(DisplayListError::UnknownReference("hit rect", hit.node));
            }
            validate_rect(&hit.authored_bounds_css_px, "hit authored bounds")?;
            validate_rect(&hit.hit_bounds_css_px, "hit bounds")?;
            check_finite(hit.expanded_css_px, "hit expansion")?;
            if hit.expanded_css_px < 0.0 {
                return Err(DisplayListError::Negative("hit expansion"));
            }
            if let Some(expected) = authored_bounds.get(&hit.node) {
                if *expected != hit.authored_bounds_css_px {
                    return Err(DisplayListError::HitsAuthoredBoundsDiverged(hit.node));
                }
            }
        }
        for record in &self.accessibility {
            if !node_ids.contains(&record.node) {
                return Err(DisplayListError::UnknownReference("accessibility", record.node));
            }
            if record.role.trim().is_empty() {
                return Err(DisplayListError::InvalidAccessibility("role"));
            }
            if !record.hidden && record.label.trim().is_empty() {
                return Err(DisplayListError::InvalidAccessibility("label"));
            }
        }
        for diagnostic in &self.diagnostics {
            if diagnostic.message.trim().is_empty() {
                return Err(DisplayListError::EmptyDiagnostic);
            }
        }
        Ok(())
    }

    /// Returns the authored bounds of a node, independent of any hit target.
    pub fn node_authored_bounds(&self, node: NodeId) -> Option<Rect> {
        for run in &self.text_runs {
            if run.id == node {
                return Some(run.bounds_css_px);
            }
        }
        for path in &self.paths {
            if path.id == node {
                return Some(path.bounds_css_px);
            }
        }
        for image in &self.images {
            if image.id == node {
                return Some(image.bounds_css_px);
            }
        }
        None
    }
}

/// Rendering output kept separate from source edits and original bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderOutput {
    pub display_list: DisplayList,
    /// Revision the render was derived from; rendering never mutates it.
    pub source_revision: u64,
    pub approximations: Vec<RenderDiagnostic>,
}

impl RenderOutput {
    pub fn validate(&self) -> Result<(), DisplayListError> {
        self.display_list.validate()?;
        for diagnostic in &self.approximations {
            if diagnostic.message.trim().is_empty() {
                return Err(DisplayListError::EmptyDiagnostic);
            }
        }
        Ok(())
    }
}

fn register_node(ids: &mut BTreeSet<NodeId>, id: NodeId) -> Result<(), DisplayListError> {
    if !ids.insert(id) {
        return Err(DisplayListError::DuplicateNodeId(id));
    }
    Ok(())
}

fn validate_ref(
    reference: Option<NodeId>,
    known: &BTreeSet<NodeId>,
    kind: &'static str,
) -> Result<(), DisplayListError> {
    if let Some(id) = reference {
        if !known.contains(&id) {
            return Err(DisplayListError::UnknownReference(kind, id));
        }
    }
    Ok(())
}

fn validate_scale(scale: Option<ScaleMetadata>, label: &'static str) -> Result<(), DisplayListError> {
    if let Err(error) = require_scale(scale) {
        return Err(match error {
            UnitError::MissingScale => DisplayListError::MissingScale(label),
            _ => DisplayListError::InvalidScale(label),
        });
    }
    Ok(())
}

pub(super) fn check_finite(value: f64, label: &'static str) -> Result<(), DisplayListError> {
    if !value.is_finite() {
        return Err(DisplayListError::NonFinite(label));
    }
    if value.abs() > MAX_COORD_CSS_PX {
        return Err(DisplayListError::Overflow(label));
    }
    Ok(())
}

fn validate_rect(rect: &Rect, label: &'static str) -> Result<(), DisplayListError> {
    check_finite(rect.x_css_px, label)?;
    check_finite(rect.y_css_px, label)?;
    check_finite(rect.width_css_px, label)?;
    check_finite(rect.height_css_px, label)?;
    if rect.width_css_px < 0.0 || rect.height_css_px < 0.0 {
        return Err(DisplayListError::Negative(label));
    }
    if rect.right().abs() > MAX_COORD_CSS_PX || rect.bottom().abs() > MAX_COORD_CSS_PX {
        return Err(DisplayListError::Overflow(label));
    }
    Ok(())
}

fn validate_transform(transform: &Transform) -> Result<(), DisplayListError> {
    for (label, value) in [
        ("transform a", transform.a),
        ("transform b", transform.b),
        ("transform c", transform.c),
        ("transform d", transform.d),
        ("transform e", transform.e_css_px),
        ("transform f", transform.f_css_px),
    ] {
        check_finite(value, label)?;
    }
    let determinant = transform.a * transform.d - transform.b * transform.c;
    check_finite(determinant, "transform determinant")?;
    Ok(())
}

fn validate_path_command(command: &PathCommand) -> Result<(), DisplayListError> {
    let points: Vec<Point> = match command {
        PathCommand::MoveTo(point) | PathCommand::LineTo(point) => vec![*point],
        PathCommand::QuadTo(first, second) => vec![*first, *second],
        PathCommand::CubicTo(first, second, third) => vec![*first, *second, *third],
        PathCommand::Close => Vec::new(),
    };
    for point in points {
        check_finite(point.x_css_px, "path point x")?;
        check_finite(point.y_css_px, "path point y")?;
    }
    Ok(())
}
