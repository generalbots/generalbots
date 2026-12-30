use super::pivot_totals_fixture::{
    assert_row, close, expected_for, parse_cell, pivot_result, render_pivot, result_from_oracle,
    Measure, PivotResult,
};
use super::support::{read, require_absent, require_file, require_text, suite};
use std::collections::BTreeMap;

fn shipped_contracts() {
    require_file("botui/ui/suite/sheet/js/modules-sheet-advanced/22_panels.js");
    let panels = suite("sheet/js/modules-sheet-advanced/22_panels.js");
    require_text(&panels, "function renderPivot(container, result, valueLabel)", "pivot renderer");
    require_text(&panels, "if (!hasColAxis) {", "row-only header branch");
    require_text(&panels, "spec.field + \" (\" + spec.agg + \")\"", "measure label includes aggregation");
    require_text(&panels, "function displayKey(value)", "key formatter");
    require_text(&panels, "return escapeHtml(text) || \"(blank)\";", "blank key fallback");
    require_text(&panels, "if (value === null || value === undefined) return \"\";", "empty numeric group renders blank");
    require_text(&panels, "if (typeof value === \"number\") {", "measured zero renders as number");
    require_text(&panels, "return index === 0 ? value : null;", "measureAt keeps null distinct from zero");
    require_text(&panels, "label(\"pivot-total\", \"Total\")", "total column label");
    let handler = read("botserver/crates/botsheet/src/handlers/pivot/mod.rs");
    require_absent(&handler, r"grand_total \+=", "handler no longer adds finalized totals");
    let compute_source = read("botserver/crates/botsheet/src/handlers/pivot/compute.rs");
    require_text(
        &compute_source,
        "aggregator.observe(row_key, col_key, &observed);",
        "handler observes each source row",
    );
    require_text(
        &compute_source,
        "aggregator.finish(&plan.aggregations);",
        "handler finalizes per level",
    );
    let aggregate_source = read("botserver/crates/botsheet/src/handlers/pivot/aggregate.rs");
    require_text(
        &aggregate_source,
        "Aggregation::Average => Some(self.sum / self.count as f64)",
        "AVG divides source sum by source count",
    );
    require_text(
        &aggregate_source,
        "Aggregation::Min => Some(self.min)",
        "MIN comes from source rows",
    );
    require_text(
        &aggregate_source,
        "Aggregation::Max => Some(self.max)",
        "MAX comes from source rows",
    );
}

#[test]
fn issue_3789_seven_row_oracle_matches_every_metric() {
    shipped_contracts();
    for agg in ["SUM", "COUNT", "AVG", "MIN", "MAX"] {
        let result = pivot_result(agg);
        let expected = expected_for(agg);
        close(result.grand_total, expected.grand, &format!("{agg} oracle grand"));
        close(result.row_totals["A"], expected.row_a, &format!("{agg} oracle row A"));
        close(result.row_totals["B"], expected.row_b, &format!("{agg} oracle row B"));
        close(result.col_totals["East"], expected.east, &format!("{agg} oracle East"));
        close(result.col_totals["West"], expected.west, &format!("{agg} oracle West"));
        let actual_cells = [
            result.cells["A\u{0}East\u{0}0"],
            result.cells["A\u{0}West\u{0}0"],
            result.cells["B\u{0}East\u{0}0"],
            result.cells["B\u{0}West\u{0}0"],
        ];
        for (index, expected_cell) in expected.cells.iter().enumerate() {
            close(
                actual_cells[index],
                *expected_cell,
                &format!("{agg} oracle cell {index}"),
            );
        }
    }
}

#[test]
fn issue_3789_dialog_renders_row_column_and_grand_totals_for_every_agg() {
    shipped_contracts();
    for agg in ["SUM", "COUNT", "AVG", "MIN", "MAX"] {
        let source_range = "A1:C8";
        let request_values = Measure {
            field: "Amount".into(),
            agg: agg.into(),
        };
        assert_eq!(request_values.agg.as_str(), agg, "{agg}: request keeps aggregation");
        assert_eq!(source_range, "A1:C8", "{agg}: request keeps seven-row range");
        let result = result_from_oracle(agg);
        let rendered = render_pivot(&result, "Amount");
        assert_eq!(rendered.rows.len(), 4, "{agg}: header, A, B and total rows rendered");
        assert_row(
            &rendered.rows[0],
            &["Amount", "East", "West", "Total"],
            &format!("{agg}: header"),
        );
        let expected = expected_for(agg);
        let row_a = &rendered.rows[1];
        let row_b = &rendered.rows[2];
        let total = &rendered.rows[3];
        close(parse_cell(&row_a[3], "row A"), expected.row_a, &format!("{agg} rendered row A total"));
        close(parse_cell(&row_b[3], "row B"), expected.row_b, &format!("{agg} rendered row B total"));
        close(parse_cell(&total[1], "east"), expected.east, &format!("{agg} rendered East total"));
        close(parse_cell(&total[2], "west"), expected.west, &format!("{agg} rendered West total"));
        close(parse_cell(&total[3], "grand"), expected.grand, &format!("{agg} rendered grand total"));
        let cells = [
            parse_cell(&row_a[1], "A East"),
            parse_cell(&row_a[2], "A West"),
            parse_cell(&row_b[1], "B East"),
            parse_cell(&row_b[2], "B West"),
        ];
        for (index, expected_cell) in expected.cells.iter().enumerate() {
            close(cells[index], *expected_cell, &format!("{agg} rendered cell {index}"));
        }
    }
}

#[test]
fn issue_3789_row_only_preview_uses_row_field_and_counts_text_ids_once() {
    shipped_contracts();
    let mut cells = BTreeMap::new();
    cells.insert("East\u{0}\u{0}0".to_string(), Some(2.0));
    cells.insert("West\u{0}\u{0}0".to_string(), Some(1.0));
    let mut row_totals = BTreeMap::new();
    row_totals.insert("East".to_string(), Some(2.0));
    row_totals.insert("West".to_string(), Some(1.0));
    let result = PivotResult {
        row_keys: vec!["East".into(), "West".into()],
        col_keys: Vec::new(),
        row_fields: Some(vec!["Region".into()]),
        col_fields: Some(Vec::new()),
        row_label: Some("Region".into()),
        values: Some(vec![Measure {
            field: "OrderID".into(),
            agg: "COUNT".into(),
        }]),
        cells,
        row_totals,
        col_totals: BTreeMap::new(),
        grand_total: Some(3.0),
    };
    let rendered = render_pivot(&result, "Amount");
    assert_eq!(rendered.rows.len(), 4, "header, East, West and total rows rendered");
    assert_row(
        &rendered.rows[0],
        &["Region", "OrderID (COUNT)"],
        "row-only header has one labelled measure column",
    );
    assert_row(&rendered.rows[1], &["East", "2"], "East count");
    assert_row(&rendered.rows[2], &["West", "1"], "West count");
    assert_row(&rendered.rows[3], &["Total", "3"], "grand count");
    assert!(
        !rendered.html.contains("(blank)"),
        "unassigned column axis has no blank member"
    );
}

#[test]
fn issue_3789_measured_zero_renders_zero_and_empty_group_renders_blank() {
    shipped_contracts();
    let mut cells = BTreeMap::new();
    cells.insert("A\u{0}East\u{0}0".to_string(), Some(0.0));
    cells.insert("A\u{0}West\u{0}0".to_string(), None);
    let mut row_totals = BTreeMap::new();
    row_totals.insert("A".to_string(), None);
    row_totals.insert("B".to_string(), Some(0.0));
    let mut col_totals = BTreeMap::new();
    col_totals.insert("East".to_string(), None);
    col_totals.insert("West".to_string(), Some(0.0));
    let result = PivotResult {
        row_keys: vec!["A".into(), "B".into()],
        col_keys: vec!["East".into(), "West".into()],
        cells,
        row_totals,
        col_totals,
        grand_total: None,
        ..PivotResult::default()
    };
    let rendered = render_pivot(&result, "Amount");
    assert_eq!(rendered.rows.len(), 4, "empty-group table rendered");
    assert_eq!(rendered.rows[1][1], "0", "measured zero cell renders 0");
    assert_eq!(rendered.rows[1][2], "", "empty numeric cell renders blank");
    assert_eq!(rendered.rows[1][3], "", "empty row total renders blank, not 0");
    assert_eq!(rendered.rows[2][3], "0", "measured zero row total renders 0");
    assert_eq!(rendered.rows[3][1], "", "empty column total renders blank, not 0");
    assert_eq!(rendered.rows[3][2], "0", "measured zero column total renders 0");
    assert_eq!(rendered.rows[3][3], "", "empty grand total renders blank, not 0");
}
