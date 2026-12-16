//! Chart emission for the regenerated XLSX package.
//!
//! Kept apart from `xlsx_write.rs` (which owns cells and styles) so both files
//! stay small. A regenerated package used to carry the numbers only, so a sheet
//! that had a chart opened in Excel without it (#2150 SHEET-01 step 6).

use crate::storage::chart_read::resolve_chart_data;
use crate::types::{ChartConfig, ChartPosition, Worksheet};
use umya_spreadsheet::structs::drawing::charts::{CategoryAxisData, ChartText, NumericValue, StringReference};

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
    let mut ranges: Vec<String> = Vec::new();
    for spec in &specs {
        if pie_family {
            ranges.push(
                spec.categories_ref
                    .clone()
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
            apply_categories(series, spec);
        }
    }
    umya_sheet.add_chart(chart);
}

fn apply_series_name(
    series: &mut umya_spreadsheet::structs::drawing::charts::AreaChartSeries,
    spec: &SeriesSpec,
) {
    if let Some(name_ref) = spec.name_ref.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        let mut reference = StringReference::default();
        reference.formula_mut().set_address_str(name_ref);
        let mut text = ChartText::default();
        text.set_string_reference(reference);
        series.set_chart_text(text);
        return;
    }
    if let Some(name) = spec.name.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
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

/// Prefers the imported definition's own series references (preserving another
/// sheet, unions and name bindings), then derives canonical references from the
/// table range for UI-created charts.
fn series_specs(config: &ChartConfig, worksheet: &Worksheet) -> Vec<SeriesSpec> {
    if let Some(definition) = config.definition.as_ref() {
        let specs: Vec<SeriesSpec> = definition
            .series
            .iter()
            .enumerate()
            .filter_map(|(index, series)| {
                let values_ref = series
                    .values_ref
                    .clone()
                    .filter(|value| !value.trim().is_empty())
                    .or_else(|| definition.data_range().map(str::to_string))?;
                let fallback_name = config
                    .datasets
                    .get(index)
                    .map(|dataset| dataset.label.clone())
                    .filter(|label| !label.trim().is_empty());
                Some(SeriesSpec {
                    name: series.name.clone().or(fallback_name),
                    name_ref: series.name_ref.clone(),
                    categories_ref: series.categories_ref.clone().or_else(|| {
                        let label = config.label_range.trim();
                        if label.is_empty() {
                            None
                        } else {
                            Some(canonical_reference(worksheet, label))
                        }
                    }),
                    values_ref,
                })
            })
            .collect();
        if !specs.is_empty() {
            return specs;
        }
    }

    let label_range = {
        let trimmed = config.label_range.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    };
    let resolved = resolve_chart_data(
        &config.data_range,
        label_range,
        0,
        std::slice::from_ref(worksheet),
    );
    let specs: Vec<SeriesSpec> = resolved
        .series
        .into_iter()
        .enumerate()
        .filter_map(|(index, series)| {
            let values_ref = series.values_ref?;
            let fallback_name = config
                .datasets
                .get(index)
                .map(|dataset| dataset.label.clone())
                .filter(|label| !label.trim().is_empty());
            Some(SeriesSpec {
                name: series.name.or(fallback_name),
                name_ref: series.name_ref,
                categories_ref: series.categories_ref,
                values_ref,
            })
        })
        .collect();
    if !specs.is_empty() {
        return specs;
    }

    let Some(series) = absolute_range(&config.data_range) else {
        return Vec::new();
    };
    vec![SeriesSpec {
        name: series_title(worksheet, &config.data_range),
        name_ref: None,
        categories_ref: label_range.map(|range| canonical_reference(worksheet, range)),
        values_ref: format!("{}!{series}", quoted_sheet_name(&worksheet.name)),
    }]
}

fn canonical_reference(worksheet: &Worksheet, range: &str) -> String {
    if range.contains('!') {
        return range.replace('$', "").to_string();
    }
    let Some(((start_row, start_col), (end_row, end_col))) =
        botsheet_core::formulas::refs::parse_range_or_single(range)
    else {
        return range.to_string();
    };
    let start = format!("${}${}", column_name(start_col), start_row + 1);
    let end = format!("${}${}", column_name(end_col), end_row + 1);
    let body = if start_row == end_row && start_col == end_col {
        start
    } else {
        format!("{start}:{end}")
    };
    format!("{}!{body}", quoted_sheet_name(&worksheet.name))
}

/// Maps the model's chart name onto umya's chart families.
fn chart_type(name: &str) -> umya_spreadsheet::structs::ChartType {
    use umya_spreadsheet::structs::ChartType;
    match name.trim().to_ascii_lowercase().as_str() {
        "line" | "line_chart" => ChartType::LineChart,
        "pie" | "pie_chart" | "donut" | "doughnut" | "doughnut_chart" => ChartType::DoughnutChart,
        "area" | "area_chart" => ChartType::AreaChart,
        "scatter" | "scatter_chart" => ChartType::ScatterChart,
        "radar" | "radar_chart" => ChartType::RadarChart,
        _ => ChartType::BarChart,
    }
}

/// Converts `B2:B11` into `$B$2:$B$11`, the form a chart series reference needs.
fn absolute_range(range: &str) -> Option<String> {
    let ((start_row, start_col), (end_row, end_col)) =
        botsheet_core::formulas::refs::parse_range_or_single(range)?;
    let start = format!("${}${}", column_name(start_col), start_row + 1);
    let end = format!("${}${}", column_name(end_col), end_row + 1);
    Some(format!("{start}:{end}"))
}

/// Quotes a worksheet name the way a formula reference requires.
fn quoted_sheet_name(name: &str) -> String {
    if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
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

/// Series name comes from the cell just above the first data cell (`GDP`).
fn series_title(worksheet: &Worksheet, data_range: &str) -> Option<String> {
    let ((start_row, start_col), _) =
        botsheet_core::formulas::refs::parse_range_or_single(data_range)?;
    if start_row == 0 {
        return None;
    }
    let key = format!("{},{}", start_row - 1, start_col);
    let title = worksheet.data.get(&key)?.value.clone()?;
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{CellData, ChartDataset, ChartOptions};
    use std::collections::HashMap;
    use std::io::{Cursor, Read};

    fn cell(value: &str) -> CellData {
        CellData {
            value: Some(value.to_string()),
            typed: None,
            formula: None,
            style: None,
            format: None,
            note: None,
            locked: None,
            has_comment: None,
            array_formula_id: None,
        }
    }

    fn chart_worksheet() -> Worksheet {
        let mut data = HashMap::new();
        for (key, value) in [
            ("0,0", "Month"),
            ("0,1", "Sales"),
            ("0,2", "Cost"),
            ("1,0", "Jan"),
            ("1,1", "-40"),
            ("1,2", "5"),
            ("2,0", "Feb"),
            ("2,1", "80"),
            ("2,2", "12"),
        ] {
            data.insert(key.to_string(), cell(value));
        }
        Worksheet {
            name: "Planilha1".to_string(),
            data,
            ..Worksheet::default()
        }
    }

    fn chart_entries(bytes: &[u8]) -> String {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).expect("zip");
        for index in 0..archive.len() {
            let mut file = archive.by_index(index).expect("entry");
            let name = file.name().unwrap_or_default().to_string();
            if name.starts_with("xl/charts/chart") && name.ends_with(".xml") {
                let mut xml = String::new();
                file.read_to_string(&mut xml).expect("chart xml");
                return xml;
            }
        }
        panic!("no chart part written");
    }

    #[test]
    fn regenerated_export_writes_named_series_and_sheet_bindings() {
        let worksheet = chart_worksheet();
        let mut sheet = crate::storage::create_new_spreadsheet("owner");
        sheet.id = "sheet-4214".to_string();
        let mut ws = worksheet.clone();
        ws.charts = Some(vec![ChartConfig {
            id: "chart-1".to_string(),
            chart_type: "bar".to_string(),
            title: "Sales".to_string(),
            data_range: "A1:C3".to_string(),
            label_range: "A2:A3".to_string(),
            position: ChartPosition {
                row: 6,
                col: 1,
                width: 400,
                height: 300,
            },
            options: ChartOptions::default(),
            datasets: vec![
                ChartDataset {
                    label: "Sales".to_string(),
                    data: vec![-40.0, 80.0],
                    color: "#3b82f6".to_string(),
                    background_color: None,
                },
                ChartDataset {
                    label: "Cost".to_string(),
                    data: vec![5.0, 12.0],
                    color: "#ef4444".to_string(),
                    background_color: None,
                },
            ],
            labels: vec!["Jan".to_string(), "Feb".to_string()],
            definition: None,
        }]);
        sheet.worksheets = vec![ws];
        let bytes = crate::storage::convert_to_xlsx(&sheet).expect("export");
        let xml = chart_entries(&bytes);
        assert!(xml.contains("Sales"), "{xml}");
        assert!(xml.contains("Cost"), "{xml}");
        assert!(xml.contains("Planilha1!$B$2:$B$3"), "{xml}");
        assert!(xml.contains("Planilha1!$C$2:$C$3"), "{xml}");
        assert!(xml.contains("Planilha1!$A$2:$A$3"), "{xml}");
    }
}
