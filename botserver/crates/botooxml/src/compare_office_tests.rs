use super::{
    compare_office_preview, docs_display_list_output, office_baseline, semantic_node,
    OfficePreviewMetadata, OfficePreviewOutput,
};
use crate::compare::{
    AppKind, ComparisonFailure, ComparisonVerdict, ImageFrame, RenderTolerance, UnverifiedReason,
    ViewportSize,
};
use crate::display_list::{
    Accessibility, Clip, Color, DisplayList, Glyph, HitRect, Image, ImageCrop, Page, PageId, Path,
    PathCommand, Point, Rect, RenderOutput, Size, Stroke, TextRun, Viewport,
};
use crate::text::TextDirection;
use crate::units::ScaleMetadata;

fn tolerance() -> RenderTolerance {
    RenderTolerance {
        geometry_delta_css_px: 0.5,
        allowed_antialias_delta: 0,
        max_changed_region_fraction: 0.0,
    }
}

fn metadata() -> OfficePreviewMetadata {
    OfficePreviewMetadata::rust_office(
        AppKind::Sheet,
        "office-case",
        ViewportSize {
            width_css_px: 1280.0,
            height_css_px: 720.0,
        },
        vec!["Helvetica".to_string()],
        "en-US",
        "UTC",
    )
}

fn sample_display_output() -> RenderOutput {
    let mut list = DisplayList::empty();
    list.pages.push(Page {
        id: PageId(1),
        bounds_css_px: Rect::new(0.0, 0.0, 200.0, 100.0),
        scale: Some(ScaleMetadata::unity()),
    });
    list.viewports.push(Viewport {
        page: PageId(1),
        origin_css_px: Point {
            x_css_px: 0.0,
            y_css_px: 0.0,
        },
        size_css_px: Size {
            width_css_px: 200.0,
            height_css_px: 100.0,
        },
        zoom: 1.0,
        scale: Some(ScaleMetadata::unity()),
    });
    let text_bounds = Rect::new(10.0, 12.0, 24.0, 14.0);
    list.text_runs.push(TextRun {
        id: 2,
        text: "Ab".to_string(),
        font_family: "Helvetica".to_string(),
        font_size_css_px: 12.0,
        direction: TextDirection::Ltr,
        glyphs: vec![
            Glyph {
                glyph_index: 0,
                cluster_byte_offset: 0,
                advance_css_px: 6.0,
                x_offset_css_px: 0.0,
                y_offset_css_px: 0.0,
            },
            Glyph {
                glyph_index: 1,
                cluster_byte_offset: 1,
                advance_css_px: 6.0,
                x_offset_css_px: 0.0,
                y_offset_css_px: 0.0,
            },
        ],
        bounds_css_px: text_bounds,
        baseline_css_px: 24.0,
        transform_id: None,
        clip_id: None,
    });
    list.paths.push(Path {
        id: 3,
        commands: vec![PathCommand::Close],
        fill: None,
        stroke: Some(Stroke {
            color: Color {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            width_css_px: 1.0,
        }),
        bounds_css_px: Rect::new(10.0, 40.0, 50.0, 1.0),
        transform_id: None,
        clip_id: None,
    });
    list.images.push(Image {
        id: 4,
        bounds_css_px: Rect::new(10.0, 50.0, 40.0, 30.0),
        image_id: "img-1".to_string(),
        crop: Some(ImageCrop {
            left: 0.0,
            top: 0.0,
            right: 1.0,
            bottom: 1.0,
        }),
        alt: "Diagram".to_string(),
        transform_id: None,
        clip_id: None,
    });
    list.hit_rects.push(HitRect {
        node: 2,
        authored_bounds_css_px: text_bounds,
        hit_bounds_css_px: Rect::new(6.0, 8.0, 32.0, 22.0),
        expanded_css_px: 4.0,
    });
    list.accessibility.push(Accessibility {
        node: 2,
        role: "Heading".to_string(),
        label: "Title".to_string(),
        description: None,
        hidden: false,
    });
    RenderOutput {
        display_list: list,
        source_revision: 3,
        approximations: Vec::new(),
    }
}

fn image(pixels: [u8; 8]) -> ImageFrame {
    ImageFrame {
        width: 2,
        height: 1,
        rgba: pixels.to_vec(),
    }
}

fn semantic_output() -> OfficePreviewOutput {
    OfficePreviewOutput::semantic(vec![
        semantic_node(
            "node:b",
            "shape",
            "Title",
            Rect::new(10.0, 20.0, 100.0, 40.0),
            "Title",
        ),
        semantic_node(
            "node:a",
            "text",
            "Body",
            Rect::new(10.0, 70.0, 80.0, 20.0),
            "Body",
        ),
    ])
    .with_image(image([255, 255, 255, 255, 255, 255, 255, 255]))
}

#[test]
fn docs_display_list_maps_accessibility_glyphs_hit_targets_and_effects() {
    let render = sample_display_output();
    let first = docs_display_list_output(&render);
    let second = docs_display_list_output(&render);
    assert_eq!(first, second);
    assert!(first
        .semantic
        .windows(2)
        .all(|pair| pair[0].uid < pair[1].uid));
    let page = first
        .semantic
        .iter()
        .find(|node| node.uid == "docs:page:1")
        .expect("page node");
    assert_eq!(page.effect.as_deref(), Some("viewport:200x100@1"));
    let text = first
        .semantic
        .iter()
        .find(|node| node.uid == "docs:text:2")
        .expect("text node");
    assert_eq!(text.kind, "Heading");
    assert_eq!(text.label, "Title");
    assert_eq!(text.glyphs, vec!["A".to_string(), "b".to_string()]);
    assert_eq!(
        text.effect.as_deref(),
        Some("font:Helvetica:12:Ltr")
    );
    assert_eq!(text.controls.len(), 1);
    assert_eq!(text.controls[0].uid, "docs:hit:2");
    assert_eq!(text.controls[0].role, "hit-target");
    let path = first
        .semantic
        .iter()
        .find(|node| node.uid == "docs:path:3")
        .expect("path node");
    assert_eq!(path.kind, "path");
    assert_eq!(path.label, "rule");
    let image_node = first
        .semantic
        .iter()
        .find(|node| node.uid == "docs:image:4")
        .expect("image node");
    assert_eq!(image_node.kind, "image");
    assert_eq!(image_node.label, "Diagram");
}

#[test]
fn office_preview_comparison_handles_semantics_images_and_unverified_states() {
    let base_metadata = metadata();
    assert_eq!(
        base_metadata.environment.renderer_version.as_str(),
        crate::RENDERER_VERSION
    );
    assert!(base_metadata.tolerance.is_none());
    let output = semantic_output();
    let baseline = office_baseline(
        AppKind::Sheet,
        "office-case",
        base_metadata.environment.clone(),
        output.clone(),
    );
    let missing_tolerance = compare_office_preview(&base_metadata, output.clone(), Some(&baseline));
    assert_eq!(missing_tolerance.verdict, ComparisonVerdict::Unverified);
    assert_eq!(
        missing_tolerance.unverified,
        Some(UnverifiedReason::MissingTolerance)
    );

    let tolerant = base_metadata.with_tolerance(tolerance());
    let positive = compare_office_preview(&tolerant, output.clone(), Some(&baseline));
    assert_eq!(positive.verdict, ComparisonVerdict::Passed);
    assert!(positive.semantic_first);
    assert!(positive.image_compared);
    assert_eq!(positive.compared_nodes, 2);
    assert_eq!(positive.compared_pixels, 2);
    assert!(positive.failures.is_empty());

    let damaged = output
        .clone()
        .with_image(image([0, 0, 0, 255, 255, 255, 255, 255]));
    let image_report = compare_office_preview(&tolerant, damaged, Some(&baseline));
    assert_eq!(image_report.verdict, ComparisonVerdict::Failed);
    assert!(image_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::ImageChangedRegions { changed_pixels: 1, .. }
    )));
    assert_eq!(image_report.changed_regions.len(), 1);
    assert_eq!(image_report.changed_regions[0].changed_pixels, 1);

    let missing_baseline = compare_office_preview(&tolerant, output.clone(), None);
    assert_eq!(missing_baseline.verdict, ComparisonVerdict::Unverified);
    assert_eq!(
        missing_baseline.unverified,
        Some(UnverifiedReason::MissingBaseline)
    );

    let mut skipped = tolerant.clone();
    skipped.skipped = true;
    let skipped_report = compare_office_preview(&skipped, output.clone(), Some(&baseline));
    assert_eq!(
        skipped_report.unverified,
        Some(UnverifiedReason::SkippedTest)
    );

    let no_image = OfficePreviewOutput::semantic(output.semantic.clone());
    let no_image_report = compare_office_preview(&tolerant, no_image, Some(&baseline));
    assert_eq!(no_image_report.verdict, ComparisonVerdict::Unverified);
    assert_eq!(
        no_image_report.unverified,
        Some(UnverifiedReason::MissingImageBaseline)
    );

    let mut missing_font = tolerant;
    missing_font.environment.fonts = vec!["Arial".to_string()];
    let font_report = compare_office_preview(&missing_font, output, Some(&baseline));
    assert_eq!(font_report.verdict, ComparisonVerdict::Unverified);
    assert_eq!(
        font_report.unverified,
        Some(UnverifiedReason::MissingFont("Helvetica".to_string()))
    );
}

#[test]
fn docs_hit_target_outside_page_or_clip_is_a_clipped_control_failure() {
    let baseline_output = docs_display_list_output(&sample_display_output());
    let baseline = office_baseline(
        AppKind::Docs,
        "office-case",
        metadata().environment.clone(),
        baseline_output,
    );
    let mut docs_metadata = metadata();
    docs_metadata.app = AppKind::Docs;
    let tolerant = docs_metadata.with_tolerance(tolerance());

    let mut outside_page = sample_display_output();
    outside_page.display_list.hit_rects[0].hit_bounds_css_px = Rect::new(180.0, 8.0, 32.0, 22.0);
    let report = compare_office_preview(
        &tolerant,
        docs_display_list_output(&outside_page),
        Some(&baseline),
    );
    assert_eq!(report.verdict, ComparisonVerdict::Failed);
    assert!(report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::ClippedControl { control_uid, .. } if control_uid == "docs:hit:2"
    )));

    let mut outside_clip = sample_display_output();
    outside_clip.display_list.clips.push(Clip {
        id: 20,
        rect_css_px: Rect::new(0.0, 0.0, 20.0, 20.0),
        radius_css_px: 0.0,
    });
    outside_clip.display_list.text_runs[0].clip_id = Some(20);
    let report = compare_office_preview(
        &tolerant,
        docs_display_list_output(&outside_clip),
        Some(&baseline),
    );
    assert_eq!(report.verdict, ComparisonVerdict::Failed);
    assert!(report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::ClippedControl { control_uid, .. } if control_uid == "docs:hit:2"
    )));
}
