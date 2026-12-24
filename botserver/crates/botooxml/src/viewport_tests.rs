use super::*;
use crate::display_list::{Point, Rect};

fn default_model() -> WorksheetViewportModel {
    match WorksheetViewportModel::new("Helvetica", 11.0, 1000, 100) {
        Ok(model) => model,
        Err(_) => WorksheetViewportModel {
            row_axis: AxisSpec {
                count: 1,
                default_size_css_px: 10.0,
                overrides_css_px: BTreeMap::new(),
                hidden: BTreeSet::new(),
            },
            col_axis: AxisSpec {
                count: 1,
                default_size_css_px: 10.0,
                overrides_css_px: BTreeMap::new(),
                hidden: BTreeSet::new(),
            },
            frozen_rows: 0,
            frozen_cols: 0,
            merged_ranges: Vec::new(),
            cells: BTreeMap::new(),
        },
    }
}

#[test]
fn default_model_uses_pinned_font_metrics() {
    let model = default_model();
    assert_eq!(model.validate(), Ok(()));
    let row_height = model.row_axis.default_size_css_px;
    let col_width = model.col_axis.default_size_css_px;
    assert!((row_height - 16.5).abs() < 1.0e-9);
    assert!((col_width - 0.556 * 11.0 * 8.43).abs() < 1.0e-9);
    assert!(row_height > 0.0 && col_width > 0.0);
}

#[test]
fn off_screen_cell_has_correct_identity_after_zoom() {
    let mut model = default_model();
    let coord = CellCoord { row: 20, col: 5 };
    assert!(model
        .set_cell(
            coord,
            SourceCell {
                formatted_value: "target".to_string(),
                formula_cache: FormulaCache::Fresh("7".to_string()),
            },
        )
        .is_ok());
    let row_height = model.row_axis.default_size_css_px;
    let col_width = model.col_axis.default_size_css_px;
    let zoom = 2.0;
    let scroll_y = 20.0 * row_height * zoom - 10.0;
    let scroll_x = 5.0 * col_width * zoom - 10.0;
    let request = ViewportRequest::new(400.0, 300.0, scroll_x, scroll_y, zoom);
    let render = render_viewport(&model, &request);
    assert!(render.is_ok());
    if let Ok(render) = render {
        let cell = render.cell_at(20, 5);
        assert!(cell.is_some());
        if let Some(cell) = cell {
            assert_eq!(cell.coord, coord);
            assert_eq!(cell.display_value, "target");
            assert_eq!(cell.verified_display_value(), Some("7"));
            assert!(cell.bounds_css_px.height_css_px > row_height);
        }
        let row_band = render.rows.iter().find(|band| band.row == 20);
        let col_band = render.cols.iter().find(|band| band.col == 5);
        assert!(row_band.is_some() && col_band.is_some());
        if let (Some(row_band), Some(col_band)) = (row_band, col_band) {
            let hit = render.hit_test(
                &model,
                Point {
                    x_css_px: col_band.left_css_px + col_band.width_css_px / 2.0,
                    y_css_px: row_band.top_css_px + row_band.height_css_px / 2.0,
                },
            );
            assert!(hit.is_ok());
            if let Ok(hit) = hit {
                assert_eq!(hit.coord, coord);
                assert!(hit.writable);
            }
        }
    }
}

#[test]
fn frozen_header_and_body_agree_on_identity() {
    let mut model = default_model();
    assert!(model.set_frozen(1, 1).is_ok());
    for (row, col, value) in [(0, 0, "corner"), (0, 2, "head"), (2, 0, "side"), (2, 2, "body")] {
        assert!(model
            .set_cell(CellCoord { row, col }, SourceCell::value(value))
            .is_ok());
    }
    let zoom = 1.0;
    let scroll_y = model.row_axis.offset_before(2) - model.row_axis.offset_before(1);
    let scroll_x = model.col_axis.offset_before(2) - model.col_axis.offset_before(1);
    let request = ViewportRequest::new(400.0, 300.0, scroll_x, scroll_y, zoom);
    let render = render_viewport(&model, &request);
    assert!(render.is_ok());
    if let Ok(render) = render {
        let frozen_row = render.rows.iter().find(|band| band.frozen && band.row == 0);
        let body_row = render.rows.iter().find(|band| !band.frozen && band.row == 2);
        let frozen_col = render.cols.iter().find(|band| band.frozen && band.col == 0);
        let body_col = render.cols.iter().find(|band| !band.frozen && band.col == 2);
        assert!(frozen_row.is_some() && body_row.is_some());
        assert!(frozen_col.is_some() && body_col.is_some());
        let head = render.cell_at(0, 2);
        let side = render.cell_at(2, 0);
        let body = render.cell_at(2, 2);
        assert!(head.is_some() && side.is_some() && body.is_some());
        if let (Some(head), Some(side), Some(body)) = (head, side, body) {
            assert!(head.frozen_row && !head.frozen_col);
            assert!(!side.frozen_row && side.frozen_col);
            assert!(!body.frozen_row && !body.frozen_col);
            assert_eq!(head.coord, CellCoord { row: 0, col: 2 });
            assert_eq!(side.coord, CellCoord { row: 2, col: 0 });
        }
        if let (Some(frozen_row), Some(body_row), Some(frozen_col), Some(body_col)) =
            (frozen_row, body_row, frozen_col, body_col)
        {
            assert!(frozen_row.top_css_px < body_row.top_css_px);
            assert!(frozen_col.left_css_px < body_col.left_css_px);
            let hit_head = render.hit_test(
                &model,
                Point {
                    x_css_px: body_col.left_css_px + body_col.width_css_px / 2.0,
                    y_css_px: frozen_row.top_css_px + frozen_row.height_css_px / 2.0,
                },
            );
            assert_eq!(hit_head.map(|hit| hit.coord), Ok(CellCoord { row: 0, col: 2 }));
            let hit_side = render.hit_test(
                &model,
                Point {
                    x_css_px: frozen_col.left_css_px + frozen_col.width_css_px / 2.0,
                    y_css_px: body_row.top_css_px + body_row.height_css_px / 2.0,
                },
            );
            assert_eq!(hit_side.map(|hit| hit.coord), Ok(CellCoord { row: 2, col: 0 }));
        }
    }
}

#[test]
fn sparse_large_worksheet_allocation_is_bounded() {
    let mut model = match WorksheetViewportModel::new("Helvetica", 11.0, MAX_EXCEL_ROWS, MAX_EXCEL_COLS) {
        Ok(model) => model,
        Err(_) => return,
    };
    let target = CellCoord { row: 1_000_000, col: 10_000 };
    assert!(model.set_cell(target, SourceCell::value("far")).is_ok());
    let scroll_y = model.row_axis.offset_before(target.row);
    let scroll_x = model.col_axis.offset_before(target.col);
    let request = ViewportRequest::new(800.0, 600.0, scroll_x, scroll_y, 1.0);
    let render = render_viewport(&model, &request);
    assert!(render.is_ok());
    if let Ok(render) = render {
        assert_eq!(render.cells.len(), 1);
        assert!(render.rows.len() <= MAX_VISIBLE_ROWS as usize);
        assert!(render.cols.len() <= MAX_VISIBLE_COLS as usize);
        assert!(render.allocated_cells < 500);
        assert_eq!(render.cell_at(1_000_000, 10_000).map(|cell| cell.display_value.as_str()), Some("far"));
    }
}

#[test]
fn hidden_row_and_merged_follower_cannot_redirect_writes() {
    let mut model = default_model();
    assert!(model.hide_row(1).is_ok());
    assert!(model.set_cell(CellCoord { row: 1, col: 0 }, SourceCell::value("hidden")).is_ok());
    assert!(model.set_cell(CellCoord { row: 2, col: 0 }, SourceCell::value("visible")).is_ok());
    assert!(model
        .add_merged(CellCoord { row: 4, col: 0 }, 2, 2)
        .is_ok());
    assert!(model.set_cell(CellCoord { row: 4, col: 0 }, SourceCell::value("merged")).is_ok());
    let request = ViewportRequest::new(400.0, 300.0, 0.0, 0.0, 1.0);
    let render = render_viewport(&model, &request);
    assert!(render.is_ok());
    if let Ok(render) = render {
        assert!(render.rows.iter().all(|band| band.row != 1));
        assert!(render.cell_at(1, 0).is_none());
        assert_eq!(
            model.writable_coordinate(CellCoord { row: 1, col: 0 }),
            Err(ViewportError::HiddenCoordinate { row: 1, col: 0 })
        );
        let row_two = render.rows.iter().find(|band| band.row == 2);
        let col_zero = render.cols.iter().find(|band| band.col == 0);
        if let (Some(row_two), Some(col_zero)) = (row_two, col_zero) {
            let hit = render.hit_test(
                &model,
                Point {
                    x_css_px: col_zero.left_css_px + 1.0,
                    y_css_px: row_two.top_css_px + 1.0,
                },
            );
            assert_eq!(hit.map(|hit| hit.coord), Ok(CellCoord { row: 2, col: 0 }));
        }
        let follower = CellCoord { row: 5, col: 1 };
        assert_eq!(
            model.writable_coordinate(follower),
            Err(ViewportError::MergedFollowerRefused {
                requested: follower,
                anchor: CellCoord { row: 4, col: 0 },
            })
        );
        let row_five = render.rows.iter().find(|band| band.row == 5);
        let col_one = render.cols.iter().find(|band| band.col == 1);
        if let (Some(row_five), Some(col_one)) = (row_five, col_one) {
            let hit = render.hit_test(
                &model,
                Point {
                    x_css_px: col_one.left_css_px + 1.0,
                    y_css_px: row_five.top_css_px + 1.0,
                },
            );
            assert!(hit.is_ok());
            if let Ok(hit) = hit {
                assert_eq!(hit.coord, follower);
                assert!(!hit.writable);
                assert_eq!(hit.merged_anchor, Some(CellCoord { row: 4, col: 0 }));
            }
        }
        let anchor_cell = render.cell_at(4, 0);
        assert!(anchor_cell.is_some());
        if let Some(anchor_cell) = anchor_cell {
            assert_eq!(anchor_cell.merged_span, Some((2, 2)));
            assert!(anchor_cell.bounds_css_px.width_css_px > col_zero.map(|c| c.width_css_px).unwrap_or(0.0));
        }
    }
}

#[test]
fn stale_formula_cache_is_never_verified_fresh() {
    let mut model = default_model();
    assert!(model
        .set_cell(
            CellCoord { row: 0, col: 0 },
            SourceCell {
                formatted_value: "fresh-display".to_string(),
                formula_cache: FormulaCache::Fresh("42".to_string()),
            },
        )
        .is_ok());
    assert!(model
        .set_cell(
            CellCoord { row: 0, col: 1 },
            SourceCell {
                formatted_value: "stale-display".to_string(),
                formula_cache: FormulaCache::Stale("99".to_string()),
            },
        )
        .is_ok());
    let request = ViewportRequest::new(400.0, 300.0, 0.0, 0.0, 1.0);
    let render = match render_viewport(&model, &request) {
        Ok(render) => render,
        Err(_) => return,
    };
    let fresh = render.cell_at(0, 0);
    let stale = render.cell_at(0, 1);
    assert!(fresh.is_some() && stale.is_some());
    if let (Some(fresh), Some(stale)) = (fresh, stale) {
        assert!(fresh.formula_fresh);
        assert_eq!(fresh.verified_display_value(), Some("42"));
        assert!(!stale.formula_fresh);
        assert_eq!(stale.verified_value, None);
        assert_eq!(stale.verified_display_value(), None);
        assert_eq!(stale.display_value, "stale-display");
    }
}

#[test]
fn request_limits_and_invalid_zoom_are_refused() {
    let mut request = ViewportRequest::new(400.0, 300.0, 0.0, 0.0, 1.0);
    request.margin_rows = MAX_MARGIN_CELLS + 1;
    assert_eq!(request.validate(), Err(ViewportError::MarginTooLarge(MAX_MARGIN_CELLS + 1)));
    let mut request = ViewportRequest::new(400.0, 300.0, 0.0, 0.0, 1.0);
    request.max_cols = MAX_VISIBLE_COLS + 1;
    assert_eq!(request.validate(), Err(ViewportError::LimitTooLarge("max cols")));
    let request = ViewportRequest::new(400.0, 300.0, 0.0, 0.0, 0.0);
    assert_eq!(request.validate(), Err(ViewportError::InvalidZoom));
    let request = ViewportRequest::new(f64::NAN, 300.0, 0.0, 0.0, 1.0);
    assert_eq!(request.validate(), Err(ViewportError::NonFinite("viewport width")));
}

#[test]
fn custom_row_height_and_column_width_follow_zoom_scroll_and_edit_hits() {
    let mut model = default_model();
    let row_default = model.row_axis.default_size_css_px;
    let col_default = model.col_axis.default_size_css_px;
    assert!(model.set_row_height(1, 30.0).is_ok());
    assert!(model.set_col_width(1, 100.0).is_ok());
    let coord = CellCoord { row: 1, col: 1 };
    assert!(model.set_cell(coord, SourceCell::value("custom")).is_ok());
    let zoom = 2.0;
    let scroll_y = 10.0;
    let scroll_x = 5.0;
    let request = ViewportRequest::new(500.0, 400.0, scroll_x, scroll_y, zoom);
    let render = render_viewport(&model, &request);
    assert!(render.is_ok());
    if let Ok(render) = render {
        let row = render.rows.iter().find(|band| band.row == 1);
        let col = render.cols.iter().find(|band| band.col == 1);
        assert!(row.is_some() && col.is_some());
        if let (Some(row), Some(col)) = (row, col) {
            let expected_top = row_default * zoom - scroll_y;
            let expected_left = col_default * zoom - scroll_x;
            assert!((row.top_css_px - expected_top).abs() < 1.0e-9);
            assert!((row.height_css_px - 60.0).abs() < 1.0e-9);
            assert!((col.left_css_px - expected_left).abs() < 1.0e-9);
            assert!((col.width_css_px - 200.0).abs() < 1.0e-9);
            let cell = render.cell_at(1, 1);
            assert!(cell.is_some());
            if let Some(cell) = cell {
                assert_eq!(cell.bounds_css_px.x_css_px, col.left_css_px);
                assert_eq!(cell.bounds_css_px.y_css_px, row.top_css_px);
                assert_eq!(cell.bounds_css_px.width_css_px, col.width_css_px);
                assert_eq!(cell.bounds_css_px.height_css_px, row.height_css_px);
            }
            let hit = render.hit_test(
                &model,
                Point {
                    x_css_px: col.left_css_px + col.width_css_px / 2.0,
                    y_css_px: row.top_css_px + row.height_css_px / 2.0,
                },
            );
            assert_eq!(hit.as_ref().map(|hit| (hit.coord, hit.writable)), Ok((coord, true)));
            assert_eq!(
                hit.as_ref().map(EditHit::hit_bounds),
                Ok(Rect::new(
                    col.left_css_px,
                    row.top_css_px,
                    col.width_css_px,
                    row.height_css_px,
                ))
            );
        }
    }
    assert_eq!(
        model.set_row_height(3, f64::NAN),
        Err(ViewportError::NonFinite("row height"))
    );
    assert_eq!(
        model.set_col_width(3, 0.0),
        Err(ViewportError::InvalidDimensions("column width"))
    );
}
