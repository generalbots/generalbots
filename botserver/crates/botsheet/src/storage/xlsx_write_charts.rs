//! Chart emission for the regenerated XLSX package.
//!
//! Kept apart from `xlsx_write.rs` (which owns cells and styles) so both files
//! stay small. A regenerated package used to carry the numbers only, so a sheet
//! that had a chart opened in Excel without it (#2150 SHEET-01 step 6).

use crate::types::{ChartConfig, ChartPosition, Worksheet};
use umya_spreadsheet::structs::drawing::charts::{
    CategoryAxisData, ChartText, NumericValue, StringReference,
};

#[path = "xlsx_chart_write_refs.rs"]
mod refs;

use self::refs::series_specs;

struct SeriesSpec {
    name: Option<String>,
    name_ref: Option<String>,
    categories_ref: Option<String>,
    values_ref: String,
}

/// Adds one model chart to the regenerated sheet.
///
/// A regenerated package used to carry the numbers only, so a sheet that had a
/// chart opened in Excel without it (#2150 SHEET-01 step 6). umya writes the
/// chart XML and its drawing anchor, which is what makes the chart survive.
/// Named series, category references and the original source sheet bindings
/// are emitted as well (#4214).
pub(super) fn attach_chart(
    worksheet: &Worksheet,
    umya_sheet: &mut umya_spreadsheet::Worksheet,
    config: &ChartConfig,
) {
    let specs = series_specs(config, worksheet);
    if specs.is_empty() {
        log::warn!(
            "chart {} has an invalid data range '{}'; it is skipped on export",
            config.id,
            config.data_range
        );
        return;
    }
    let (start, end) = chart_anchor(&config.position);

    let mut from_marker = umya_spreadsheet::structs::drawing::spreadsheet::MarkerType::default();
    from_marker.set_coordinate(&start);
    let mut to_marker = umya_spreadsheet::structs::drawing::spreadsheet::MarkerType::default();
    to_marker.set_coordinate(&end);

    let pie_family = matches!(
        config.chart_type.trim().to_ascii_lowercase().as_str(),
        "pie" | "pie_chart" | "donut" | "doughnut" | "doughnut_chart"
    );
    let scatter_family = matches!(
        config.chart_type.trim().to_ascii_lowercase().as_str(),
        "scatter" | "scatter_chart"
    );
    let mut ranges: Vec<String> = Vec::new();
    for spec in &specs {
        if pie_family || scatter_family {
            ranges.push(
                spec.categories_ref
                    .clone()
                    .filter(|reference| !reference.trim().is_empty())
                    .unwrap_or_else(|| spec.values_ref.clone()),
            );
        }
        ranges.push(spec.values_ref.clone());
    }
    let range_refs: Vec<&str> = ranges.iter().map(String::as_str).collect();

    let mut chart = umya_spreadsheet::structs::Chart::default();
    chart.new_chart(
        &chart_type(&config.chart_type),
        from_marker,
        to_marker,
        range_refs,
    );
    if !config.title.trim().is_empty() {
        chart.set_title(config.title.trim());
    }
    {
        let series_list = chart.area_chart_series_list_mut();
        for (series, spec) in series_list
            .area_chart_series_mut()
            .iter_mut()
            .zip(specs.iter())
        {
            apply_series_name(series, spec);
            if !scatter_family {
                apply_categories(series, spec);
            }
        }
    }
    umya_sheet.add_chart(chart);
}

fn apply_series_name(
    series: &mut umya_spreadsheet::structs::drawing::charts::AreaChartSeries,
    spec: &SeriesSpec,
) {
    if let Some(name_ref) = spec
        .name_ref
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        let mut reference = StringReference::default();
        reference.formula_mut().set_address_str(name_ref);
        let mut text = ChartText::default();
        text.set_string_reference(reference);
        series.set_chart_text(text);
        return;
    }
    if let Some(name) = spec
        .name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        let mut text = ChartText::default();
        let mut value = NumericValue::default();
        value.set_text(name);
        text.set_numeric_value(value);
        series.set_chart_text(text);
    }
}

fn apply_categories(
    series: &mut umya_spreadsheet::structs::drawing::charts::AreaChartSeries,
    spec: &SeriesSpec,
) {
    let Some(reference) = spec
        .categories_ref
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return;
    };
    let mut string_ref = StringReference::default();
    string_ref.formula_mut().set_address_str(reference);
    let mut category = CategoryAxisData::default();
    category.set_string_reference(string_ref);
    series.set_category_axis_data(category);
}

/// Maps the model's chart name onto umya's chart families.
fn chart_type(name: &str) -> umya_spreadsheet::structs::ChartType {
    use umya_spreadsheet::structs::ChartType;
    match name.trim().to_ascii_lowercase().as_str() {
        "line" | "line_chart" => ChartType::LineChart,
        "pie" | "pie_chart" | "donut" | "doughnut" | "doughnut_chart" => {
            ChartType::DoughnutChart
        }
        "area" | "area_chart" => ChartType::AreaChart,
        "scatter" | "scatter_chart" => ChartType::ScatterChart,
        "radar" | "radar_chart" => ChartType::RadarChart,
        _ => ChartType::BarChart,
    }
}

/// Quotes a worksheet name the way a formula reference requires.
fn quoted_sheet_name(name: &str) -> String {
    let mut chars = name.chars();
    let valid_start = matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_');
    let valid_rest = chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    if valid_start && valid_rest {
        return name.to_string();
    }
    format!("'{}'", name.replace('\'', "''"))
}

fn column_name(col: u32) -> String {
    botsheet_core::formulas::refs::col_index_to_name(col).unwrap_or_else(|| "A".to_string())
}

/// Two-cell anchor for a stored chart position (0-based row/col in pixels).
fn chart_anchor(position: &ChartPosition) -> (String, String) {
    let apps_column = position.width / 64;
    let apps_row = position.height / 20;
    let start = format!("{}{}", column_name(position.col), position.row + 1);
    let end = format!(
        "{}{}",
        column_name(position.col + apps_column.max(4)),
        position.row + apps_row.max(8) + 1
    );
    (start, end)
}

#[cfg(test)]
#[path = "xlsx_chart_write_tests.rs"]
mod tests;
