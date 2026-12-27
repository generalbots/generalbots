//! #4843 — shared column chart builder validation and binding tests.

use super::{
    build_column_chart, unused_id, ColumnChartGeometry, ColumnChartInput,
    ColumnChartSeriesInput, EMU_PER_PX, MAX_CATEGORIES, MAX_SERIES,
};

fn input(categories: &[&str], values: &[f64]) -> ColumnChartInput {
    ColumnChartInput {
        chart_type: "column".to_string(),
        title: "Units".to_string(),
        categories: categories.iter().map(|value| value.to_string()).collect(),
        series: vec![ColumnChartSeriesInput {
            name: "Units".to_string(),
            values: values.to_vec(),
        }],
        geometry: ColumnChartGeometry {
            x: 80.0,
            y: 90.0,
            width: 460.0,
            height: 260.0,
            rotation: 0.0,
        },
    }
}

#[test]
fn unused_id_skips_occupied_shape_ids() {
    assert_eq!(unused_id(&[1, 2, 4, 8]), Some(3));
    assert_eq!(unused_id(&[1, 9]), Some(2));
    assert_eq!(unused_id(&[]), Some(2));
}

#[test]
fn may_june_units_builds_deterministic_cells_formulas_and_bounds() {
    let plan = build_column_chart(&input(&["May", "June"], &[3.0, 8.0]))
        .expect("valid column chart");
    assert_eq!(plan.chart_type, "column");
    assert_eq!(plan.sheet_name, "Sheet1");
    assert_eq!(plan.used_range, "A1:B3");
    assert_eq!(plan.category_formula, "Sheet1!$A$2:$A$3");
    assert_eq!(
        plan.categories.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(),
        vec!["May", "June"]
    );
    assert_eq!(
        plan.categories.iter().map(|c| c.cell.as_str()).collect::<Vec<_>>(),
        vec!["A2", "A3"]
    );
    assert_eq!(plan.series.len(), 1);
    let series = &plan.series[0];
    assert_eq!(series.name, "Units");
    assert_eq!(series.name_cell, "B1");
    assert_eq!(series.value_formula, "Sheet1!$B$2:$B$3");
    assert_eq!(series.value_cells, vec!["B2", "B3"]);
    assert_eq!(series.values, vec![3.0, 8.0]);
    assert_eq!(plan.bounds.x_emu, (80.0 * EMU_PER_PX) as i64);
    assert_eq!(plan.bounds.y_emu, (90.0 * EMU_PER_PX) as i64);
    assert_eq!(plan.bounds.width_emu, (460.0 * EMU_PER_PX) as i64);
    assert_eq!(plan.bounds.height_emu, (260.0 * EMU_PER_PX) as i64);
}

#[test]
fn editing_june_to_nine_keeps_the_same_binding_and_updates_only_values() {
    let before = build_column_chart(&input(&["May", "June"], &[3.0, 8.0]))
        .expect("valid before");
    let after =
        build_column_chart(&input(&["May", "June"], &[3.0, 9.0])).expect("valid after");
    assert_eq!(before.series[0].value_cells, after.series[0].value_cells);
    assert_eq!(before.series[0].value_formula, after.series[0].value_formula);
    assert_eq!(before.categories, after.categories);
    assert_eq!(after.series[0].values, vec![3.0, 9.0]);
}

#[test]
fn multiple_series_get_ordered_worksheet_columns() {
    let mut request = input(&["May", "June"], &[3.0, 8.0]);
    request.series.push(ColumnChartSeriesInput {
        name: "Target".to_string(),
        values: vec![4.0, 6.0],
    });
    let plan = build_column_chart(&request).expect("valid one column per series");
    assert_eq!(plan.used_range, "A1:C3");
    assert_eq!(plan.series[1].name_cell, "C1");
    assert_eq!(plan.series[1].value_formula, "Sheet1!$C$2:$C$3");
    assert_eq!(plan.series[1].value_cells, vec!["C2", "C3"]);
}

#[test]
fn mismatched_lengths_and_unsupported_families_are_refused_not_padded() {
    let mismatch = build_column_chart(&input(&["May", "June"], &[3.0]))
        .expect_err("mismatched length must refuse");
    assert_eq!(mismatch.code(), "mismatched-series-length");
    assert_eq!(mismatch.message(), "series 'Units' has 1 values for 2 categories");

    for family in ["bar", "line", "pie", "column-stacked", "waterfall", "combo"] {
        let mut request = input(&["May", "June"], &[3.0, 8.0]);
        request.chart_type = family.to_string();
        let diagnostic = build_column_chart(&request).expect_err("unsupported family must refuse");
        assert_eq!(diagnostic.code(), "unsupported-chart-family");
        assert_eq!(diagnostic.message(), format!("unsupported chart family: {family}"));
    }
}

#[test]
fn over_limit_inputs_are_refused_instead_of_truncated() {
    let mut too_many_categories = input(&["x"], &[1.0]);
    too_many_categories.categories = (0..=MAX_CATEGORIES)
        .map(|index| format!("C{index}"))
        .collect();
    too_many_categories.series[0].values = vec![1.0; MAX_CATEGORIES + 1];
    assert_eq!(
        build_column_chart(&too_many_categories)
            .expect_err("too many categories")
            .code(),
        "too-many-categories"
    );

    let mut too_many_series = input(&["x"], &[1.0]);
    too_many_series.series = (0..=MAX_SERIES)
        .map(|index| ColumnChartSeriesInput {
            name: format!("S{index}"),
            values: vec![1.0],
        })
        .collect();
    assert_eq!(
        build_column_chart(&too_many_series)
            .expect_err("too many series")
            .code(),
        "too-many-series"
    );

    let long_label = "a".repeat(super::MAX_TEXT_CHARS + 1);
    let too_long = build_column_chart(&input(&[&long_label], &[1.0]))
        .expect_err("long label must refuse");
    assert_eq!(too_long.code(), "category-too-long");

    let huge = build_column_chart(&input(&["May"], &[super::MAX_ABS_VALUE * 2.0]))
        .expect_err("huge value must refuse");
    assert_eq!(huge.code(), "value-out-of-range");

    let mut non_finite = input(&["May"], &[1.0]);
    non_finite.series[0].values[0] = f64::NAN;
    assert_eq!(
        build_column_chart(&non_finite)
            .expect_err("non-finite value")
            .code(),
        "non-finite-value"
    );

    let mut invalid_bounds = input(&["May"], &[1.0]);
    invalid_bounds.geometry.width = 0.0;
    assert_eq!(
        build_column_chart(&invalid_bounds)
            .expect_err("zero width")
            .code(),
        "invalid-bounds"
    );
}
