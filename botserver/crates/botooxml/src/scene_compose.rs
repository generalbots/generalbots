use super::{
    HitTarget, LayoutSlide, MasterSlide, PlaceholderRef, SceneError, SceneShape, ShapeOrigin,
    ShapeRecord, Slide, SlideScene, TextBox, TextFormat,
};
use crate::display_list::{Rect, Transform};

fn placeholder_matches(base: &Option<PlaceholderRef>, overlay: &Option<PlaceholderRef>) -> bool {
    match (base, overlay) {
        (Some(base), Some(overlay)) => {
            base.kind.eq_ignore_ascii_case(&overlay.kind)
                && (base.idx == overlay.idx || base.idx.is_none() || overlay.idx.is_none())
        }
        _ => false,
    }
}

fn merge_format(base: &TextFormat, overlay: &TextFormat) -> TextFormat {
    TextFormat {
        font_family: overlay.font_family.clone().or_else(|| base.font_family.clone()),
        font_size_css_px: overlay.font_size_css_px.or(base.font_size_css_px),
        bold: overlay.bold || base.bold,
        italic: overlay.italic || base.italic,
        color: overlay.color.or(base.color),
        direction: overlay.direction.or(base.direction),
    }
}

fn apply_overlay(base: &mut SceneShape, record: &ShapeRecord, origin: ShapeOrigin) -> Result<(), SceneError> {
    validate_rect(&record.authored_bounds_css_px, "shape bounds")?;
    check_finite(record.rotation_deg, "shape rotation")?;
    base.name = record.name.clone();
    base.authored_bounds_css_px = record.authored_bounds_css_px;
    if record.rotation_deg != 0.0 {
        base.rotation_deg = record.rotation_deg;
    }
    base.transform = shape_transform(&base.authored_bounds_css_px, base.rotation_deg);
    if record.z_index != 0 {
        base.z_index = record.z_index;
    }
    if record.fill.is_some() {
        base.fill = record.fill;
    }
    if record.crop.is_some() {
        base.crop = record.crop;
    }
    if let Some(text_box) = record.text_box.as_ref() {
        let format = match base.text_box.as_ref() {
            Some(existing) => merge_format(&existing.format, &text_box.format),
            None => text_box.format.clone(),
        };
        base.text_box = Some(TextBox {
            paragraphs: text_box.paragraphs.clone(),
            format,
        });
    }
    base.origin = origin;
    base.unsupported.extend(record.unsupported.iter().cloned());
    Ok(())
}

pub fn compose_slide(
    width_css_px: f64,
    height_css_px: f64,
    master: &MasterSlide,
    layout: &LayoutSlide,
    slide: &Slide,
    hit_expansion_css_px: f64,
) -> Result<SlideScene, SceneError> {
    if !width_css_px.is_finite()
        || !height_css_px.is_finite()
        || width_css_px <= 0.0
        || height_css_px <= 0.0
    {
        return Err(SceneError::InvalidSlideSize);
    }
    check_finite(hit_expansion_css_px, "hit expansion")?;
    if hit_expansion_css_px < 0.0 {
        return Err(SceneError::NonFinite("hit expansion"));
    }
    let mut diagnostics = Vec::new();
    for feature in master
        .unsupported
        .iter()
        .chain(layout.unsupported.iter())
        .chain(slide.unsupported.iter())
    {
        diagnostics.push(feature.clone());
    }
    let mut shapes: Vec<SceneShape> = Vec::new();
    for record in &master.shapes {
        if let Some(placeholder) = &record.placeholder {
            if placeholder.kind.trim().is_empty() {
                return Err(SceneError::EmptyPlaceholder);
            }
        }
        let shape = SceneShape::from_record(record, ShapeOrigin::Master, &master.theme_font_family)?;
        diagnostics.extend(shape.unsupported.iter().cloned());
        shapes.push(shape);
    }
    for (records, origin) in [(&layout.shapes, ShapeOrigin::Layout), (&slide.shapes, ShapeOrigin::Slide)] {
        for record in records {
            if let Some(placeholder) = &record.placeholder {
                if placeholder.kind.trim().is_empty() {
                    return Err(SceneError::EmptyPlaceholder);
                }
            }
            let existing = shapes.iter().position(|shape| {
                placeholder_matches(&shape.placeholder, &record.placeholder) && shape.placeholder.is_some()
            });
            match existing {
                Some(index) if record.placeholder.is_some() => {
                    if let Some(shape) = shapes.get_mut(index) {
                        apply_overlay(shape, record, origin)?;
                        diagnostics.extend(record.unsupported.iter().cloned());
                    }
                }
                _ => {
                    let shape = SceneShape::from_record(record, origin, &master.theme_font_family)?;
                    diagnostics.extend(shape.unsupported.iter().cloned());
                    shapes.push(shape);
                }
            }
        }
    }
    shapes.sort_by_key(|shape| (shape.z_index, origin_rank(shape.origin)));
    for (index, shape) in shapes.iter_mut().enumerate() {
        shape.stacking_order = index;
    }
    let mut hit_targets = Vec::new();
    for shape in &shapes {
        let expanded = Rect::new(
            shape.authored_bounds_css_px.x_css_px - hit_expansion_css_px,
            shape.authored_bounds_css_px.y_css_px - hit_expansion_css_px,
            shape.authored_bounds_css_px.width_css_px + hit_expansion_css_px * 2.0,
            shape.authored_bounds_css_px.height_css_px + hit_expansion_css_px * 2.0,
        );
        hit_targets.push(HitTarget {
            uid: shape.uid,
            authored_bounds_css_px: shape.authored_bounds_css_px,
            hit_bounds_css_px: expanded,
            expanded_css_px: hit_expansion_css_px,
        });
    }
    let scene = SlideScene {
        slide_name: slide.name.clone(),
        width_css_px,
        height_css_px,
        theme_font_family: master.theme_font_family.clone(),
        shapes,
        hit_targets,
        diagnostics,
        static_frame_only: true,
        animation_playback_validated: false,
    };
    scene.validate()?;
    Ok(scene)
}

fn origin_rank(origin: ShapeOrigin) -> u8 {
    match origin {
        ShapeOrigin::Master => 0,
        ShapeOrigin::Layout => 1,
        ShapeOrigin::Slide => 2,
    }
}

pub fn shape_transform(bounds: &Rect, rotation_deg: f64) -> Transform {
    let center_x = bounds.width_css_px / 2.0;
    let center_y = bounds.height_css_px / 2.0;
    let rotate_around_center = Transform::translate(-center_x, -center_y)
        .then(Transform::rotate_radians(rotation_deg.to_radians()))
        .then(Transform::translate(center_x, center_y));
    rotate_around_center.then(Transform::translate(bounds.x_css_px, bounds.y_css_px))
}

pub(super) fn check_finite(value: f64, label: &'static str) -> Result<(), SceneError> {
    if !value.is_finite() {
        return Err(SceneError::NonFinite(label));
    }
    Ok(())
}

pub(super) fn validate_rect(rect: &Rect, label: &'static str) -> Result<(), SceneError> {
    for value in [
        rect.x_css_px,
        rect.y_css_px,
        rect.width_css_px,
        rect.height_css_px,
    ] {
        check_finite(value, label)?;
    }
    if rect.width_css_px < 0.0 || rect.height_css_px < 0.0 {
        return Err(SceneError::NonFinite(label));
    }
    Ok(())
}
