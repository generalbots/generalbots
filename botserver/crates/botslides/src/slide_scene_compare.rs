//! Feeds the Slides scene geometry into the portable compare oracle.

use botooxml::compare::{ApprovedBaseline, ComparisonReport};
use botooxml::compare_office::{
    compare_office_preview, rect_fits_within, semantic_control, semantic_node,
    OfficePreviewMetadata, OfficePreviewOutput,
};
use botooxml::display_list::Rect;

use crate::slide_scene_adapter::PresentationSceneGeometry;

pub fn slide_scene_output(geometry: &PresentationSceneGeometry) -> OfficePreviewOutput {
    let mut nodes = Vec::new();
    for slide in &geometry.slides {
        let prefix = format!("slides:{}", slide.slide_index);
        let mut slide_node = semantic_node(
            format!("{prefix}:slide"),
            "slide",
            slide.slide_name.clone(),
            Rect::new(0.0, 0.0, slide.width_css_px, slide.height_css_px),
            format!(
                "theme={};shapes={};static={};animation-validated={}",
                slide.theme_font_family,
                slide.shapes.len(),
                slide.static_frame_only,
                slide.animation_playback_validated
            ),
        );
        slide_node.effect = Some(format!(
            "theme={};diagnostics={}",
            slide.theme_font_family,
            slide.diagnostics.len()
        ));
        nodes.push(slide_node);

        for shape in &slide.shapes {
            let mut node = semantic_node(
                format!("{prefix}:shape:{}", shape.uid),
                "shape",
                shape.name.clone(),
                Rect::new(
                    shape.authored_bounds_css_px.x_css_px,
                    shape.authored_bounds_css_px.y_css_px,
                    shape.authored_bounds_css_px.width_css_px,
                    shape.authored_bounds_css_px.height_css_px,
                ),
                shape
                    .text
                    .as_ref()
                    .map(|text| text.paragraphs.join("\n"))
                    .unwrap_or_default(),
            );
            node.effect = Some(format!(
                "origin={};placeholder={:?};fill={:?};crop={:?};rotation={};z={};stack={};unsupported={:?}",
                shape.origin,
                shape.placeholder,
                shape.fill,
                shape.crop,
                shape.rotation_deg,
                shape.z_index,
                shape.stacking_order,
                shape.unsupported
            ));
            if let Some(hit) = slide.hit_targets.iter().find(|hit| hit.uid == shape.uid) {
                let slide_bounds = Rect::new(0.0, 0.0, slide.width_css_px, slide.height_css_px);
                let hit_bounds = Rect::new(
                    hit.hit_bounds_css_px.x_css_px,
                    hit.hit_bounds_css_px.y_css_px,
                    hit.hit_bounds_css_px.width_css_px,
                    hit.hit_bounds_css_px.height_css_px,
                );
                node.controls.push(semantic_control(
                    format!("{prefix}:hit:{}", hit.uid),
                    "hit-target",
                    shape.name.clone(),
                    !rect_fits_within(slide_bounds, hit_bounds),
                ));
            }
            nodes.push(node);
        }
        for hit in &slide.hit_targets {
            nodes.push(semantic_node(
                format!("{prefix}:hit:{}", hit.uid),
                "hit-target",
                format!("shape-{}", hit.uid),
                Rect::new(
                    hit.hit_bounds_css_px.x_css_px,
                    hit.hit_bounds_css_px.y_css_px,
                    hit.hit_bounds_css_px.width_css_px,
                    hit.hit_bounds_css_px.height_css_px,
                ),
                format!(
                    "authored={:?};expanded={}",
                    hit.authored_bounds_css_px, hit.expanded_css_px
                ),
            ));
        }
        for (index, diagnostic) in slide.diagnostics.iter().enumerate() {
            nodes.push(semantic_node(
                format!("{prefix}:diagnostic:{index}"),
                "diagnostic",
                diagnostic.kind.clone(),
                Rect::new(0.0, 0.0, 1.0, 1.0),
                format!("{}:{}:{}", diagnostic.kind, diagnostic.source, diagnostic.preserved),
            ));
        }
    }
    OfficePreviewOutput::semantic(nodes).sorted()
}

pub fn compare_slide_scene(
    metadata: &OfficePreviewMetadata,
    geometry: &PresentationSceneGeometry,
    baseline: Option<&ApprovedBaseline>,
) -> ComparisonReport {
    compare_office_preview(metadata, slide_scene_output(geometry), baseline)
}

#[cfg(test)]
#[path = "slide_scene_compare_tests.rs"]
mod tests;
