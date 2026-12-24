use super::{compare_sheet_viewport, sheet_viewport_output};
use crate::viewport_adapter::{
    SheetCellRef, SheetCellSpan, SheetColBand, SheetRect, SheetRowBand, SheetViewportCell,
    SheetViewportGeometry, SheetViewportHit,
};
use botooxml::compare::{
    AppKind, ComparisonFailure, ComparisonVerdict, ImageFrame, RenderTolerance, UnverifiedReason,
    ViewportSize,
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
        AppKind::Sheet,
        "sheet-viewport-case",
        ViewportSize {
            width_css_px: 800.0,
            height_css_px: 600.0,
        },
        vec!["Helvetica".to_string()],
        "en-US",
        "UTC",
    )
    .with_tolerance(tolerance())
}

fn geometry() -> SheetViewportGeometry {
    SheetViewportGeometry {
        width_css_px: 800.0,
        height_css_px: 600.0,
        scroll_x_css_px: 0.0,
        scroll_y_css_px: 0.0,
        zoom: 1.0,
        font_family: "Helvetica".to_string(),
        font_size_css_px: 11.0,
        frozen_rows: 1,
        frozen_cols: 1,
        frozen_height_css_px: 22.0,
        frozen_width_css_px: 64.0,
        rows: vec![
            SheetRowBand {
                row: 0,
                top_css_px: 0.0,
                height_css_px: 22.0,
                frozen: true,
            },
            SheetRowBand {
                row: 1,
                top_css_px: 22.0,
                height_css_px: 22.0,
                frozen: false,
            },
        ],
        cols: vec![SheetColBand {
            col: 0,
            left_css_px: 0.0,
            width_css_px: 64.0,
            frozen: true,
        }],
        cells: vec![SheetViewportCell {
            row: 1,
            col: 1,
            display_value: "42".to_string(),
            formula_fresh: true,
            verified_value: Some("42".to_string()),
            bounds_css_px: SheetRect {
                x_css_px: 64.0,
                y_css_px: 22.0,
                width_css_px: 64.0,
                height_css_px: 22.0,
            },
            merged_span: Some(SheetCellSpan { rows: 1, cols: 2 }),
            frozen_row: false,
            frozen_col: false,
        }],
        allocated_cells: 1,
        hit: Some(SheetViewportHit {
            row: 1,
            col: 1,
            frozen_row: false,
            frozen_col: false,
            merged_anchor: Some(SheetCellRef { row: 1, col: 1 }),
            writable: true,
        }),
    }
}

#[test]
fn sheet_viewport_preview_is_deterministic_and_passes_against_its_baseline() {
    let first = sheet_viewport_output(&geometry());
    let second = sheet_viewport_output(&geometry());
    assert_eq!(first, second);
    assert!(first
        .semantic
        .windows(2)
        .all(|pair| pair[0].uid < pair[1].uid));
    let baseline = office_baseline(
        AppKind::Sheet,
        "sheet-viewport-case",
        metadata().environment.clone(),
        first.clone(),
    );
    let report = compare_sheet_viewport(&metadata(), &geometry(), Some(&baseline));
    assert_eq!(report.verdict, ComparisonVerdict::Passed);
    assert_eq!(report.compared_nodes, baseline.semantic.len());
    assert!(report.semantic_first);
    assert!(report.failures.is_empty());
}

#[test]
fn damaged_sheet_viewport_reports_geometry_effect_and_text_deltas() {
    let baseline = office_baseline(
        AppKind::Sheet,
        "sheet-viewport-case",
        metadata().environment.clone(),
        sheet_viewport_output(&geometry()),
    );
    let mut damaged = geometry();
    damaged.zoom = 1.25;
    damaged.frozen_height_css_px = 44.0;
    damaged.cells[0].bounds_css_px.x_css_px += 10.0;
    let report = compare_sheet_viewport(&metadata(), &damaged, Some(&baseline));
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
        .any(|delta| delta.uid == "sheet:viewport"));
    assert!(report
        .geometry_deltas
        .iter()
        .any(|delta| delta.uid == "sheet:cell:1:1" && delta.dx_css_px == 10.0));
}

#[test]
fn sheet_viewport_without_baseline_is_unverified() {
    let report = compare_sheet_viewport(&metadata(), &geometry(), None);
    assert_eq!(report.verdict, ComparisonVerdict::Unverified);
    assert_eq!(report.unverified, Some(UnverifiedReason::MissingBaseline));
    assert!(report.failures.is_empty());
}

const INERT_RGBA: &[u8] = include_bytes!(
    "../../botooxml/tests/fixtures/4715/inert_reference_4x4.rgba"
);

fn inert_image() -> ImageFrame {
    ImageFrame {
        width: 4,
        height: 4,
        rgba: INERT_RGBA.to_vec(),
    }
}

#[test]
fn sheet_viewport_positive_inert_image_and_clipped_hit_control_failure() {
    let output = sheet_viewport_output(&geometry()).with_image(inert_image());
    let baseline = office_baseline(
        AppKind::Sheet,
        "sheet-viewport-case",
        metadata().environment.clone(),
        output.clone(),
    );
    let baseline_saved = baseline.clone();
    let positive = compare_office_preview(&metadata(), output.clone(), Some(&baseline));
    assert_eq!(positive.verdict, ComparisonVerdict::Passed);
    assert!(positive.semantic_first);
    assert!(positive.image_compared);
    assert!(positive.changed_regions.is_empty());
    assert_eq!(positive.geometry_deltas.len(), baseline.semantic.len());
    assert_eq!(baseline, baseline_saved);

    let mut wrong_uid = output.clone();
    if let Some(node) = wrong_uid.semantic.iter_mut().find(|node| node.uid == "sheet:cell:1:1") {
        node.uid = "sheet:cell:9:9".to_string();
    }
    let uid_report = compare_office_preview(&metadata(), wrong_uid, Some(&baseline));
    assert_eq!(uid_report.verdict, ComparisonVerdict::Failed);
    assert!(!uid_report.image_compared);
    assert!(uid_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::UidMismatch { .. }
    )));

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

    let mut clipped = geometry();
    clipped.cells[0].bounds_css_px.x_css_px = 790.0;
    let clipped_output = sheet_viewport_output(&clipped).with_image(inert_image());
    let clipped_report = compare_office_preview(&metadata(), clipped_output, Some(&baseline));
    assert_eq!(clipped_report.verdict, ComparisonVerdict::Failed);
    assert!(!clipped_report.image_compared);
    assert!(clipped_report.changed_regions.is_empty());
    assert!(clipped_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::ClippedControl { control_uid, .. }
            if control_uid == "sheet:hit-target"
    )));
    assert_eq!(baseline, baseline_saved);
}
