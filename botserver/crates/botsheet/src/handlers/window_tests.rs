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
