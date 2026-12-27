//! Feeds the Sheet viewport geometry into the portable compare oracle.

use botooxml::compare::{ApprovedBaseline, ComparisonReport};
use botooxml::compare_office::{
    compare_office_preview, rect_fits_within, semantic_control, semantic_node,
    OfficePreviewMetadata, OfficePreviewOutput,
};
use botooxml::display_list::Rect;

use crate::viewport_adapter::SheetViewportGeometry;

pub fn sheet_viewport_output(geometry: &SheetViewportGeometry) -> OfficePreviewOutput {
    let mut nodes = Vec::new();
    let mut viewport = semantic_node(
        "sheet:viewport",
        "viewport",
        format!("zoom-{}", geometry.zoom),
        Rect::new(0.0, 0.0, geometry.width_css_px, geometry.height_css_px),
        format!(
            "zoom={};scroll={},{};frozen={},{};font={}:{}",
            geometry.zoom,
            geometry.scroll_x_css_px,
            geometry.scroll_y_css_px,
            geometry.frozen_rows,
            geometry.frozen_cols,
            geometry.font_family,
            geometry.font_size_css_px
        ),
    );
    viewport.effect = Some(format!(
        "frozen-size={}x{};allocated={}",
        geometry.frozen_width_css_px,
        geometry.frozen_height_css_px,
        geometry.allocated_cells
    ));
    nodes.push(viewport);

    for band in &geometry.rows {
        nodes.push(semantic_node(
            format!("sheet:row:{}", band.row),
            "row-band",
            format!("row-{}", band.row),
            Rect::new(0.0, band.top_css_px, geometry.width_css_px, band.height_css_px),
            format!("frozen={}", band.frozen),
        ));
    }
    for band in &geometry.cols {
        nodes.push(semantic_node(
            format!("sheet:col:{}", band.col),
            "col-band",
            format!("col-{}", band.col),
            Rect::new(band.left_css_px, 0.0, band.width_css_px, geometry.height_css_px),
            format!("frozen={}", band.frozen),
        ));
    }
    for cell in &geometry.cells {
        let mut node = semantic_node(
            format!("sheet:cell:{}:{}", cell.row, cell.col),
            "cell",
            if cell.display_value.trim().is_empty() {
                format!("R{}C{}", cell.row + 1, cell.col + 1)
            } else {
                cell.display_value.clone()
            },
            Rect::new(
                cell.bounds_css_px.x_css_px,
                cell.bounds_css_px.y_css_px,
                cell.bounds_css_px.width_css_px,
                cell.bounds_css_px.height_css_px,
            ),
            cell.display_value.clone(),
        );
        node.effect = Some(format!(
            "fresh={};verified={:?};merged={:?};frozen={},{}",
            cell.formula_fresh,
            cell.verified_value,
            cell.merged_span,
            cell.frozen_row,
            cell.frozen_col
        ));
        nodes.push(node);
    }
    if let Some(hit) = &geometry.hit {
        let viewport_bounds = Rect::new(0.0, 0.0, geometry.width_css_px, geometry.height_css_px);
        let cell_bounds = geometry
            .cells
            .iter()
            .find(|cell| cell.row == hit.row && cell.col == hit.col)
            .map(|cell| {
                Rect::new(
                    cell.bounds_css_px.x_css_px,
                    cell.bounds_css_px.y_css_px,
                    cell.bounds_css_px.width_css_px,
                    cell.bounds_css_px.height_css_px,
                )
            });
        let clipped = cell_bounds
            .map(|bounds| !rect_fits_within(viewport_bounds, bounds))
            .unwrap_or(false);
        let mut hit_node = semantic_node(
            "sheet:hit",
            "hit-target",
            format!("cell-{}-{}", hit.row, hit.col),
            Rect::new(0.0, 0.0, 1.0, 1.0),
            format!(
                "writable={};frozen={},{};anchor={:?}",
                hit.writable, hit.frozen_row, hit.frozen_col, hit.merged_anchor
            ),
        );
        hit_node.controls.push(semantic_control(
            "sheet:hit-target",
            "hit-target",
            format!("cell-{}-{}", hit.row, hit.col),
            clipped,
        ));
        nodes.push(hit_node);
    }
    OfficePreviewOutput::semantic(nodes).sorted()
}

pub fn compare_sheet_viewport(
    metadata: &OfficePreviewMetadata,
    geometry: &SheetViewportGeometry,
    baseline: Option<&ApprovedBaseline>,
) -> ComparisonReport {
    compare_office_preview(metadata, sheet_viewport_output(geometry), baseline)
}

#[cfg(test)]
#[path = "viewport_compare_tests.rs"]
mod tests;
