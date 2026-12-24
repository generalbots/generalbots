use super::pdf_pages_preview_output;
use crate::pdf::model::{Line, Page, PlacedImage, Rule, Segment, Tag};
use botooxml::compare::{
    AppKind, ComparisonFailure, ComparisonVerdict, ImageFrame, RenderTolerance,
    UnverifiedReason, ViewportSize,
};
use botooxml::compare_office::{compare_office_preview, office_baseline, OfficePreviewMetadata};

fn tolerance() -> RenderTolerance {
    RenderTolerance {
        geometry_delta_css_px: 0.5,
        allowed_antialias_delta: 0,
        max_changed_region_fraction: 0.0,
    }
}

fn metadata() -> OfficePreviewMetadata {
    OfficePreviewMetadata::rust_office(
        AppKind::Docs,
        "docs-pdf-preview",
        ViewportSize {
            width_css_px: 1280.0,
            height_css_px: 720.0,
        },
        vec!["Helvetica".to_string()],
        "en-US",
        "UTC",
    )
    .with_tolerance(tolerance())
}

fn sample_page() -> Page {
    let mut page = Page::default();
    page.lines.push(Line {
        x: 56.0,
        y: 760.0,
        size: 12.0,
        segments: vec![Segment {
            text: "Hello".to_string(),
            bold: false,
            italic: false,
            mono: false,
        }],
        width: 30.0,
        link: None,
        tag: Some(Tag::P),
        block: 0,
    });
    page.images.push(PlacedImage {
        x: 56.0,
        y: 620.0,
        width: 72.0,
        height: 36.0,
        alt: "Logo".to_string(),
        jpeg: None,
        block: 1,
    });
    page.rules.push(Rule {
        x: 56.0,
        y: 610.0,
        width: 100.0,
        height: 1.0,
        stroke: 0.5,
    });
    page.page_no = 1;
    page.page_count = 1;
    page
}

#[test]
fn actual_pdf_pages_feed_the_compare_oracle_deterministically() {
    let pages = vec![sample_page()];
    let first = pdf_pages_preview_output(&pages, 7).expect("valid page projection");
    let second = pdf_pages_preview_output(&pages, 7).expect("valid page projection");
    assert_eq!(first, second);
    assert!(first
        .semantic
        .windows(2)
        .all(|pair| pair[0].uid < pair[1].uid));
    assert!(first
        .semantic
        .iter()
        .any(|node| node.uid.starts_with("docs:page:")));
    assert!(first
        .semantic
        .iter()
        .any(|node| node.uid.starts_with("docs:text:") && node.text == "Hello"));
    assert!(first
        .semantic
        .iter()
        .any(|node| node.uid.starts_with("docs:path:")));
    assert!(first
        .semantic
        .iter()
        .any(|node| node.uid.starts_with("docs:image:") && node.text == "Logo"));
    let baseline = office_baseline(
        AppKind::Docs,
        "docs-pdf-preview",
        metadata().environment.clone(),
        first.clone(),
    );
    let report = compare_office_preview(&metadata(), first, Some(&baseline));
    assert_eq!(report.verdict, ComparisonVerdict::Passed);
    assert_eq!(report.compared_nodes, baseline.semantic.len());
    assert_eq!(report.geometry_deltas.len(), baseline.semantic.len());
    assert!(report.semantic_first);
    assert!(report.failures.is_empty());
}

#[test]
fn damaged_pdf_layout_reports_geometry_and_effect_deltas() {
    let baseline = office_baseline(
        AppKind::Docs,
        "docs-pdf-preview",
        metadata().environment.clone(),
        pdf_pages_preview_output(&[sample_page()], 7).expect("valid page projection"),
    );
    let mut damaged_page = sample_page();
    if let Some(line) = damaged_page.lines.first_mut() {
        line.x += 4.0;
    }
    if let Some(rule) = damaged_page.rules.first_mut() {
        rule.stroke = 2.0;
    }
    let report = compare_office_preview(
        &metadata(),
        pdf_pages_preview_output(&[damaged_page], 7).expect("valid damaged page projection"),
        Some(&baseline),
    );
    assert_eq!(report.verdict, ComparisonVerdict::Failed);
    assert!(!report.image_compared);
    assert!(report
        .failures
        .iter()
        .any(|failure| matches!(failure, ComparisonFailure::GeometryDelta { .. })));
    assert!(report
        .failures
        .iter()
        .any(|failure| matches!(failure, ComparisonFailure::EffectChanged { .. })));
    assert!(report
        .effects
        .iter()
        .any(|delta| delta.uid.starts_with("docs:path:")));
    assert!(report
        .geometry_deltas
        .iter()
        .any(|delta| delta.uid.starts_with("docs:text:") && delta.dx_css_px > 5.0));
}

#[test]
fn absent_native_or_browser_baseline_stays_unverified() {
    let output = pdf_pages_preview_output(&[sample_page()], 7).expect("valid page projection");
    let report = compare_office_preview(&metadata(), output, None);
    assert_eq!(report.verdict, ComparisonVerdict::Unverified);
    assert_eq!(report.unverified, Some(UnverifiedReason::MissingBaseline));
    assert!(report.failures.is_empty());
    assert!(!report.image_compared);
}

const INERT_RGBA: &[u8] = include_bytes!(
    "../../../botooxml/tests/fixtures/4715/inert_reference_4x4.rgba"
);

fn inert_image() -> ImageFrame {
    ImageFrame {
        width: 4,
        height: 4,
        rgba: INERT_RGBA.to_vec(),
    }
}

#[test]
fn docs_pdf_preview_positive_image_and_damaged_changed_region() {
    let output = pdf_pages_preview_output(&[sample_page()], 7)
        .expect("valid page projection")
        .with_image(inert_image());
    let baseline = office_baseline(
        AppKind::Docs,
        "docs-pdf-preview",
        metadata().environment.clone(),
        output.clone(),
    );
    let positive = compare_office_preview(&metadata(), output.clone(), Some(&baseline));
    assert_eq!(positive.verdict, ComparisonVerdict::Passed);
    assert!(positive.semantic_first);
    assert!(positive.image_compared);
    assert!(positive.changed_regions.is_empty());
    assert_eq!(positive.geometry_deltas.len(), baseline.semantic.len());

    let mut damaged = output;
    if let Some(image) = damaged.image.as_mut() {
        if let Some(pixel) = image.rgba.get_mut(0..4) {
            pixel.copy_from_slice(&[0, 0, 0, 255]);
        }
    }
    let report = compare_office_preview(&metadata(), damaged, Some(&baseline));
    assert_eq!(report.verdict, ComparisonVerdict::Failed);
    assert!(report.image_compared);
    assert_eq!(report.changed_regions.len(), 1);
    if let Some(region) = report.changed_regions.first() {
        assert_eq!(region.changed_pixels, 1);
    }
    assert!(matches!(
        report.failures.first(),
        Some(ComparisonFailure::ImageChangedRegions { changed_pixels: 1, .. })
    ));
}

#[test]
fn docs_pdf_lost_glyph_and_wrong_uid_fail_before_damaged_image_and_baseline_stays_unchanged() {
    let output = pdf_pages_preview_output(&[sample_page()], 7)
        .expect("valid page projection")
        .with_image(inert_image());
    let baseline = office_baseline(
        AppKind::Docs,
        "docs-pdf-preview",
        metadata().environment.clone(),
        output.clone(),
    );
    let baseline_saved = baseline.clone();

    let mut lost = output.clone();
    if let Some(image) = lost.image.as_mut() {
        if let Some(pixel) = image.rgba.get_mut(0..4) {
            pixel.copy_from_slice(&[0, 0, 0, 255]);
        }
    }
    if let Some(node) = lost.semantic.iter_mut().find(|node| node.text == "Hello") {
        let _ = node.glyphs.pop();
    }
    let lost_report = compare_office_preview(&metadata(), lost, Some(&baseline));
    assert_eq!(lost_report.verdict, ComparisonVerdict::Failed);
    assert!(!lost_report.image_compared);
    assert!(lost_report.changed_regions.is_empty());
    assert!(lost_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::LostGlyph { glyph, .. } if glyph == "o"
    )));

    let mut wrong_uid = output;
    if let Some(image) = wrong_uid.image.as_mut() {
        if let Some(pixel) = image.rgba.get_mut(0..4) {
            pixel.copy_from_slice(&[0, 0, 0, 255]);
        }
    }
    if let Some(node) = wrong_uid.semantic.iter_mut().find(|node| node.text == "Hello") {
        node.uid.push_str("-renamed");
    }
    let uid_report = compare_office_preview(&metadata(), wrong_uid, Some(&baseline));
    assert_eq!(uid_report.verdict, ComparisonVerdict::Failed);
    assert!(!uid_report.image_compared);
    assert!(uid_report.changed_regions.is_empty());
    assert!(uid_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::UidMismatch { expected, actual }
            if expected.starts_with("docs:text:") && actual.ends_with("-renamed")
    )));
    assert_eq!(baseline, baseline_saved);
}
