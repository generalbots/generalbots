use super::*;
use crate::types::{CellData, MergedCell, Worksheet};
use botooxml::display_list::Point;
use botooxml::viewport::{
    ViewportError, WorksheetViewportModel, MAX_EXCEL_COLS, MAX_EXCEL_ROWS, MAX_VISIBLE_COLS,
    MAX_VISIBLE_ROWS,
};
use botsheet_core::engine::formats::NumberLocale;
use botsheet_core::engine::value::CellValue;
fn worksheet() -> Worksheet {
    Worksheet { name: "Sheet1".to_string(), ..Worksheet::default() }
}
fn text_cell(value: &str) -> CellData {
    CellData { value: Some(value.to_string()), ..CellData::default() }
}
fn request(width: f64, height: f64, zoom: f64, rows: u32, cols: u32) -> SheetViewportRequest {
    SheetViewportQuery {
        viewport_width: Some(width),
        viewport_height: Some(height),
        zoom: Some(zoom),
        sheet_rows: Some(rows),
        sheet_cols: Some(cols),
        ..SheetViewportQuery::default()
    }
    .into_request()
    .expect("query")
    .expect("requested")
}
#[test]
fn zoom_and_scroll_origin_scale_bands_and_price_hit_testing() {
    let mut sheet = worksheet();
    sheet.data.insert("3,2".to_string(), text_cell("target"));
    let base = request(400.0, 300.0, 1.0, 8, 8);
    let probe = worksheet_viewport_geometry(&sheet, &base, NumberLocale::EN).expect("probe");
    let row3 = probe
        .rows
        .iter()
        .find(|band| band.row == 3)
        .expect("row 3");
    let col2 = probe
        .cols
        .iter()
        .find(|band| band.col == 2)
        .expect("col 2");
    let mut zoomed = request(400.0, 300.0, 2.0, 8, 8);
    zoomed.scroll_y_css_px = row3.top_css_px * 2.0 - 10.0;
    zoomed.scroll_x_css_px = col2.left_css_px * 2.0 - 10.0;
    let geometry =
        worksheet_viewport_geometry(&sheet, &zoomed, NumberLocale::EN).expect("zoomed geometry");
    assert_eq!(geometry.zoom, 2.0);
    assert_eq!(geometry.scroll_x_css_px, zoomed.scroll_x_css_px);
    let cell = geometry
        .cells
        .iter()
        .find(|cell| cell.row == 3 && cell.col == 2)
        .expect("rendered target");
    assert_eq!(cell.display_value, "target");
    assert!((cell.bounds_css_px.height_css_px - row3.height_css_px * 2.0).abs() < 1.0e-9);
    assert!((cell.bounds_css_px.width_css_px - col2.width_css_px * 2.0).abs() < 1.0e-9);
    let point = Point {
        x_css_px: cell.bounds_css_px.x_css_px + cell.bounds_css_px.width_css_px / 2.0,
        y_css_px: cell.bounds_css_px.y_css_px + cell.bounds_css_px.height_css_px / 2.0,
    };
    let hit = hit_test_worksheet_viewport(&sheet, &zoomed, NumberLocale::EN, point)
        .expect("hit test");
    assert_eq!((hit.row, hit.col), (3, 2));
    assert!(hit.writable);
    assert!(!hit.frozen_row && !hit.frozen_col);
    let mut with_hit = zoomed.clone();
    with_hit.hit_point = Some(point);
    let serialized = serde_json::to_value(
        worksheet_viewport_geometry(&sheet, &with_hit, NumberLocale::EN).expect("hit geometry"),
    )
    .expect("serialize");
    assert_eq!(serialized["hit"]["row"], serde_json::json!(3));
    assert_eq!(serialized["hit"]["col"], serde_json::json!(2));
}
#[test]
fn frozen_panes_and_stored_metrics_render_distinct_headers() {
    let mut sheet = worksheet();
    sheet.frozen_rows = Some(1);
    sheet.frozen_cols = Some(1);
    sheet.row_heights = Some(std::collections::HashMap::from([(0, 30)]));
    sheet.column_widths = Some(std::collections::HashMap::from([(0, 12)]));
    for (key, value) in [
        ("0,0", "corner"),
        ("0,2", "head"),
        ("2,0", "side"),
        ("2,2", "body"),
    ] {
        sheet.data.insert(key.to_string(), text_cell(value));
    }
    let base = request(500.0, 400.0, 1.0, 6, 6);
    let probe = render_worksheet_viewport(&sheet, &base, NumberLocale::EN).expect("probe");
    let scroll_y = probe.model.row_axis.offset_before(2) - probe.model.row_axis.offset_before(1);
    let scroll_x = probe.model.col_axis.offset_before(2) - probe.model.col_axis.offset_before(1);
    let mut shifted = base;
    shifted.scroll_y_css_px = scroll_y;
    shifted.scroll_x_css_px = scroll_x;
    let geometry =
        worksheet_viewport_geometry(&sheet, &shifted, NumberLocale::EN).expect("geometry");
    let frozen_row = geometry
        .rows
        .iter()
        .find(|band| band.row == 0)
        .expect("frozen row");
    let body_row = geometry
        .rows
        .iter()
        .find(|band| band.row == 2)
        .expect("body row");
    let frozen_col = geometry
        .cols
        .iter()
        .find(|band| band.col == 0)
        .expect("frozen col");
    let body_col = geometry
        .cols
        .iter()
        .find(|band| band.col == 2)
        .expect("body col");
    assert!(frozen_row.frozen && !body_row.frozen);
    assert!(frozen_col.frozen && !body_col.frozen);
    assert!((frozen_row.height_css_px - 40.0).abs() < 1.0e-9);
    assert!(frozen_col.width_css_px > probe.model.col_axis.default_size_css_px);
    assert!(body_row.top_css_px >= frozen_row.top_css_px + frozen_row.height_css_px);
    assert!(body_col.left_css_px >= frozen_col.left_css_px + frozen_col.width_css_px);
    let head = geometry
        .cells
        .iter()
        .find(|cell| cell.row == 0 && cell.col == 2)
        .expect("head");
    let side = geometry
        .cells
        .iter()
        .find(|cell| cell.row == 2 && cell.col == 0)
        .expect("side");
    let body = geometry
        .cells
        .iter()
        .find(|cell| cell.row == 2 && cell.col == 2)
        .expect("body");
    assert!(head.frozen_row && !head.frozen_col);
    assert!(!side.frozen_row && side.frozen_col);
    assert!(!body.frozen_row && !body.frozen_col);
    let head_point = Point {
        x_css_px: body_col.left_css_px + body_col.width_css_px / 2.0,
        y_css_px: frozen_row.top_css_px + frozen_row.height_css_px / 2.0,
    };
    let head_hit =
        hit_test_worksheet_viewport(&sheet, &shifted, NumberLocale::EN, head_point).expect("hit");
    assert_eq!((head_hit.row, head_hit.col), (0, 2));
    assert!(head_hit.frozen_row && !head_hit.frozen_col);
    let side_point = Point {
        x_css_px: frozen_col.left_css_px + frozen_col.width_css_px / 2.0,
        y_css_px: body_row.top_css_px + body_row.height_css_px / 2.0,
    };
    let side_hit =
        hit_test_worksheet_viewport(&sheet, &shifted, NumberLocale::EN, side_point).expect("hit");
    assert_eq!((side_hit.row, side_hit.col), (2, 0));
    assert!(!side_hit.frozen_row && side_hit.frozen_col);
}
#[test]
fn merged_range_spans_anchor_and_refuses_follower_writes() {
    let mut sheet = worksheet();
    sheet.merged_cells = Some(vec![MergedCell {
        start_row: 1,
        start_col: 1,
        end_row: 2,
        end_col: 2,
    }]);
    sheet.data.insert("1,1".to_string(), text_cell("merged"));
    sheet.data.insert("2,2".to_string(), text_cell("follower"));
    let request = request(600.0, 400.0, 1.0, 4, 4);
    let geometry =
        worksheet_viewport_geometry(&sheet, &request, NumberLocale::EN).expect("geometry");
    let anchor = geometry
        .cells
        .iter()
        .find(|cell| cell.row == 1 && cell.col == 1)
        .expect("anchor cell");
    assert_eq!(anchor.merged_span, Some(SheetCellSpan { rows: 2, cols: 2 }));
    assert!(geometry
        .cells
        .iter()
        .all(|cell| !(cell.row == 2 && cell.col == 2)));
    let row_one = geometry
        .rows
        .iter()
        .find(|band| band.row == 1)
        .expect("row 1");
    let row_two = geometry
        .rows
        .iter()
        .find(|band| band.row == 2)
        .expect("row 2");
    assert!(
        (anchor.bounds_css_px.height_css_px
            - (row_one.height_css_px + row_two.height_css_px))
            .abs()
            < 1.0e-9
    );
    let row_two_again = geometry
        .rows
        .iter()
        .find(|band| band.row == 2)
        .expect("row 2");
    let col_two = geometry
        .cols
        .iter()
        .find(|band| band.col == 2)
        .expect("col 2");
    let follower_point = Point {
        x_css_px: col_two.left_css_px + col_two.width_css_px / 2.0,
        y_css_px: row_two_again.top_css_px + row_two_again.height_css_px / 2.0,
    };
    let hit = hit_test_worksheet_viewport(&sheet, &request, NumberLocale::EN, follower_point)
        .expect("follower hit");
    assert_eq!((hit.row, hit.col), (2, 2));
    assert!(!hit.writable);
    assert_eq!(hit.merged_anchor, Some(SheetCellRef { row: 1, col: 1 }));
    let mut bad = sheet.clone();
    bad.merged_cells = Some(vec![MergedCell {
        start_row: 2,
        start_col: 1,
        end_row: 1,
        end_col: 1,
    }]);
    assert_eq!(
        worksheet_viewport_geometry(&bad, &request, NumberLocale::EN),
        Err(SheetViewportError::InvalidRequest("merged cell range"))
    );
}
#[test]
fn sparse_worksheet_only_materializes_the_visible_window() {
    let mut sheet = worksheet();
    sheet.data.insert("0,0".to_string(), text_cell("origin"));
    sheet.data.insert("10000,5000".to_string(), text_cell("far"));
    let model = WorksheetViewportModel::new(
        "Helvetica",
        11.0,
        MAX_EXCEL_ROWS,
        MAX_EXCEL_COLS,
    )
    .expect("model");
    let mut sparse = request(400.0, 300.0, 1.0, 1, 1);
    sparse.sheet_rows = None;
    sparse.sheet_cols = None;
    sparse.max_rows = 8;
    sparse.max_cols = 8;
    sparse.margin_rows = 0;
    sparse.margin_cols = 0;
    sparse.scroll_y_css_px = model.row_axis.offset_before(10_000);
    sparse.scroll_x_css_px = model.col_axis.offset_before(5_000);
    let geometry =
        worksheet_viewport_geometry(&sheet, &sparse, NumberLocale::EN).expect("geometry");
    assert_eq!(geometry.cells.len(), 1);
    assert_eq!((geometry.cells[0].row, geometry.cells[0].col), (10_000, 5_000));
    assert_eq!(geometry.cells[0].display_value, "far");
    assert!(geometry.rows.len() <= sparse.max_rows as usize);
    assert!(geometry.cols.len() <= sparse.max_cols as usize);
    assert!(geometry.allocated_cells < 500);
}
#[test]
fn hidden_rows_and_columns_do_not_allocate_or_shift_visible_identities() {
    let mut sheet = worksheet();
    sheet.hidden_rows = Some(vec![1]);
    sheet.hidden_columns = Some(vec![1]);
    for (key, value) in [
        ("0,0", "origin"),
        ("1,0", "hidden-row"),
        ("2,0", "after-row"),
        ("0,1", "hidden-col"),
        ("0,2", "after-col"),
    ] {
        sheet.data.insert(key.to_string(), text_cell(value));
    }
    let geometry = worksheet_viewport_geometry(
        &sheet,
        &request(500.0, 500.0, 1.0, 6, 6),
        NumberLocale::EN,
    )
    .expect("geometry");
    assert!(geometry.rows.iter().all(|band| band.row != 1));
    assert!(geometry.cols.iter().all(|band| band.col != 1));
    assert!(geometry
        .cells
        .iter()
        .all(|cell| !(cell.row == 1 && cell.col == 0)));
    assert!(geometry
        .cells
        .iter()
        .all(|cell| !(cell.row == 0 && cell.col == 1)));
    assert!(geometry
        .cells
        .iter()
        .any(|cell| cell.row == 2 && cell.col == 0));
    assert!(geometry
        .cells
        .iter()
        .any(|cell| cell.row == 0 && cell.col == 2));
    let row_zero = geometry
        .rows
        .iter()
        .find(|band| band.row == 0)
        .expect("row 0");
    let row_two = geometry
        .rows
        .iter()
        .find(|band| band.row == 2)
        .expect("row 2");
    assert!((row_two.top_css_px - row_zero.height_css_px).abs() < 1.0e-9);
}
#[test]
fn formula_caches_are_stale_and_never_exposed_as_verified() {
    let mut sheet = worksheet();
    sheet.data.insert(
        "0,0".to_string(),
        CellData {
            value: Some("2".to_string()),
            typed: Some(CellValue::Number(2.0)),
            formula: Some("=1+1".to_string()),
            ..CellData::default()
        },
    );
    sheet.data.insert(
        "0,1".to_string(),
        CellData {
            value: Some("stale-display".to_string()),
            typed: Some(CellValue::Text("stale-display".to_string())),
            formula: Some("=A1".to_string()),
            ..CellData::default()
        },
    );
    sheet.data.insert("0,2".to_string(), text_cell("plain"));
    sheet.data.insert(
        "1,0".to_string(),
        CellData {
            value: None,
            typed: Some(CellValue::Number(1234.5)),
            formula: None,
            format: Some("#,##0.00".to_string()),
            ..CellData::default()
        },
    );
    let geometry = worksheet_viewport_geometry(
        &sheet,
        &request(500.0, 400.0, 1.0, 3, 3),
        NumberLocale::EN,
    )
    .expect("geometry");
    let cached = geometry
        .cells
        .iter()
        .find(|cell| cell.row == 0 && cell.col == 0)
        .expect("cached formula");
    assert_eq!(cached.display_value, "2");
    assert!(!cached.formula_fresh);
    assert_eq!(cached.verified_value, None);
    let stale = geometry
        .cells
        .iter()
        .find(|cell| cell.row == 0 && cell.col == 1)
        .expect("stale formula");
    assert_eq!(stale.display_value, "stale-display");
    assert!(!stale.formula_fresh);
    assert_eq!(stale.verified_value, None);
    let formatted = geometry
        .cells
        .iter()
        .find(|cell| cell.row == 1 && cell.col == 0)
        .expect("formatted literal");
    assert_eq!(formatted.display_value, "1,234.50");
    let json = serde_json::to_value(&geometry).expect("serialize");
    let stale_json = json["cells"]
        .as_array()
        .and_then(|cells| {
            cells
                .iter()
                .find(|cell| cell["row"] == serde_json::json!(0) && cell["col"] == serde_json::json!(1))
        })
        .expect("stale json");
    assert_eq!(stale_json["formula_fresh"], serde_json::json!(false));
    assert!(stale_json.get("verified_value").is_none());
    assert_eq!(stale_json["display_value"], serde_json::json!("stale-display"));
}
#[test]
fn query_validation_rejects_partial_hits_and_out_of_bounds_limits() {
    assert_eq!(
        SheetViewportQuery::default()
            .into_request()
            .expect("unrequested"),
        None
    );
    let partial_hit = SheetViewportQuery {
        hit_x: Some(10.0),
        ..SheetViewportQuery::default()
    };
    assert_eq!(
        partial_hit.into_request(),
        Err(SheetViewportError::InvalidRequest(
            "hit_x and hit_y must both be provided"
        ))
    );
    let bad_zoom = SheetViewportQuery {
        zoom: Some(0.0),
        ..SheetViewportQuery::default()
    };
    assert_eq!(
        bad_zoom.into_request(),
        Err(SheetViewportError::Viewport(ViewportError::InvalidZoom))
    );
    let bad_rows = SheetViewportQuery {
        max_rows: Some(MAX_VISIBLE_ROWS + 1),
        ..SheetViewportQuery::default()
    };
    assert_eq!(
        bad_rows.into_request(),
        Err(SheetViewportError::Viewport(ViewportError::LimitTooLarge(
            "max rows"
        )))
    );
    let defaults = SheetViewportQuery {
        zoom: Some(1.25),
        hit_x: Some(1.0),
        hit_y: Some(2.0),
        ..SheetViewportQuery::default()
    }
    .into_request()
    .expect("defaults")
    .expect("request");
    assert_eq!(defaults.width_css_px, 800.0);
    assert_eq!(defaults.height_css_px, 600.0);
    assert_eq!(defaults.zoom, 1.25);
    assert_eq!(defaults.font_family, "Helvetica");
    assert_eq!(defaults.max_rows, MAX_VISIBLE_ROWS);
    assert_eq!(defaults.max_cols, MAX_VISIBLE_COLS);
    assert_eq!(
        defaults.hit_point,
        Some(Point {
            x_css_px: 1.0,
            y_css_px: 2.0
        })
    );
}
