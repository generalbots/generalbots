    use super::*;
    use botsheet_core::engine::value::CellValue;

    #[test]
    fn parses_a_canonical_window() {
        assert_eq!(
            parse_window_range("A1:Z200"),
            Some(WindowRange {
                start_row: 0,
                start_col: 0,
                end_row: 199,
                end_col: 25,
            })
        );
    }

    #[test]
    fn accepts_lowercase_and_surrounding_whitespace() {
        let expected = parse_window_range("A1:Z200");
        assert_eq!(parse_window_range("a1:z200"), expected);
        assert_eq!(parse_window_range("  A1:Z200  "), expected);
    }

    #[test]
    fn parses_multi_letter_columns() {
        assert_eq!(
            parse_window_range("AA1:AB2"),
            Some(WindowRange {
                start_row: 0,
                start_col: 26,
                end_row: 1,
                end_col: 27,
            })
        );
    }

    #[test]
    fn accepts_the_largest_allowed_window() {
        assert!(is_valid_window_range("A1:IV1000"));
        assert_eq!(
            parse_window_range("A1:A1"),
            Some(WindowRange {
                start_row: 0,
                start_col: 0,
                end_row: 0,
                end_col: 0,
            })
        );
    }

    #[test]
    fn hostile_ranges_are_rejected() {
        let hostile = [
            "",
            "   ",
            "A1",
            "A1:",
            ":Z200",
            ":",
            "A1:B2:C3",
            "1A:B2",
            "A0:B2",
            "A1:Z0",
            "A1:XFE1",
            "ZZZ1:ZZZ2",
            "A1048577:B1048578",
            "A1048576:A1048577",
            "A9999999999:B1",
            "B2:A1",
            "A2:B1",
            "A1:A1001",
            "A1:IW1",
            "XFE1:XFE2",
            "A-1:B2",
            "A1.5:B2",
            "A1:B2\nC3:D4",
            "A1:B2;DROP TABLE",
        ];
        for input in hostile {
            assert!(!is_valid_window_range(input), "should reject: {input:?}");
        }
    }

    #[test]
    fn collects_only_populated_cells_in_the_window() {
        let mut worksheet = Worksheet::default();
        worksheet.data.insert(
            "0,0".to_string(),
            CellData {
                value: Some("in".to_string()),
                ..Default::default()
            },
        );
        worksheet.data.insert(
            "3,0".to_string(),
            CellData {
                value: Some("out".to_string()),
                ..Default::default()
            },
        );
        let range = parse_window_range("A1:B2").expect("valid range");
        let cells = collect_window_cells(&worksheet, range, NumberLocale::EN);
        assert_eq!(cells.len(), 1);
        assert_eq!(
            cells.get("0,0").and_then(|cell| cell.value.as_deref()),
            Some("in")
        );
        assert!(!cells.contains_key("3,0"));
    }

    #[test]
    fn applies_locale_to_typed_display_values() {
        let mut worksheet = Worksheet::default();
        worksheet.data.insert(
            "0,0".to_string(),
            CellData {
                typed: Some(CellValue::Number(1234.5)),
                format: Some("#,##0.00".to_string()),
                ..Default::default()
            },
        );
        let range = parse_window_range("A1:A1").expect("valid range");
        let cells = collect_window_cells(&worksheet, range, NumberLocale::PT);
        assert_eq!(
            cells.get("0,0").and_then(|cell| cell.value.as_deref()),
            Some("1.234,50")
        );
    }

    #[test]
    fn planned_window_collects_the_same_cells_as_a_direct_scan() {
        let mut worksheet = Worksheet::default();
        for (key, value) in [("0,0", "in"), ("3,0", "out"), ("199,25", "edge")] {
            worksheet.data.insert(
                key.to_string(),
                CellData {
                    value: Some(value.to_string()),
                    ..Default::default()
                },
            );
        }
        let range = parse_window_range("A1:Z200").expect("valid range");
        let tiles = bounded_window_tiles(range).expect("in-budget range");
        assert_eq!(tiles.len(), 1);
        let expected = CellRect {
            first_row: 0,
            first_col: 0,
            last_row: 199,
            last_col: 25,
        };
        assert_eq!(tiles[0].rect, expected);
        let rects: Vec<CellRect> = tiles.iter().map(|tile| tile.rect).collect();
        // CellData has no PartialEq; compare rendered display values instead.
        let display = |cells: HashMap<String, CellData>| {
            let mut pairs: Vec<_> = cells.into_iter().map(|(k, c)| (k, c.value)).collect();
            pairs.sort();
            pairs
        };
        assert_eq!(
            display(collect_tile_cells(&worksheet, &rects, NumberLocale::EN)),
            display(collect_window_cells(&worksheet, range, NumberLocale::EN)),
        );
    }

#[test]
fn numeric_ranges_are_subject_to_the_same_window_budget() {
    use super::WindowRange;

    assert!(WindowRange::bounded(10, 3, 1009, 258).is_some());
    assert!(WindowRange::bounded(10, 3, 1010, 258).is_none());
    assert!(WindowRange::bounded(10, 3, 1009, 259).is_none());
    assert!(WindowRange::bounded(0, 0, u32::MAX, u32::MAX).is_none());
    assert!(WindowRange::bounded(1, 1, 0, 0).is_none());
    assert!(WindowRange::bounded(1_048_575, 16_383, 1_048_575, 16_383).is_some());
}

fn viewport_sheet() -> botsheet_core::types::Spreadsheet {
    let mut worksheet = Worksheet {
        name: "Sheet1".to_string(),
        frozen_rows: Some(1),
        frozen_cols: Some(1),
        row_heights: Some(std::collections::HashMap::from([(0, 30)])),
        column_widths: Some(std::collections::HashMap::from([(0, 12)])),
        ..Worksheet::default()
    };
    worksheet.data.insert(
        "2,2".to_string(),
        CellData {
            value: Some("target".to_string()),
            ..CellData::default()
        },
    );
    botsheet_core::types::Spreadsheet {
        id: "sheet-r04".to_string(),
        name: "R04".to_string(),
        owner_id: "u-alice".to_string(),
        worksheets: vec![worksheet],
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        named_ranges: None,
        external_links: None,
        source_bucket: None,
        source_path: None,
        source_bytes: None,
        acl: std::collections::HashMap::new(),
    }
}

fn viewport_window_query() -> WindowQuery {
    WindowQuery {
        range: Some("A1:F8".to_string()),
        sheet: Some(0),
        viewport_width: Some(420.0),
        viewport_height: Some(280.0),
        zoom: Some(1.5),
        scroll_x: Some(30.0),
        scroll_y: Some(20.0),
        font_family: None,
        font_size: None,
        margin_rows: None,
        margin_cols: None,
        max_rows: None,
        max_cols: None,
        sheet_rows: Some(32),
        sheet_cols: Some(32),
        hit_x: Some(10.0),
        hit_y: Some(10.0),
    }
}

async fn viewport_test_state() -> (std::sync::Arc<SheetState>, crate::auth::SheetUser) {
    let state = std::sync::Arc::new(SheetState::new(None));
    let user = crate::auth::SheetUser::verified("u-alice", "Alice");
    state
        .sessions
        .insert("u-alice", "sheet-r04", viewport_sheet())
        .await;
    (state, user)
}

async fn window_json(
    state: std::sync::Arc<SheetState>,
    user: crate::auth::SheetUser,
    query: WindowQuery,
) -> Result<serde_json::Value, SheetError> {
    let response = handle_sheet_window(
        State(state),
        Some(Extension(user)),
        HeaderMap::new(),
        Path("sheet-r04".to_string()),
        Query(query),
    )
    .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 256 * 1024)
        .await
        .expect("window response body");
    Ok(serde_json::from_slice(&bytes).expect("window response json"))
}

#[tokio::test(flavor = "current_thread")]
async fn window_handler_returns_bounded_viewport_geometry_for_requested_view() {
    let (state, user) = viewport_test_state().await;
    let body = window_json(state, user, viewport_window_query())
        .await
        .expect("window response");
    assert_eq!(body["id"], serde_json::json!("sheet-r04"));
    assert_eq!(body["cells"]["2,2"]["value"], serde_json::json!("target"));

    let geometry = body
        .get("viewport_geometry")
        .expect("additive viewport geometry");
    assert_eq!(geometry["zoom"], serde_json::json!(1.5));
    assert_eq!(geometry["scroll_x_css_px"], serde_json::json!(30.0));
    assert_eq!(geometry["scroll_y_css_px"], serde_json::json!(20.0));
    assert_eq!(geometry["frozen_rows"], serde_json::json!(1));
    assert_eq!(geometry["frozen_cols"], serde_json::json!(1));
    assert!(geometry["allocated_cells"].as_u64().is_some_and(|n| n > 0));
    assert!(geometry["rows"].as_array().is_some_and(|rows| {
        rows.iter().any(|band| {
            band["row"] == serde_json::json!(0)
                && band["frozen"] == serde_json::json!(true)
        })
    }));
    assert!(geometry["cols"].as_array().is_some_and(|cols| {
        cols.iter().any(|band| {
            band["col"] == serde_json::json!(0)
                && band["frozen"] == serde_json::json!(true)
        })
    }));
    assert!(geometry["cells"].as_array().is_some_and(|cells| {
        cells.iter().any(|cell| {
            cell["row"] == serde_json::json!(2)
                && cell["col"] == serde_json::json!(2)
                && cell["display_value"] == serde_json::json!("target")
                && cell["formula_fresh"] == serde_json::json!(false)
                && cell["verified_value"].is_null()
        })
    }));
    let hit = geometry.get("hit").expect("hit mapping");
    assert_eq!(hit["row"], serde_json::json!(0));
    assert_eq!(hit["col"], serde_json::json!(0));
    assert_eq!(hit["frozen_row"], serde_json::json!(true));
    assert_eq!(hit["frozen_col"], serde_json::json!(true));
    assert_eq!(hit["writable"], serde_json::json!(true));
}

#[tokio::test(flavor = "current_thread")]
async fn window_handler_keeps_legacy_response_without_viewport_query() {
    let (state, user) = viewport_test_state().await;
    let mut query = viewport_window_query();
    query.viewport_width = None;
    query.viewport_height = None;
    query.zoom = None;
    query.scroll_x = None;
    query.scroll_y = None;
    query.sheet_rows = None;
    query.sheet_cols = None;
    query.hit_x = None;
    query.hit_y = None;
    let body = window_json(state, user, query).await.expect("legacy response");
    assert_eq!(body["cells"]["2,2"]["value"], serde_json::json!("target"));
    assert!(body.get("viewport_geometry").is_none());
}

#[tokio::test(flavor = "current_thread")]
async fn window_handler_rejects_invalid_viewport_queries() {
    let (state, user) = viewport_test_state().await;

    let mut partial_hit = viewport_window_query();
    partial_hit.hit_y = None;
    let (status, Json(body)) = window_json(state.clone(), user.clone(), partial_hit)
        .await
        .expect_err("partial hit must be refused");
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "sheet_viewport_invalid");
    assert!(body["detail"]
        .as_str()
        .is_some_and(|detail| detail.contains("hit_x and hit_y")));

    let mut bad_zoom = viewport_window_query();
    bad_zoom.zoom = Some(0.0);
    let (status, Json(body)) = window_json(state.clone(), user.clone(), bad_zoom)
        .await
        .expect_err("zero zoom must be refused");
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "sheet_viewport_invalid");
    assert!(body["detail"]
        .as_str()
        .is_some_and(|detail| detail.contains("zoom")));

    let mut non_finite = viewport_window_query();
    non_finite.viewport_width = Some(f64::NAN);
    let (status, Json(body)) = window_json(state, user, non_finite)
        .await
        .expect_err("non-finite viewport width must be refused");
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "sheet_viewport_invalid");
}
