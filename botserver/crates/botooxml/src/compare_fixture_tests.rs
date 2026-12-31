//! Fixture-backed R08 comparison tests: explicit pinned environment metadata,
//! explicit tolerances and inert RGBA reference data for all four apps.

use std::collections::BTreeMap;

use super::*;
use crate::display_list::Rect;

const INERT_RGBA: &[u8] = include_bytes!("../tests/fixtures/4715/inert_reference_4x4.rgba");
const PINNED_ENVIRONMENT: &str = include_str!("../tests/fixtures/4715/pinned_environment.txt");
const APPROVED_INERT_REFERENCES: &str =
    include_str!("../tests/fixtures/4715/approved_inert_references.txt");

fn fixture_map() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in PINNED_ENVIRONMENT.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            map.insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    map
}

fn fixture_f64(map: &BTreeMap<String, String>, key: &str) -> f64 {
    map.get(key)
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(f64::NAN)
}

fn fixture_u8(map: &BTreeMap<String, String>, key: &str) -> u8 {
    map.get(key)
        .and_then(|value| value.parse::<u8>().ok())
        .unwrap_or(255)
}

fn pinned_environment() -> RenderEnvironment {
    let map = fixture_map();
    let fonts: Vec<String> = map
        .get("fonts")
        .map(|value| value.split(',').map(|font| font.trim().to_string()).collect())
        .unwrap_or_default();
    let locale = map.get("locale").cloned().unwrap_or_default();
    let time_zone = map.get("time_zone").cloned().unwrap_or_default();
    let renderer_version = map.get("renderer_version").cloned().unwrap_or_default();
    assert_eq!(fonts, vec!["Helvetica".to_string(), "Arial".to_string()]);
    assert_eq!(locale, "en-US");
    assert_eq!(time_zone, "UTC");
    assert_eq!(renderer_version, crate::RENDERER_VERSION);
    RenderEnvironment {
        fonts,
        locale,
        time_zone,
        scale_css_px: fixture_f64(&map, "scale_css_px"),
        viewport: ViewportSize {
            width_css_px: fixture_f64(&map, "viewport_width_css_px"),
            height_css_px: fixture_f64(&map, "viewport_height_css_px"),
        },
        renderer_version,
    }
}

fn pinned_tolerance() -> RenderTolerance {
    let map = fixture_map();
    RenderTolerance {
        geometry_delta_css_px: fixture_f64(&map, "geometry_delta_css_px"),
        allowed_antialias_delta: fixture_u8(&map, "allowed_antialias_delta"),
        max_changed_region_fraction: fixture_f64(&map, "max_changed_region_fraction"),
    }
}

fn inert_image() -> ImageFrame {
    assert_eq!(INERT_RGBA.len(), 4 * 4 * 4);
    ImageFrame {
        width: 4,
        height: 4,
        rgba: INERT_RGBA.to_vec(),
    }
}

fn node(uid: &str, glyphs: &[&str]) -> SemanticNode {
    SemanticNode {
        uid: uid.to_string(),
        kind: "shape".to_string(),
        label: "Title".to_string(),
        bounds_css_px: Rect::new(10.0, 20.0, 100.0, 40.0),
        text: "Title".to_string(),
        glyphs: glyphs.iter().map(|glyph| glyph.to_string()).collect(),
        controls: vec![SemanticControl {
            uid: format!("{uid}-control"),
            role: "button".to_string(),
            label: "Action".to_string(),
            clipped: false,
        }],
        effect: Some("none".to_string()),
    }
}

fn baseline(app: AppKind, uid: &str) -> ApprovedBaseline {
    ApprovedBaseline {
        app,
        case_id: "r08-fixture-case".to_string(),
        environment: pinned_environment(),
        semantic: vec![node(uid, &["g1", "g2"])],
        reference_image: Some(inert_image()),
    }
}

fn candidate(app: AppKind, uid: &str) -> CandidatePreview {
    CandidatePreview {
        app,
        case_id: "r08-fixture-case".to_string(),
        environment: pinned_environment(),
        semantic: vec![node(uid, &["g1", "g2"])],
        image: Some(inert_image()),
    }
}

#[test]
fn pinned_fixture_environment_and_tolerance_are_explicit_and_valid() {
    let environment = pinned_environment();
    assert_eq!(environment.validate(), Ok(()));
    assert_eq!(environment.scale_css_px, 1.0);
    assert_eq!(environment.viewport.width_css_px, 1280.0);
    assert_eq!(environment.viewport.height_css_px, 720.0);
    let tolerance = pinned_tolerance();
    assert_eq!(tolerance.validate(), Ok(()));
    assert_eq!(tolerance.geometry_delta_css_px, 0.5);
    assert_eq!(tolerance.allowed_antialias_delta, 2);
    assert_eq!(tolerance.max_changed_region_fraction, 0.01);
    assert_eq!(inert_image().rgba.len(), 64);

    assert!(APPROVED_INERT_REFERENCES.contains("app=docs"));
    assert!(APPROVED_INERT_REFERENCES.contains("app=sheet"));
    assert!(APPROVED_INERT_REFERENCES.contains("app=slides"));
    assert!(APPROVED_INERT_REFERENCES.contains("app=project case=PROJECT-XML-01"));
    assert!(APPROVED_INERT_REFERENCES.contains("app=project status=approved-inert-render-baseline"));
    assert!(APPROVED_INERT_REFERENCES.contains("native_browser=unverified"));
    let hashes: Vec<&str> = APPROVED_INERT_REFERENCES
        .lines().filter_map(|line| line.split("sha256=").nth(1)).collect();
    assert_eq!(hashes.len(), 7);
    assert!(hashes.iter().all(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())));
}

#[test]
fn each_app_has_a_positive_and_damaged_fixture_comparison_with_changed_regions() {
    for (app, uid) in [
        (AppKind::Docs, "docs-node"),
        (AppKind::Sheet, "sheet-node"),
        (AppKind::Slides, "slides-node"),
        (AppKind::Project, "project-node"),
    ] {
        let approved = baseline(app.clone(), uid);
        let approved_saved = approved.clone();
        let positive = compare_previews(
            Some(&approved),
            &candidate(app.clone(), uid),
            Some(&pinned_tolerance()),
        );
        assert_eq!(positive.verdict, ComparisonVerdict::Passed);
        assert!(positive.semantic_first);
        assert!(positive.image_compared);
        assert_eq!(positive.compared_nodes, 1);
        assert_eq!(positive.compared_pixels, 16);
        assert_eq!(positive.geometry_deltas.len(), 1);
        assert!(positive.changed_regions.is_empty());
        assert!(positive.failures.is_empty());

        let mut damaged = candidate(app.clone(), uid);
        if let Some(image) = damaged.image.as_mut() {
            if let Some(pixel) = image.rgba.get_mut(0..4) {
                pixel.copy_from_slice(&[0, 0, 0, 255]);
            }
        }
        let report = compare_previews(Some(&approved), &damaged, Some(&pinned_tolerance()));
        assert_eq!(report.verdict, ComparisonVerdict::Failed);
        assert!(report.image_compared);
        assert_eq!(report.changed_regions.len(), 1);
        if let Some(region) = report.changed_regions.first() {
            assert_eq!((region.x, region.y), (0, 0));
            assert_eq!((region.width, region.height), (1, 1));
            assert_eq!(region.changed_pixels, 1);
        }
        assert!(matches!(
            report.failures.first(),
            Some(ComparisonFailure::ImageChangedRegions { changed_pixels: 1, .. })
        ));
        assert_eq!(approved, approved_saved);
    }
}

#[test]
fn wrong_app_case_kind_label_control_and_duplicate_glyph_loss_fail() {
    let approved = baseline(AppKind::Docs, "doc-node");

    let wrong_app = compare_previews(
        Some(&approved),
        &candidate(AppKind::Sheet, "doc-node"),
        Some(&pinned_tolerance()),
    );
    assert_eq!(wrong_app.verdict, ComparisonVerdict::Failed);
    assert!(matches!(
        wrong_app.failures.first(),
        Some(ComparisonFailure::AppMismatch { .. })
    ));

    let mut wrong_case = candidate(AppKind::Docs, "doc-node");
    wrong_case.case_id = "other-case".to_string();
    let case_report = compare_previews(Some(&approved), &wrong_case, Some(&pinned_tolerance()));
    assert_eq!(case_report.verdict, ComparisonVerdict::Failed);
    assert!(case_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::CaseMismatch { .. }
    )));

    let mut wrong_kind = candidate(AppKind::Docs, "doc-node");
    if let Some(node) = wrong_kind.semantic.first_mut() {
        node.kind = "image".to_string();
    }
    let kind_report = compare_previews(Some(&approved), &wrong_kind, Some(&pinned_tolerance()));
    assert_eq!(kind_report.verdict, ComparisonVerdict::Failed);
    assert!(kind_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::KindChanged { .. }
    )));

    let mut wrong_label = candidate(AppKind::Docs, "doc-node");
    if let Some(node) = wrong_label.semantic.first_mut() {
        node.label = "Other".to_string();
    }
    let label_report = compare_previews(Some(&approved), &wrong_label, Some(&pinned_tolerance()));
    assert_eq!(label_report.verdict, ComparisonVerdict::Failed);
    assert!(label_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::LabelChanged { .. }
    )));

    let mut duplicate_baseline = baseline(AppKind::Docs, "doc-node");
    if let Some(node) = duplicate_baseline.semantic.first_mut() {
        node.text = "aa".to_string();
        node.glyphs = vec!["a".to_string(), "a".to_string()];
    }
    let mut lost_duplicate = candidate(AppKind::Docs, "doc-node");
    if let Some(node) = lost_duplicate.semantic.first_mut() {
        node.text = "aa".to_string();
        node.glyphs = vec!["a".to_string(), "b".to_string()];
    }
    let glyph_report = compare_previews(
        Some(&duplicate_baseline),
        &lost_duplicate,
        Some(&pinned_tolerance()),
    );
    assert_eq!(glyph_report.verdict, ComparisonVerdict::Failed);
    assert!(glyph_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::LostGlyph { glyph, .. } if glyph == "a"
    )));
    assert!(glyph_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::ExtraGlyph { glyph, .. } if glyph == "b"
    )));

    let mut changed_control = candidate(AppKind::Docs, "doc-node");
    if let Some(control) = changed_control
        .semantic
        .first_mut()
        .and_then(|node| node.controls.first_mut())
    {
        control.role = "link".to_string();
    }
    let control_report = compare_previews(
        Some(&approved),
        &changed_control,
        Some(&pinned_tolerance()),
    );
    assert_eq!(control_report.verdict, ComparisonVerdict::Failed);
    assert!(control_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::ControlChanged { .. }
    )));

    let mut extra_control = candidate(AppKind::Docs, "doc-node");
    if let Some(node) = extra_control.semantic.first_mut() {
        node.controls.push(SemanticControl {
            uid: "extra-control".to_string(),
            role: "button".to_string(),
            label: "Extra".to_string(),
            clipped: false,
        });
    }
    let extra_report = compare_previews(
        Some(&approved),
        &extra_control,
        Some(&pinned_tolerance()),
    );
    assert_eq!(extra_report.verdict, ComparisonVerdict::Failed);
    assert!(extra_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::ExtraControl { .. }
    )));

    let mut clipped = candidate(AppKind::Docs, "doc-node");
    if let Some(control) = clipped
        .semantic
        .first_mut()
        .and_then(|node| node.controls.first_mut())
    {
        control.clipped = true;
    }
    let clipped_report = compare_previews(Some(&approved), &clipped, Some(&pinned_tolerance()));
    assert_eq!(clipped_report.verdict, ComparisonVerdict::Failed);
    assert!(clipped_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::ClippedControl { .. }
    )));
    assert!(!clipped_report.image_compared);
}

#[test]
fn fixture_unverified_states_never_become_passed_and_baseline_is_not_updated() {
    let approved = baseline(AppKind::Project, "project-node");
    let approved_saved = approved.clone();

    let mut missing_font = candidate(AppKind::Project, "project-node");
    missing_font.environment.fonts = vec!["Helvetica".to_string()];
    let font_report = compare_previews(
        Some(&approved),
        &missing_font,
        Some(&pinned_tolerance()),
    );
    assert_eq!(font_report.verdict, ComparisonVerdict::Unverified);
    assert_eq!(
        font_report.unverified,
        Some(UnverifiedReason::MissingFont("Arial".to_string()))
    );

    let mut extra_font = candidate(AppKind::Project, "project-node");
    extra_font.environment.fonts.push("Courier".to_string());
    let extra_font_report = compare_previews(
        Some(&approved),
        &extra_font,
        Some(&pinned_tolerance()),
    );
    assert_eq!(extra_font_report.verdict, ComparisonVerdict::Unverified);
    assert_eq!(
        extra_font_report.unverified,
        Some(UnverifiedReason::EnvironmentMismatch("fonts".to_string()))
    );

    let missing_baseline = compare_previews(
        None,
        &candidate(AppKind::Project, "project-node"),
        Some(&pinned_tolerance()),
    );
    assert_eq!(missing_baseline.verdict, ComparisonVerdict::Unverified);
    assert_eq!(
        missing_baseline.unverified,
        Some(UnverifiedReason::MissingBaseline)
    );

    let missing_tolerance = compare_previews(
        Some(&approved),
        &candidate(AppKind::Project, "project-node"),
        None,
    );
    assert_eq!(missing_tolerance.verdict, ComparisonVerdict::Unverified);
    assert_eq!(
        missing_tolerance.unverified,
        Some(UnverifiedReason::MissingTolerance)
    );

    let mut invalid_tolerance = pinned_tolerance();
    invalid_tolerance.geometry_delta_css_px = -1.0;
    let invalid_report = compare_previews(
        Some(&approved),
        &candidate(AppKind::Project, "project-node"),
        Some(&invalid_tolerance),
    );
    assert_eq!(invalid_report.verdict, ComparisonVerdict::Unverified);
    assert!(matches!(
        invalid_report.unverified,
        Some(UnverifiedReason::InvalidTolerance(ref message))
            if message.contains("geometry delta")
    ));

    let skipped = compare_fixture(&FixtureCase {
        baseline: Some(approved.clone()),
        candidate: candidate(AppKind::Project, "project-node"),
        tolerance: Some(pinned_tolerance()),
        skipped: true,
    });
    assert_eq!(skipped.verdict, ComparisonVerdict::Unverified);
    assert_eq!(skipped.unverified, Some(UnverifiedReason::SkippedTest));

    let mut no_image = candidate(AppKind::Project, "project-node");
    no_image.image = None;
    let image_report = compare_previews(
        Some(&approved),
        &no_image,
        Some(&pinned_tolerance()),
    );
    assert_eq!(image_report.verdict, ComparisonVerdict::Unverified);
    assert_eq!(
        image_report.unverified,
        Some(UnverifiedReason::MissingImageBaseline)
    );
    assert_eq!(approved, approved_saved);
}

#[test]
fn fixture_antialias_and_changed_region_tolerances_are_enforced_with_region_evidence() {
    let approved = baseline(AppKind::Slides, "slides-node");
    let bumped = |delta: u8| {
        let mut preview = candidate(AppKind::Slides, "slides-node");
        if let Some(image) = preview.image.as_mut() {
            image.rgba[0] = image.rgba[0].saturating_add(delta);
        }
        preview
    };
    let antialias = compare_previews(Some(&approved), &bumped(2), Some(&pinned_tolerance()));
    assert_eq!(antialias.verdict, ComparisonVerdict::Passed);
    assert!(antialias.changed_regions.is_empty());
    let exceeded = compare_previews(Some(&approved), &bumped(3), Some(&pinned_tolerance()));
    assert_eq!(exceeded.verdict, ComparisonVerdict::Failed);

    let pixel_image = |black_pixels: usize| {
        let mut rgba = vec![255u8; 400];
        for pixel in 0..black_pixels {
            rgba[pixel * 4..pixel * 4 + 4].copy_from_slice(&[0, 0, 0, 255]);
        }
        ImageFrame { width: 10, height: 10, rgba }
    };
    let mut reference = approved;
    reference.reference_image = Some(pixel_image(0));
    let mut changed = candidate(AppKind::Slides, "slides-node");
    changed.image = Some(pixel_image(1));
    let at_limit = compare_previews(Some(&reference), &changed, Some(&pinned_tolerance()));
    assert_eq!(at_limit.verdict, ComparisonVerdict::Passed);
    assert_eq!(at_limit.changed_regions.len(), 1);
    assert_eq!(at_limit.changed_regions[0].changed_pixels, 1);
    changed.image = Some(pixel_image(2));
    let beyond_limit = compare_previews(Some(&reference), &changed, Some(&pinned_tolerance()));
    assert_eq!(beyond_limit.verdict, ComparisonVerdict::Failed);
    assert!(matches!(
        beyond_limit.failures.first(),
        Some(ComparisonFailure::ImageChangedRegions { changed_pixels: 2, .. })
    ));
}
