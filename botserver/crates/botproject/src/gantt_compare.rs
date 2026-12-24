//! Feeds the Project Gantt timeline geometry into the portable compare oracle.

use botooxml::compare::{ApprovedBaseline, ComparisonReport};
use botooxml::compare_office::{
    compare_office_preview, rect_fits_within, semantic_control, semantic_node,
    OfficePreviewMetadata, OfficePreviewOutput,
};
use botooxml::display_list::Rect;

use crate::gantt_adapter::TimelineGanttGeometry;

pub fn gantt_geometry_output(geometry: &TimelineGanttGeometry) -> OfficePreviewOutput {
    let mut width = (geometry.px_per_day * geometry.rendered_days as f64).max(1.0);
    let mut height = 1.0_f64;
    for row in &geometry.rows {
        height = height.max(row.top_css_px + row.height_css_px);
        if let Some(bar) = &row.bar {
            width = width.max(bar.x_css_px + bar.width_css_px);
        }
        if let Some(bar) = &row.baseline_bar {
            width = width.max(bar.x_css_px + bar.width_css_px);
        }
        if let Some(marker) = &row.milestone {
            width = width.max(marker.x_css_px + marker.size_css_px);
        }
    }
    for band in &geometry.working_bands {
        width = width.max(band.x_css_px + band.width_css_px);
    }
    for endpoint in &geometry.dependency_endpoints {
        width = width.max(endpoint.from_x_css_px).max(endpoint.to_x_css_px);
        height = height.max(endpoint.from_y_css_px).max(endpoint.to_y_css_px);
    }

    let mut nodes = Vec::new();
    let mut root = semantic_node(
        "project:gantt",
        "gantt",
        format!("zoom-{}", geometry.zoom),
        Rect::new(0.0, 0.0, width, height),
        format!(
            "zoom={};px-per-day={};days={};rows={};effective={}..{}",
            geometry.zoom,
            geometry.px_per_day,
            geometry.rendered_days,
            geometry.rendered_rows,
            geometry.effective_start_day,
            geometry.effective_end_day
        ),
    );
    root.effect = Some(format!(
        "bands={};dependencies={}",
        geometry.working_bands.len(),
        geometry.dependency_endpoints.len()
    ));
    nodes.push(root);

    for row in &geometry.rows {
        let mut node = semantic_node(
            format!("project:row:{}", row.uid),
            "gantt-row",
            row.name.clone(),
            Rect::new(0.0, row.top_css_px, width, row.height_css_px),
            row.accessible_label.clone(),
        );
        node.effect = Some(format!(
            "depth={};has-bar={};has-baseline={};has-milestone={}",
            row.depth,
            row.bar.is_some(),
            row.baseline_bar.is_some(),
            row.milestone.is_some()
        ));
        let gantt_bounds = Rect::new(0.0, 0.0, width, height);
        let row_bounds = Rect::new(0.0, row.top_css_px, width, row.height_css_px);
        node.controls.push(semantic_control(
            format!("project:row-hit:{}", row.uid),
            "row-select",
            row.accessible_label.clone(),
            !rect_fits_within(gantt_bounds, row_bounds),
        ));
        nodes.push(node);

        if let Some(bar) = &row.bar {
            nodes.push(semantic_node(
                format!("project:bar:{}", row.uid),
                "gantt-bar",
                row.name.clone(),
                Rect::new(bar.x_css_px, row.top_css_px, bar.width_css_px, row.height_css_px),
                format!(
                    "days={}..{};critical={};fill={:?}",
                    bar.start_day, bar.end_day, bar.critical, bar.fill
                ),
            ));
        }
        if let Some(bar) = &row.baseline_bar {
            nodes.push(semantic_node(
                format!("project:baseline-bar:{}", row.uid),
                "gantt-baseline-bar",
                row.name.clone(),
                Rect::new(bar.x_css_px, row.top_css_px, bar.width_css_px, row.height_css_px),
                format!(
                    "days={}..{};critical={};fill={:?}",
                    bar.start_day, bar.end_day, bar.critical, bar.fill
                ),
            ));
        }
        if let Some(marker) = &row.milestone {
            nodes.push(semantic_node(
                format!("project:milestone:{}", row.uid),
                "gantt-milestone",
                row.name.clone(),
                Rect::new(
                    marker.x_css_px,
                    row.top_css_px,
                    marker.size_css_px,
                    row.height_css_px,
                ),
                format!(
                    "day={};visible={};critical={};fill={:?}",
                    marker.day, marker.visible, marker.critical, marker.fill
                ),
            ));
        }
    }
    for (index, band) in geometry.working_bands.iter().enumerate() {
        nodes.push(semantic_node(
            format!("project:band:{index}"),
            "gantt-band",
            format!("band-{index}"),
            Rect::new(band.x_css_px, 0.0, band.width_css_px, height),
            format!(
                "days={}..{};working={};holiday={}",
                band.start_day, band.end_day, band.working, band.holiday
            ),
        ));
    }
    for (index, endpoint) in geometry.dependency_endpoints.iter().enumerate() {
        nodes.push(semantic_node(
            format!("project:dependency:{index}"),
            "gantt-dependency",
            endpoint.code.clone(),
            Rect::new(
                endpoint.from_x_css_px,
                endpoint.from_y_css_px,
                (endpoint.to_x_css_px - endpoint.from_x_css_px).abs(),
                (endpoint.to_y_css_px - endpoint.from_y_css_px).abs(),
            ),
            format!(
                "{}->{};kind={};code={};lag={};from={},{};to={},{}",
                endpoint.predecessor_uid,
                endpoint.successor_uid,
                endpoint.kind,
                endpoint.code,
                endpoint.lag_days,
                endpoint.from_x_css_px,
                endpoint.from_y_css_px,
                endpoint.to_x_css_px,
                endpoint.to_y_css_px
            ),
        ));
    }
    OfficePreviewOutput::semantic(nodes).sorted()
}

pub fn compare_gantt_geometry(
    metadata: &OfficePreviewMetadata,
    geometry: &TimelineGanttGeometry,
    baseline: Option<&ApprovedBaseline>,
) -> ComparisonReport {
    compare_office_preview(metadata, gantt_geometry_output(geometry), baseline)
}

#[cfg(test)]
#[path = "gantt_compare_tests.rs"]
mod tests;
