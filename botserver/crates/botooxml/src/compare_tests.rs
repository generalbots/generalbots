use super::*;
use crate::display_list::Rect;

fn environment(fonts: &[&str]) -> RenderEnvironment {
    RenderEnvironment {
        fonts: fonts.iter().map(|font| font.to_string()).collect(),
        locale: "en-US".to_string(),
        time_zone: "UTC".to_string(),
        scale_css_px: 1.0,
        viewport: ViewportSize {
            width_css_px: 1280.0,
            height_css_px: 720.0,
        },
        renderer_version: crate::RENDERER_VERSION.to_string(),
    }
}

fn tolerance() -> RenderTolerance {
    RenderTolerance {
        geometry_delta_css_px: 0.5,
        allowed_antialias_delta: 0,
        max_changed_region_fraction: 0.0,
    }
}

fn node(uid: &str, kind: &str, bounds: Rect, text: &str, glyphs: &[&str]) -> SemanticNode {
    SemanticNode {
        uid: uid.to_string(),
        kind: kind.to_string(),
        label: text.to_string(),
        bounds_css_px: bounds,
        text: text.to_string(),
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

fn image(width: usize, height: usize, pixel: [u8; 4]) -> ImageFrame {
    let mut rgba = Vec::with_capacity(width * height * 4);
    for _ in 0..width * height {
        rgba.extend_from_slice(&pixel);
    }
    ImageFrame {
        width,
        height,
        rgba,
    }
}

fn baseline(app: AppKind, uid: &str) -> ApprovedBaseline {
    ApprovedBaseline {
        app,
        case_id: format!("case-{uid}"),
        environment: environment(&["Helvetica", "Arial"]),
        semantic: vec![node(uid, "shape", Rect::new(10.0, 20.0, 100.0, 40.0), "Title", &["g1", "g2"])],
        reference_image: Some(image(3, 2, [255, 255, 255, 255])),
    }
}

fn candidate(app: AppKind, uid: &str) -> CandidatePreview {
    CandidatePreview {
        app,
        case_id: format!("case-{uid}"),
        environment: environment(&["Helvetica", "Arial"]),
        semantic: vec![node(uid, "shape", Rect::new(10.0, 20.0, 100.0, 40.0), "Title", &["g1", "g2"])],
        image: Some(image(3, 2, [255, 255, 255, 255])),
    }
}

#[test]
fn every_app_has_a_positive_render_and_an_intentionally_damaged_comparison() {
    for (app, uid) in [
        (AppKind::Docs, "docs-node"),
        (AppKind::Sheet, "sheet-node"),
        (AppKind::Slides, "slides-node"),
        (AppKind::Project, "project-node"),
    ] {
        let approved = baseline(app.clone(), uid);
        let approved_snapshot = approved.clone();
        let positive = compare_previews(Some(&approved), &candidate(app.clone(), uid), Some(&tolerance()));
        assert_eq!(positive.verdict, ComparisonVerdict::Passed);
        assert!(positive.passed());
        assert!(positive.semantic_first);
        assert!(positive.image_compared);
        assert_eq!(positive.compared_nodes, 1);
        assert_eq!(positive.compared_pixels, 6);
        assert!(positive.failures.is_empty());
        assert_eq!(approved, approved_snapshot);

        let mut damaged_candidate = candidate(app.clone(), uid);
        if let Some(node) = damaged_candidate.semantic.first_mut() {
            node.bounds_css_px = Rect::new(10.0, 20.0, 100.0, 60.0);
        }
        let damaged = compare_previews(Some(&approved), &damaged_candidate, Some(&tolerance()));
        assert_eq!(damaged.verdict, ComparisonVerdict::Failed);
        assert!(!damaged.passed());
        assert!(!damaged.image_compared);
        assert!(matches!(damaged.failures.first(), Some(ComparisonFailure::GeometryDelta { .. })));
        assert!(!damaged.geometry_deltas.is_empty());
        if let Some(delta) = damaged.geometry_deltas.first() {
            assert_eq!(delta.uid, uid);
            assert_eq!(delta.dh_css_px, 20.0);
            assert_eq!(delta.max_abs_css_px, 20.0);
        }
    }
}

#[test]
fn damaged_image_records_changed_regions_and_effects() {
    let approved = baseline(AppKind::Slides, "slide-node");
    let mut damaged = candidate(AppKind::Slides, "slide-node");
    if let Some(image) = damaged.image.as_mut() {
        if let Some(pixel) = image.rgba.get_mut(0..4) {
            pixel.copy_from_slice(&[0, 0, 0, 255]);
        }
    }
    let report = compare_previews(Some(&approved), &damaged, Some(&tolerance()));
    assert_eq!(report.verdict, ComparisonVerdict::Failed);
    assert!(report.image_compared);
    assert!(!report.changed_regions.is_empty());
    if let Some(region) = report.changed_regions.first() {
        assert_eq!(region.x, 0);
        assert_eq!(region.y, 0);
        assert_eq!(region.width, 1);
        assert_eq!(region.height, 1);
        assert_eq!(region.changed_pixels, 1);
    }
    assert!(matches!(
        report.failures.first(),
        Some(ComparisonFailure::ImageChangedRegions { changed_pixels: 1, .. })
    ));

    let mut effect_damaged = candidate(AppKind::Slides, "slide-node");
    if let Some(node) = effect_damaged.semantic.first_mut() {
        node.effect = Some("shadow".to_string());
    }
    let effect_report = compare_previews(Some(&approved), &effect_damaged, Some(&tolerance()));
    assert_eq!(effect_report.verdict, ComparisonVerdict::Failed);
    assert!(!effect_report.effects.is_empty());
    if let Some(effect) = effect_report.effects.first() {
        assert_eq!(effect.expected.as_deref(), Some("none"));
        assert_eq!(effect.actual.as_deref(), Some("shadow"));
    }
}

#[test]
fn lost_glyph_wrong_uid_and_clipped_control_fail_even_with_identical_pixels() {
    let approved = baseline(AppKind::Docs, "doc-node");

    let mut lost = candidate(AppKind::Docs, "doc-node");
    if let Some(node) = lost.semantic.first_mut() {
        node.glyphs = vec!["g1".to_string()];
    }
    let lost_report = compare_previews(Some(&approved), &lost, Some(&tolerance()));
    assert_eq!(lost_report.verdict, ComparisonVerdict::Failed);
    assert!(!lost_report.image_compared);
    assert!(lost_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::LostGlyph { glyph, .. } if glyph == "g2"
    )));

    let mut wrong_uid = candidate(AppKind::Docs, "doc-node");
    if let Some(node) = wrong_uid.semantic.first_mut() {
        node.uid = "renamed-node".to_string();
    }
    let uid_report = compare_previews(Some(&approved), &wrong_uid, Some(&tolerance()));
    assert_eq!(uid_report.verdict, ComparisonVerdict::Failed);
    assert!(!uid_report.image_compared);
    assert!(uid_report.changed_regions.is_empty());
    assert!(uid_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::UidMismatch { expected, actual }
            if expected == "doc-node" && actual == "renamed-node"
    )));

    let mut clipped = candidate(AppKind::Docs, "doc-node");
    if let Some(control) = clipped.semantic.first_mut().and_then(|node| node.controls.first_mut()) {
        control.clipped = true;
    }
    let clipped_report = compare_previews(Some(&approved), &clipped, Some(&tolerance()));
    assert_eq!(clipped_report.verdict, ComparisonVerdict::Failed);
    assert!(!clipped_report.image_compared);
    assert!(clipped_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::ClippedControl { control_uid, .. } if control_uid == "doc-node-control"
    )));
}

#[test]
fn missing_font_baseline_tolerance_and_skipped_test_are_unverified() {
    let app = AppKind::Sheet;
    let approved = baseline(app.clone(), "sheet-node");
    let mut missing_font = candidate(app.clone(), "sheet-node");
    missing_font.environment = environment(&["Helvetica"]);
    let report = compare_previews(Some(&approved), &missing_font, Some(&tolerance()));
    assert_eq!(report.verdict, ComparisonVerdict::Unverified);
    assert_eq!(report.unverified, Some(UnverifiedReason::MissingFont("Arial".to_string())));
    assert!(!report.passed());

    let missing_baseline = compare_previews(None, &candidate(app.clone(), "sheet-node"), Some(&tolerance()));
    assert_eq!(missing_baseline.verdict, ComparisonVerdict::Unverified);
    assert_eq!(missing_baseline.unverified, Some(UnverifiedReason::MissingBaseline));

    let missing_tolerance = compare_previews(Some(&approved), &candidate(app.clone(), "sheet-node"), None);
    assert_eq!(missing_tolerance.verdict, ComparisonVerdict::Unverified);
    assert_eq!(missing_tolerance.unverified, Some(UnverifiedReason::MissingTolerance));

    let case = FixtureCase {
        baseline: Some(approved),
        candidate: candidate(app, "sheet-node"),
        tolerance: Some(tolerance()),
        skipped: true,
    };
    let skipped = compare_fixture(&case);
    assert_eq!(skipped.verdict, ComparisonVerdict::Unverified);
    assert_eq!(skipped.unverified, Some(UnverifiedReason::SkippedTest));
}

#[test]
fn environment_mismatch_and_missing_image_are_unverified() {
    let approved = baseline(AppKind::Project, "project-node");
    let mut mismatch = candidate(AppKind::Project, "project-node");
    mismatch.environment.locale = "pt-BR".to_string();
    let report = compare_previews(Some(&approved), &mismatch, Some(&tolerance()));
    assert_eq!(report.verdict, ComparisonVerdict::Unverified);
    assert_eq!(report.unverified, Some(UnverifiedReason::EnvironmentMismatch("locale".to_string())));

    let mut no_image = candidate(AppKind::Project, "project-node");
    no_image.image = None;
    let missing = compare_previews(Some(&approved), &no_image, Some(&tolerance()));
    assert_eq!(missing.verdict, ComparisonVerdict::Unverified);
    assert_eq!(missing.unverified, Some(UnverifiedReason::MissingImageBaseline));
}

#[test]
fn geometry_tolerance_boundary_and_pinned_environment_checks_are_explicit() {
    let approved = baseline(AppKind::Project, "project-node");
    let mut at_limit = candidate(AppKind::Project, "project-node");
    if let Some(node) = at_limit.semantic.first_mut() {
        node.bounds_css_px.x_css_px += 0.5;
    }
    let passed = compare_previews(Some(&approved), &at_limit, Some(&tolerance()));
    assert_eq!(passed.verdict, ComparisonVerdict::Passed);
    assert_eq!(passed.geometry_deltas[0].dx_css_px, 0.5);
    assert_eq!(passed.geometry_deltas[0].max_abs_css_px, 0.5);

    let mut beyond = candidate(AppKind::Project, "project-node");
    if let Some(node) = beyond.semantic.first_mut() {
        node.bounds_css_px.x_css_px += 0.5001;
    }
    let failed = compare_previews(Some(&approved), &beyond, Some(&tolerance()));
    assert_eq!(failed.verdict, ComparisonVerdict::Failed);
    assert!(failed.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::GeometryDelta { uid, tolerance_css_px, .. }
            if uid == "project-node" && *tolerance_css_px == 0.5
    )));

    let mutations: Vec<(&str, Box<dyn Fn(&mut CandidatePreview)>)> = vec![
        (
            "time zone",
            Box::new(|candidate| candidate.environment.time_zone = "America/Sao_Paulo".to_string()),
        ),
        (
            "scale",
            Box::new(|candidate| candidate.environment.scale_css_px = 2.0),
        ),
        (
            "viewport",
            Box::new(|candidate| candidate.environment.viewport.width_css_px = 1024.0),
        ),
        (
            "renderer version",
            Box::new(|candidate| {
                candidate.environment.renderer_version = "botooxml/other".to_string()
            }),
        ),
    ];
    for (label, mutate) in mutations {
        let mut changed = candidate(AppKind::Project, "project-node");
        mutate(&mut changed);
        let report = compare_previews(Some(&approved), &changed, Some(&tolerance()));
        assert_eq!(report.verdict, ComparisonVerdict::Unverified, "{label}");
        assert_eq!(
            report.unverified,
            Some(UnverifiedReason::EnvironmentMismatch(label.to_string()))
        );
        assert!(!report.image_compared);
    }

    let mut invalid_tolerance = tolerance();
    invalid_tolerance.geometry_delta_css_px = -1.0;
    let report = compare_previews(
        Some(&approved),
        &candidate(AppKind::Project, "project-node"),
        Some(&invalid_tolerance),
    );
    assert_eq!(report.verdict, ComparisonVerdict::Unverified);
    assert!(matches!(
        report.unverified,
        Some(UnverifiedReason::InvalidTolerance(ref message))
            if message.contains("geometry delta")
    ));

    let mut bad_fraction = tolerance();
    bad_fraction.max_changed_region_fraction = 1.5;
    let report = compare_previews(
        Some(&approved),
        &candidate(AppKind::Project, "project-node"),
        Some(&bad_fraction),
    );
    assert_eq!(report.verdict, ComparisonVerdict::Unverified);
    assert!(matches!(
        report.unverified,
        Some(UnverifiedReason::InvalidTolerance(ref message))
            if message.contains("changed region fraction")
    ));
}

#[test]
fn compare_is_deterministic_and_never_updates_the_golden_baseline() {
    let approved = baseline(AppKind::Docs, "doc-node");
    let saved = approved.clone();
    let candidate = candidate(AppKind::Docs, "doc-node");
    let first = compare_previews(Some(&approved), &candidate, Some(&tolerance()));
    let second = compare_previews(Some(&approved), &candidate, Some(&tolerance()));
    assert_eq!(first, second);
    assert_eq!(approved, saved);
    assert_eq!(first.verdict, ComparisonVerdict::Passed);
}

#[test]
fn approved_inert_reference_files_match_recorded_sha256_and_native_stays_unverified() {
    let metadata = include_str!("../tests/fixtures/4715/approved_inert_references.txt");
    let mut verified_files = 0usize;
    for line in metadata.lines() {
        let line = line.trim();
        let after_path = match line.split_once("path=") {
            Some((_, after_path)) => after_path,
            None => continue,
        };
        let path = match after_path.split_whitespace().next() {
            Some(path) if !path.is_empty() => path,
            _ => continue,
        };
        let expected_hash = match line.split_once("sha256=") {
            Some((_, hash)) => hash.trim(),
            None => "",
        };
        assert_eq!(expected_hash.len(), 64, "{path}");
        assert!(
            expected_hash.bytes().all(|byte| byte.is_ascii_hexdigit()),
            "{path}"
        );
        assert!(
            path.starts_with("botsampledocs/cases/renders/")
                || path.starts_with("botsampledocs/project/renders/"),
            "{path}"
        );
        let full_path = format!("{}/../../../{path}", env!("CARGO_MANIFEST_DIR"));
        let bytes_result = std::fs::read(&full_path);
        assert!(
            bytes_result.is_ok(),
            "cannot read approved inert reference {path}: {:?}",
            bytes_result.as_ref().err()
        );
        if let Ok(bytes) = bytes_result {
            assert_eq!(
                crate::sha256::hex(&crate::sha256::sha256(&bytes)),
                expected_hash,
                "{path}"
            );
            verified_files += 1;
        }
    }
    assert_eq!(verified_files, 7);
    assert!(metadata.contains("NOT Microsoft Office native renders"));
    assert!(metadata.contains("NOT browser product-preview captures"));
    assert!(metadata.contains("app=project case=PROJECT-XML-01 path=botsampledocs/project/renders/PROJECT-XML-01/gantt-no-edit.png"));
    assert!(metadata.contains("app=project status=approved-inert-render-baseline"));
    assert!(metadata.contains("native_browser=unverified-no-approved-capture"));
    assert!(!metadata.contains("native_browser=verified"));

    let project_oracle = include_str!("../tests/fixtures/4715/project_gantt_render_oracle.json");
    assert!(project_oracle.contains("\"status\": \"inert-project-gantt-fixture-oracle\""));
    assert!(project_oracle.contains("\"native_office_evidence\": false"));
    assert!(project_oracle.contains("\"native_microsoft_project_evidence\": false"));
    assert!(project_oracle.contains("\"product_preview_evidence\": false"));
    assert!(project_oracle.contains("botsampledocs/project/renders/PROJECT-XML-01/gantt-no-edit.png"));
    assert!(project_oracle.contains("botserver/crates/botooxml/tests/fixtures/4715/project_gantt_damaged.png"));
    assert!(project_oracle.contains("\"changed_regions\""));
}
