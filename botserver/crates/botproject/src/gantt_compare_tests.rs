use super::{compare_gantt_geometry, gantt_geometry_output};
use crate::gantt_adapter::{
    TimelineGanttBar, TimelineGanttColor, TimelineGanttDependencyEndpoint, TimelineGanttGeometry,
    TimelineGanttMilestone, TimelineGanttRow, TimelineGanttWorkingBand,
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
        AppKind::Project,
        "project-gantt-case",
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

fn color(r: u8, g: u8, b: u8) -> TimelineGanttColor {
    TimelineGanttColor { r, g, b, a: 255 }
}

fn geometry() -> TimelineGanttGeometry {
    TimelineGanttGeometry {
        zoom: "day".to_string(),
        px_per_day: 32.0,
        effective_start_day: 0,
        effective_end_day: 4,
        rendered_days: 5,
        rendered_rows: 2,
        rows: vec![
            TimelineGanttRow {
                uid: 7,
                name: "Design".to_string(),
                depth: 0,
                top_css_px: 0.0,
                height_css_px: 24.0,
                bar: Some(TimelineGanttBar {
                    start_day: 0,
                    end_day: 2,
                    x_css_px: 0.0,
                    width_css_px: 96.0,
                    critical: true,
                    fill: color(37, 99, 235),
                }),
                baseline_bar: None,
                milestone: None,
                accessible_label: "Design, days 0 to 2".to_string(),
            },
            TimelineGanttRow {
                uid: 8,
                name: "Launch".to_string(),
                depth: 1,
                top_css_px: 24.0,
                height_css_px: 24.0,
                bar: None,
                baseline_bar: Some(TimelineGanttBar {
                    start_day: 1,
                    end_day: 3,
                    x_css_px: 32.0,
                    width_css_px: 64.0,
                    critical: false,
                    fill: color(148, 163, 184),
                }),
                milestone: Some(TimelineGanttMilestone {
                    day: 4,
                    x_css_px: 128.0,
                    size_css_px: 12.0,
                    visible: true,
                    critical: true,
                    fill: color(220, 38, 38),
                }),
                accessible_label: "Launch milestone day 4".to_string(),
            },
        ],
        working_bands: vec![TimelineGanttWorkingBand {
            start_day: 0,
            end_day: 1,
            working: true,
            holiday: false,
            x_css_px: 0.0,
            width_css_px: 64.0,
        }],
        dependency_endpoints: vec![TimelineGanttDependencyEndpoint {
            predecessor_uid: 7,
            successor_uid: 8,
            kind: "finish_to_start".to_string(),
            code: "FS".to_string(),
            from_x_css_px: 96.0,
            from_y_css_px: 12.0,
            to_x_css_px: 140.0,
            to_y_css_px: 36.0,
            lag_days: 0,
        }],
    }
}

#[test]
fn gantt_geometry_preview_is_deterministic_and_passes_against_its_baseline() {
    let first = gantt_geometry_output(&geometry());
    let second = gantt_geometry_output(&geometry());
    assert_eq!(first, second);
    assert!(first
        .semantic
        .windows(2)
        .all(|pair| pair[0].uid < pair[1].uid));
    for uid in [
        "project:gantt",
        "project:row:7",
        "project:bar:7",
        "project:row:8",
        "project:baseline-bar:8",
        "project:milestone:8",
        "project:band:0",
        "project:dependency:0",
    ] {
        assert!(first.semantic.iter().any(|node| node.uid == uid));
    }
    let baseline = office_baseline(
        AppKind::Project,
        "project-gantt-case",
        metadata().environment.clone(),
        first.clone(),
    );
    let report = compare_gantt_geometry(&metadata(), &geometry(), Some(&baseline));
    assert_eq!(report.verdict, ComparisonVerdict::Passed);
    assert_eq!(report.compared_nodes, baseline.semantic.len());
    assert!(report.semantic_first);
    assert!(report.failures.is_empty());
}

#[test]
fn damaged_gantt_geometry_reports_geometry_effect_and_text_deltas() {
    let baseline = office_baseline(
        AppKind::Project,
        "project-gantt-case",
        metadata().environment.clone(),
        gantt_geometry_output(&geometry()),
    );
    let mut damaged = geometry();
    damaged.rows[0].depth = 2;
    if let Some(bar) = damaged.rows[0].bar.as_mut() {
        bar.x_css_px += 16.0;
    }
    if let Some(milestone) = damaged.rows[1].milestone.as_mut() {
        milestone.visible = false;
    }
    let report = compare_gantt_geometry(&metadata(), &damaged, Some(&baseline));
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
        .any(|delta| delta.uid == "project:row:7"));
    assert!(report
        .geometry_deltas
        .iter()
        .any(|delta| delta.uid == "project:bar:7" && delta.dx_css_px == 16.0));
}

#[test]
fn gantt_geometry_without_baseline_is_unverified() {
    let report = compare_gantt_geometry(&metadata(), &geometry(), None);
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
fn gantt_geometry_positive_inert_image_and_clipped_row_control_failure() {
    let output = gantt_geometry_output(&geometry()).with_image(inert_image());
    let baseline = office_baseline(
        AppKind::Project,
        "project-gantt-case",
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
    if let Some(node) = wrong_uid.semantic.iter_mut().find(|node| node.uid == "project:bar:7") {
        node.uid = "project:bar:99".to_string();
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
    clipped.rows[0].top_css_px = -0.25;
    let clipped_output = gantt_geometry_output(&clipped).with_image(inert_image());
    let clipped_report = compare_office_preview(&metadata(), clipped_output, Some(&baseline));
    assert_eq!(clipped_report.verdict, ComparisonVerdict::Failed);
    assert!(!clipped_report.image_compared);
    assert!(clipped_report.failures.iter().any(|failure| matches!(
        failure,
        ComparisonFailure::ClippedControl { control_uid, .. }
            if control_uid == "project:row-hit:7"
    )));
    assert_eq!(baseline, baseline_saved);
}
