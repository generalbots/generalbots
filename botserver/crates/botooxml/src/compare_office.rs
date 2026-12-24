//! Comparison adapters feeding Rust Office previews into the compare oracle.
//!
//! The adapter keeps environment and tolerance metadata explicit, converts
//! portable preview geometry into semantic nodes before any pixel check, and
//! preserves the oracle's `Unverified` classification when a native/browser
//! baseline, tolerance or image baseline is absent.

use crate::compare::{
    compare_fixture, AppKind, ApprovedBaseline, CandidatePreview, ComparisonReport,
    FixtureCase, ImageFrame, RenderEnvironment, RenderTolerance, SemanticControl, SemanticNode,
    ViewportSize,
};
use crate::display_list::{Accessibility, DisplayList, Glyph, NodeId, Rect, RenderOutput, TextRun};

#[derive(Debug, Clone, PartialEq)]
pub struct OfficePreviewMetadata {
    pub app: AppKind,
    pub case_id: String,
    pub environment: RenderEnvironment,
    pub tolerance: Option<RenderTolerance>,
    pub skipped: bool,
}

impl OfficePreviewMetadata {
    /// Builds explicit Rust Office metadata; the caller supplies the fonts,
    /// locale, time zone and viewport rather than hiding them in a fixture.
    pub fn rust_office(
        app: AppKind,
        case_id: impl Into<String>,
        viewport: ViewportSize,
        fonts: Vec<String>,
        locale: &str,
        time_zone: &str,
    ) -> Self {
        Self {
            app,
            case_id: case_id.into(),
            environment: RenderEnvironment {
                fonts,
                locale: locale.to_string(),
                time_zone: time_zone.to_string(),
                scale_css_px: 1.0,
                viewport,
                renderer_version: crate::RENDERER_VERSION.to_string(),
            },
            tolerance: None,
            skipped: false,
        }
    }

    pub fn with_tolerance(mut self, tolerance: RenderTolerance) -> Self {
        self.tolerance = Some(tolerance);
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OfficePreviewOutput {
    pub semantic: Vec<SemanticNode>,
    pub image: Option<ImageFrame>,
}

impl OfficePreviewOutput {
    pub fn semantic(semantic: Vec<SemanticNode>) -> Self {
        Self {
            semantic,
            image: None,
        }
    }

    pub fn with_image(mut self, image: ImageFrame) -> Self {
        self.image = Some(image);
        self
    }

    pub fn sorted(mut self) -> Self {
        self.semantic.sort_by(|left, right| left.uid.cmp(&right.uid));
        self
    }
}

pub fn office_baseline(
    app: AppKind,
    case_id: impl Into<String>,
    environment: RenderEnvironment,
    output: OfficePreviewOutput,
) -> ApprovedBaseline {
    ApprovedBaseline {
        app,
        case_id: case_id.into(),
        environment,
        semantic: output.semantic,
        reference_image: output.image,
    }
}

pub fn compare_office_preview(
    metadata: &OfficePreviewMetadata,
    output: OfficePreviewOutput,
    baseline: Option<&ApprovedBaseline>,
) -> ComparisonReport {
    compare_fixture(&FixtureCase {
        baseline: baseline.cloned(),
        candidate: CandidatePreview {
            app: metadata.app.clone(),
            case_id: metadata.case_id.clone(),
            environment: metadata.environment.clone(),
            semantic: output.semantic,
            image: output.image,
        },
        tolerance: metadata.tolerance.clone(),
        skipped: metadata.skipped,
    })
}

pub fn semantic_node(
    uid: impl Into<String>,
    kind: &str,
    label: impl Into<String>,
    bounds_css_px: Rect,
    text: impl Into<String>,
) -> SemanticNode {
    SemanticNode {
        uid: uid.into(),
        kind: kind.to_string(),
        label: label.into(),
        bounds_css_px,
        text: text.into(),
        glyphs: Vec::new(),
        controls: Vec::new(),
        effect: None,
    }
}

pub fn semantic_control(
    uid: impl Into<String>,
    role: &str,
    label: impl Into<String>,
    clipped: bool,
) -> SemanticControl {
    SemanticControl {
        uid: uid.into(),
        role: role.to_string(),
        label: label.into(),
        clipped,
    }
}

/// True when `inner` lies inside `outer`, allowing only floating rounding.
pub fn rect_fits_within(outer: Rect, inner: Rect) -> bool {
    let epsilon = 1e-6;
    inner.x_css_px >= outer.x_css_px - epsilon
        && inner.y_css_px >= outer.y_css_px - epsilon
        && inner.right() <= outer.right() + epsilon
        && inner.bottom() <= outer.bottom() + epsilon
}

fn node_clip_id(list: &DisplayList, node: NodeId) -> Option<NodeId> {
    if let Some(run) = list.text_runs.iter().find(|run| run.id == node) {
        return run.clip_id;
    }
    if let Some(path) = list.paths.iter().find(|path| path.id == node) {
        return path.clip_id;
    }
    list.images
        .iter()
        .find(|image| image.id == node)
        .and_then(|image| image.clip_id)
}

fn hit_is_clipped(list: &DisplayList, node: NodeId, hit_bounds: Rect) -> bool {
    if let Some(clip_id) = node_clip_id(list, node) {
        match list.clips.iter().find(|clip| clip.id == clip_id) {
            Some(clip) if rect_fits_within(clip.rect_css_px, hit_bounds) => {}
            _ => return true,
        }
    }
    if list.pages.is_empty() {
        return true;
    }
    !list
        .pages
        .iter()
        .any(|page| rect_fits_within(page.bounds_css_px, hit_bounds))
}

/// Converts the Docs portable display list (built from PDF pages) into stable
/// semantic nodes. Accessible role/label and hit targets remain attached.
pub fn docs_display_list_output(output: &RenderOutput) -> OfficePreviewOutput {
    let list = &output.display_list;
    let mut nodes = Vec::new();
    for page in &list.pages {
        let viewport = list
            .viewports
            .iter()
            .find(|viewport| viewport.page == page.id);
        let mut node = semantic_node(
            format!("docs:page:{}", page.id.0),
            "page",
            format!("page-{}", page.id.0),
            page.bounds_css_px,
            String::new(),
        );
        node.effect = viewport.map(|viewport| {
            format!(
                "viewport:{}x{}@{}",
                viewport.size_css_px.width_css_px,
                viewport.size_css_px.height_css_px,
                viewport.zoom
            )
        });
        nodes.push(node);
    }
    for run in &list.text_runs {
        let accessibility = accessibility_for(list, run.id);
        let role = accessibility
            .map(|record| record.role.clone())
            .filter(|role| !role.trim().is_empty())
            .unwrap_or_else(|| "text".to_string());
        let label = accessibility
            .map(|record| record.label.clone())
            .filter(|label| !label.trim().is_empty())
            .unwrap_or_else(|| run.text.clone());
        let mut node = semantic_node(
            format!("docs:text:{}", run.id),
            &role,
            label,
            run.bounds_css_px,
            run.text.clone(),
        );
        node.glyphs = run.glyphs.iter().map(|glyph| glyph_text(run, glyph)).collect();
        node.effect = Some(format!(
            "font:{}:{}:{:?}",
            run.font_family, run.font_size_css_px, run.direction
        ));
        if let Some(hit) = list.hit_rects.iter().find(|hit| hit.node == run.id) {
            let clipped = hit_is_clipped(list, run.id, hit.hit_bounds_css_px);
            node.controls.push(semantic_control(
                format!("docs:hit:{}", run.id),
                "hit-target",
                format!("expanded:{:.2}", hit.expanded_css_px),
                clipped,
            ));
        }
        nodes.push(node);
    }
    for path in &list.paths {
        let accessibility = accessibility_for(list, path.id);
        let role = accessibility
            .map(|record| record.role.clone())
            .filter(|role| !role.trim().is_empty())
            .unwrap_or_else(|| "path".to_string());
        let label = accessibility
            .map(|record| record.label.clone())
            .filter(|label| !label.trim().is_empty())
            .unwrap_or_else(|| "rule".to_string());
        let mut node = semantic_node(
            format!("docs:path:{}", path.id),
            &role,
            label,
            path.bounds_css_px,
            String::new(),
        );
        node.effect = Some(format!(
            "stroke:{:?}:fill:{:?}",
            path.stroke, path.fill
        ));
        if let Some(hit) = list.hit_rects.iter().find(|hit| hit.node == path.id) {
            let clipped = hit_is_clipped(list, path.id, hit.hit_bounds_css_px);
            node.controls.push(semantic_control(
                format!("docs:hit:{}", path.id),
                "hit-target",
                format!("expanded:{:.2}", hit.expanded_css_px),
                clipped,
            ));
        }
        nodes.push(node);
    }
    for image in &list.images {
        let accessibility = accessibility_for(list, image.id);
        let role = accessibility
            .map(|record| record.role.clone())
            .filter(|role| !role.trim().is_empty())
            .unwrap_or_else(|| "image".to_string());
        let label = accessibility
            .map(|record| record.label.clone())
            .filter(|label| !label.trim().is_empty())
            .unwrap_or_else(|| image.alt.clone());
        let mut node = semantic_node(
            format!("docs:image:{}", image.id),
            &role,
            label,
            image.bounds_css_px,
            image.alt.clone(),
        );
        node.effect = Some(format!(
            "image:{}:crop:{:?}",
            image.image_id, image.crop
        ));
        if let Some(hit) = list.hit_rects.iter().find(|hit| hit.node == image.id) {
            let clipped = hit_is_clipped(list, image.id, hit.hit_bounds_css_px);
            node.controls.push(semantic_control(
                format!("docs:hit:{}", image.id),
                "hit-target",
                format!("expanded:{:.2}", hit.expanded_css_px),
                clipped,
            ));
        }
        nodes.push(node);
    }
    OfficePreviewOutput::semantic(nodes).sorted()
}

fn accessibility_for(list: &DisplayList, node: NodeId) -> Option<&Accessibility> {
    list.accessibility.iter().find(|record| record.node == node)
}

fn glyph_text(run: &TextRun, glyph: &Glyph) -> String {
    let offset = glyph.cluster_byte_offset as usize;
    run.text
        .get(offset..)
        .and_then(|rest| rest.chars().next())
        .map(|character| character.to_string())
        .unwrap_or_else(|| "?".to_string())
}

#[cfg(test)]
#[path = "compare_office_tests.rs"]
mod tests;
