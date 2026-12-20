//! Port of `botui/ui/suite/tests/issue_3791_sheet_chart_single_column_offline.js`.

use super::support::{matches, read_suite, require_match, require_text};

include!("issue_3791_model.rs");

#[test]
fn single_column_header_is_series_name_not_category_column() {
    let grid = cells(&[
        (0, 0, text("Revenue")),
        (1, 0, num(10.0)),
        (2, 0, num(20.0)),
        (3, 0, num(30.0)),
    ]);
    let bound = bind_range(&grid, "A1:A4");
    assert_eq!(bound.series.len(), 1);
    assert_eq!(bound.series[0].label, "Revenue");
    assert_eq!(
        bound.series[0].data,
        vec![Some(10.0), Some(20.0), Some(30.0)]
    );
    assert_eq!(bound.labels, vec!["2", "3", "4"]);
}

#[test]
fn headerless_and_non_origin_single_columns_bind_values() {
    let headerless = cells(&[
        (0, 0, num(10.0)),
        (1, 0, num(20.0)),
        (2, 0, num(30.0)),
        (3, 0, num(40.0)),
    ]);
    let bound = bind_range(&headerless, "A1:A4");
    assert_eq!(bound.series[0].label, "");
    assert_eq!(
        bound.series[0].data,
        vec![Some(10.0), Some(20.0), Some(30.0), Some(40.0)]
    );

    let non_origin = cells(&[
        (2, 2, text("Sales")),
        (3, 2, num(0.0)),
        (4, 2, num(-2.5)),
        (5, 2, num(42.0)),
    ]);
    let bound = bind_range(&non_origin, "C3:C6");
    assert_eq!(bound.series[0].label, "Sales");
    assert_eq!(
        bound.series[0].data,
        vec![Some(0.0), Some(-2.5), Some(42.0)]
    );
}

#[test]
fn category_column_plus_two_measures_binds_as_before() {
    let grid = cells(&[
        (0, 0, text("Region")),
        (0, 1, text("Sales")),
        (0, 2, text("Cost")),
        (1, 0, text("North")),
        (1, 1, num(10.0)),
        (1, 2, num(5.0)),
        (2, 0, text("South")),
        (2, 1, num(20.0)),
        (2, 2, num(7.0)),
    ]);
    let bound = bind_range(&grid, "A1:C3");
    assert_eq!(bound.labels, vec!["North", "South"]);
    let labels: Vec<&str> = bound
        .series
        .iter()
        .map(|series| series.label.as_str())
        .collect();
    assert_eq!(labels, vec!["Sales", "Cost"]);
    assert_eq!(bound.series[0].data, vec![Some(10.0), Some(20.0)]);
    assert_eq!(bound.series[1].data, vec![Some(5.0), Some(7.0)]);
}

#[test]
fn text_only_column_disables_apply_and_validation_focuses_range() {
    let grid = cells(&[
        (0, 0, text("Label")),
        (1, 0, text("Ana")),
        (2, 0, text("Bob")),
        (3, 0, text("John")),
    ]);
    let bound = bind_range(&grid, "A1:A4");
    assert!(!has_numbers(&bound));
    let mut picker = Picker::open(
        grid,
        "waterfall",
        "A1:A4",
        None,
        Vec::new(),
    );
    assert!(picker.apply_disabled);
    assert_eq!(
        picker.status,
        "No numeric data in the selected range."
    );
    assert_eq!(
        picker.preview_text,
        "No numeric data in the selected range."
    );
    picker.click_apply();
    assert!(picker.charts.is_empty());
    assert!(picker.dialog_open);
    assert!(picker.focus_requested);
    assert!(picker.notifications.is_empty());
}

#[test]
fn correcting_range_enables_apply_without_reopen_and_adds_chart() {
    let grid = cells(&[
        (0, 0, text("Label")),
        (1, 0, text("Ana")),
        (2, 0, text("Bob")),
        (3, 0, text("John")),
    ]);
    let mut picker = Picker::open(grid, "waterfall", "A1:A4", None, Vec::new());
    assert!(picker.apply_disabled);
    let fixed = cells(&[
        (0, 0, text("Revenue")),
        (1, 0, num(10.0)),
        (2, 0, num(20.0)),
        (3, 0, num(30.0)),
    ]);
    picker.edit_range(fixed.clone(), "A1:A4");
    assert!(!picker.apply_disabled);
    let preview = match &picker.preview_svg {
        Some(value) => value.as_str(),
        None => "",
    };
    assert!(preview.starts_with("<svg"));
    picker.click_apply();
    assert_eq!(picker.charts.len(), 1);
    let added = &picker.charts[0];
    assert_eq!(added.chart_type, "waterfall");
    assert_eq!(added.range, "A1:A4");
    assert_eq!(added.labels, vec!["2", "3", "4"]);
    assert_eq!(added.datasets[0].label, "Revenue");
    assert_eq!(
        added.datasets[0].data,
        vec![Some(10.0), Some(20.0), Some(30.0)]
    );
    let total: f64 = added.datasets[0].data.iter().flatten().copied().sum();
    assert_eq!(format_number(total), "60");
    assert!(matches(
        &picker.render_svg(&bind_range(&fixed, "A1:A4")),
        r">60<"
    ));
    assert!(!picker.dialog_open);
    assert_eq!(picker.notifications.len(), 1);
}

#[test]
fn invalid_edit_never_overwrites_existing_chart() {
    let grid = cells(&[
        (0, 0, text("Revenue")),
        (1, 0, num(10.0)),
        (2, 0, num(20.0)),
        (3, 0, num(30.0)),
    ]);
    let existing = Chart {
        id: "local-3791".to_string(),
        chart_type: "waterfall".to_string(),
        range: "A1:A4".to_string(),
        labels: vec!["2".to_string(), "3".to_string(), "4".to_string()],
        datasets: vec![Series {
            label: "Revenue".to_string(),
            data: vec![Some(10.0), Some(20.0), Some(30.0)],
        }],
    };
    let mut picker = Picker::open(
        grid,
        "waterfall",
        "A1:A4",
        Some("local-3791"),
        vec![existing],
    );
    assert!(!picker.apply_disabled);
    let broken = cells(&[
        (0, 0, text("Label")),
        (1, 0, text("Ana")),
        (2, 0, text("Bob")),
        (3, 0, text("John")),
    ]);
    picker.edit_range(broken, "A1:A4");
    assert!(picker.apply_disabled);
    picker.click_apply();
    assert_eq!(picker.charts.len(), 1);
    assert_eq!(picker.charts[0].id, "local-3791");
    assert_eq!(
        picker.charts[0].datasets[0].data,
        vec![Some(10.0), Some(20.0), Some(30.0)]
    );
    assert!(picker.dialog_open);
    assert!(picker.notifications.is_empty());
}

#[test]
fn shipped_charting_contract_matches_the_model() {
    let data = read_suite("sheet/js/modules-sheet-advanced/31_charting_data.js");
    require_text(
        &data,
        "if (range.start.col === range.end.col) return true;",
        "single column is the data candidate",
    );
    require_text(&data, "const firstRowHasHeader", "header detection");
    require_text(&data, "labels.push(String(r + 1));", "row labels");
    require_text(
        &data,
        "row.push(raw === \"\" || !Number.isFinite(numeric) ? null : numeric);",
        "immutable numeric rows",
    );
    require_text(&data, "bindRange: bindRange,", "public bindRange");

    let picker = read_suite("sheet/js/modules-sheet-advanced/37_charting_picker.js");
    require_text(
        &picker,
        "\"No numeric data in the selected range.\"",
        "precise validation copy",
    );
    require_text(&picker, "apply.disabled = !usable;", "disabled when unusable");
    require_text(&picker, "rangeInput.focus();", "focus range on failure");
    require_text(&picker, "if (source.id)", "edit vs add");
    require_text(&picker, "window.SheetCharting.addLocal(def);", "add chart");
    require_text(&picker, "window.sheetNotify(message, false);", "success announcement");
    require_match(
        &picker,
        r#"setAttribute\("role", "status"\)"#,
        "status live region",
    );

    let cartesian = read_suite("sheet/js/modules-sheet-advanced/34a_charting_types_cartesian.js");
    require_text(&cartesian, "function waterfall(ctx)", "waterfall chart");
    require_text(&cartesian, "const totalLabel", "waterfall total label");
    require_text(&cartesian, "S.fmt(running)", "waterfall total value");
}
