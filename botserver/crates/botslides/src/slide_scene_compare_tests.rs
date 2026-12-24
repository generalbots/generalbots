use super::{compare_slide_scene, slide_scene_output};
use crate::slide_scene_adapter::{
    PresentationSceneGeometry, SceneColor, SceneDiagnostic, SceneHitGeometry, ScenePlaceholder,
    SceneRect, SceneShapeGeometry, SceneTextBox, SceneTransform, SlideSceneGeometry,
};
use botooxml::compare::{
    AppKind, ComparisonFailure, ComparisonVerdict, RenderTolerance, UnverifiedReason, ViewportSize,
};
use botooxml::compare_office::{office_baseline, OfficePreviewMetadata};

fn tolerance() -> RenderTolerance {
    RenderTolerance {
        geometry_delta_css_px: 0.5,
        allowed_antialias_delta: 0,
        max_changed_region_fraction: 0.0,
    }
}

fn metadata() -> OfficePreviewMetadata {
    OfficePreviewMetadata::rust_office(
        AppKind::Slides,
        "slides-scene-case",
        ViewportSize {
            width_css_px: 1280.0,
            height_css_px: 720.0,
        },
        vec!["Aptos".to_string()],
        "en-US",
        "UTC",
    )
    .with_tolerance(tolerance())
}

fn bounds() -> SceneRect {
    SceneRect {
        x_css_px: 80.0,
        y_css_px: 60.0,
        width_css_px: 600.0,
        height_css_px: 120.0,
    }
}

fn geometry() -> PresentationSceneGeometry {
    PresentationSceneGeometry {
        slide_count: 1,
        width_css_px: 1280.0,
        height_css_px: 720.0,
        theme_font_family: "Aptos".to_string(),
        slides: vec![SlideSceneGeometry {
            slide_index: 0,
            slide_name: "Slide 1".to_string(),
            width_css_px: 1280.0,
            height_css_px: 720.0,
            theme_font_family: "Aptos".to_string(),
            shapes: vec![SceneShapeGeometry {
                uid: 10,
                name: "Title".to_string(),
                origin: "authored".to_string(),
                placeholder: Some(ScenePlaceholder {
                    kind: "title".to_string(),
                    idx: Some(0),
                }),
                authored_bounds_css_px: bounds(),
                transform: SceneTransform {
                    a: 1.0,
                    b: 0.0,
                    c: 0.0,
                    d: 1.0,
                    e_css_px: 0.0,
                    f_css_px: 0.0,
                },
                rotation_deg: 0.0,
                z_index: 0,
                stacking_order: 0,
                fill: Some(SceneColor {
                    r: 255,
                    g: 255,
                    b: 255,
                    a: 255,
                }),
                crop: None,
                text: Some(SceneTextBox {
                    paragraphs: vec!["Hello".to_string()],
                    font_family: Some("Aptos".to_string()),
                    font_size_css_px: Some(24.0),
                    bold: true,
                    italic: false,
                    color: Some(SceneColor {
                        r: 16,
                        g: 24,
                        b: 32,
                        a: 255,
                    }),
                    direction: Some("ltr".to_string()),
                }),
                unsupported: Vec::new(),
            }],
            hit_targets: vec![SceneHitGeometry {
                uid: 10,
                authored_bounds_css_px: bounds(),
                hit_bounds_css_px: SceneRect {
                    x_css_px: 76.0,
                    y_css_px: 56.0,
                    width_css_px: 608.0,
                    height_css_px: 128.0,
                },
                expanded_css_px: 4.0,
            }],
            diagnostics: vec![SceneDiagnostic {
                kind: "animation".to_string(),
                source: "slide".to_string(),
                preserved: true,
            }],
            static_frame_only: true,
            animation_playback_validated: false,
        }],
    }
}

#[test]
fn slide_scene_preview_is_deterministic_and_passes_against_its_baseline() {
    let first = slide_scene_output(&geometry());
    let second = slide_scene_output(&geometry());
    assert_eq!(first, second);
    assert!(first
        .semantic
        .windows(2)
        .all(|pair| pair[0].uid < pair[1].uid));
    assert!(first
        .semantic
        .iter()
        .any(|node| node.uid == "slides:0:shape:10" && node.text == "Hello"));
    let baseline = office_baseline(
        AppKind::Slides,
        "slides-scene-baseline",
        metadata().environment.clone(),
        first.clone(),
    );
    let report = compare_slide_scene(&metadata(), &geometry(), Some(&baseline));
    assert_eq!(report.verdict, ComparisonVerdict::Passed);
    assert_eq!(report.compared_nodes, baseline.semantic.len());
    assert!(report.semantic_first);
    assert!(report.failures.is_empty());
}

#[test]
fn damaged_slide_scene_reports_geometry_effect_and_diagnostic_deltas() {
    let baseline = office_baseline(
        AppKind::Slides,
        "slides-scene-baseline",
        metadata().environment.clone(),
        slide_scene_output(&geometry()),
    );
    let mut damaged = geometry();
    damaged.slides[0].shapes[0].authored_bounds_css_px.x_css_px += 24.0;
    damaged.slides[0].shapes[0].rotation_deg = 15.0;
    damaged.slides[0].diagnostics[0].preserved = false;
    let report = compare_slide_scene(&metadata(), &damaged, Some(&baseline));
    assert_eq!(report.verdict, ComparisonVerdict::Failed);
    assert!(report
        .failures
        .iter()
        .any(|failure| matches!(failure, ComparisonFailure::GeometryDelta { .. })));
    assert!(report
        .failures
        .iter()
        .any(|failure| matches!(failure, ComparisonFailure::EffectChanged { .. })));
    assert!(report
        .failures
        .iter()
        .any(|failure| matches!(failure, ComparisonFailure::TextChanged { .. })));
    assert!(report
        .effects
        .iter()
        .any(|delta| delta.uid == "slides:0:shape:10"));
    assert!(report
        .geometry_deltas
        .iter()
        .any(|delta| delta.uid == "slides:0:shape:10" && delta.dx_css_px == 24.0));
}

#[test]
fn slide_scene_without_baseline_is_unverified() {
    let report = compare_slide_scene(&metadata(), &geometry(), None);
    assert_eq!(report.verdict, ComparisonVerdict::Unverified);
    assert_eq!(report.unverified, Some(UnverifiedReason::MissingBaseline));
    assert!(report.failures.is_empty());
}
