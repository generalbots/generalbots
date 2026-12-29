//! Series/cache XML emission for regenerated/edited charts (#4214).
//!
//! Split from `xlsx_chart_emit` to keep both files inside the size ceiling.

use super::xlsx_chart_xml::{escape_xml, series_config_item, SeriesXml};
use crate::storage::chart_read::{resolve_range_labels, resolve_values_checked};
use crate::types::{ChartConfig, ChartOptions, Worksheet};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Bar,
    Line,
    Area,
    Scatter,
    Radar,
    Pie,
    Doughnut,
}

pub(super) fn extra<'a>(options: &'a ChartOptions, key: &str) -> Option<&'a Value> {
    options.extra.get(key)
}

pub(super) fn extra_str<'a>(options: &'a ChartOptions, key: &str) -> Option<&'a str> {
    extra(options, key).and_then(Value::as_str)
        .map(str::trim).filter(|value| !value.is_empty())
}

fn lower_type(chart: &ChartConfig) -> String {
    chart.chart_type.trim().to_ascii_lowercase()
}

pub(super) fn base_kind(chart: &ChartConfig) -> Kind {
    let lower = lower_type(chart);
    match lower.as_str() {
        "line" | "line_chart" => Kind::Line,
        "area" | "area_chart" => Kind::Area,
        "scatter" | "scatter_chart" => Kind::Scatter,
        "radar" | "radar_chart" => Kind::Radar,
        "donut" | "doughnut" | "donut_chart" | "doughnut_chart" => Kind::Doughnut,
        "pie" | "pie_chart" => {
            if chart.definition.as_ref().is_some_and(|d| d.raw_type == "doughnutChart") {
                Kind::Doughnut
            } else {
                Kind::Pie
            }
        }
        "bar" | "column" | "combo" | "clustered-column" | "stacked-column"
        | "clustered-bar" | "stacked-bar" | "waterfall" | "histogram" | "pareto"
        | "box" | "heatmap" | "treemap" | "sunburst" => Kind::Bar,
        _ => match chart.definition.as_ref().map(|d| d.raw_type.as_str()) {
            Some("lineChart") | Some("line3DChart") => Kind::Line,
            Some("areaChart") | Some("area3DChart") => Kind::Area,
            Some("scatterChart") => Kind::Scatter,
            Some("radarChart") => Kind::Radar,
            Some("pieChart") | Some("pie3DChart") => Kind::Pie,
            Some("doughnutChart") | Some("doughnut3DChart") => Kind::Doughnut,
            _ => Kind::Bar,
        },
    }
}

pub(super) fn base_bar_dir(chart: &ChartConfig) -> &'static str {
    let lower = lower_type(chart);
    if lower == "bar" || lower.ends_with("-bar") {
        "bar"
    } else {
        "col"
    }
}

pub(super) fn is_stacked(chart: &ChartConfig) -> bool {
    chart.options.stacked || lower_type(chart).contains("stacked")
}

pub(super) fn series_kind(chart: &ChartConfig, base: Kind, item: Option<&Value>, index: usize) -> Kind {
    if matches!(base, Kind::Pie | Kind::Doughnut) {
        return base;
    }
    let declared = item.and_then(|value| value.get("type"))
        .and_then(Value::as_str).unwrap_or("auto").trim().to_ascii_lowercase();
    match declared.as_str() {
        "line" => Kind::Line,
        "area" => Kind::Area,
        "scatter" => Kind::Scatter,
        "bar" | "column" => Kind::Bar,
        "auto" => {
            if lower_type(chart) == "combo" {
                if index == 0 { Kind::Bar } else { Kind::Line }
            } else {
                base
            }
        }
        _ => base,
    }
}

pub(super) fn series_secondary(chart: &ChartConfig, item: Option<&Value>, index: usize, kind: Kind) -> bool {
    let declared = item.and_then(|value| value.get("axis"))
        .and_then(Value::as_str).unwrap_or("").trim().to_ascii_lowercase();
    if declared == "secondary" {
        return true;
    }
    if declared == "primary" {
        return false;
    }
    lower_type(chart) == "combo" && index > 0 && kind == Kind::Line
}

pub(super) fn data_labels(chart: &ChartConfig) -> bool {
    extra(&chart.options, "dataLabels")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub(super) fn number_format(chart: &ChartConfig) -> Option<&str> {
    extra_str(&chart.options, "numberFormat")
}

fn color_hex(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_start_matches('#');
    let full = if trimmed.len() == 3 {
        trimmed.chars().flat_map(|ch| [ch, ch]).collect::<String>()
    } else {
        trimmed.to_string()
    };
    if full.len() == 6 && full.chars().all(|ch| ch.is_ascii_hexdigit()) {
        Some(full)
    } else {
        None
    }
}

fn sp_pr_xml(color: &str, kind: Kind) -> String {
    let Some(hex) = color_hex(color) else { return String::new(); };
    if matches!(kind, Kind::Bar | Kind::Pie | Kind::Doughnut) {
        format!(
            r#"<c:spPr><a:solidFill><a:srgbClr val="{hex}"/></a:solidFill><a:ln><a:solidFill><a:srgbClr val="{hex}"/></a:solidFill></a:ln></c:spPr>"#
        )
    } else {
        format!(
            r#"<c:spPr><a:ln w="28575"><a:solidFill><a:srgbClr val="{hex}"/></a:solidFill></a:ln></c:spPr>"#
        )
    }
}

pub(super) fn labels_block(show_val: bool, format: Option<&str>) -> String {
    let fmt = format
        .filter(|value| !value.trim().is_empty())
        .map(|value| format!(r#"<c:numFmt formatCode="{}" sourceLinked="0"/>"#, escape_xml(value)))
        .unwrap_or_default();
    format!(
        r#"<c:dLbls>{fmt}<c:showLegendKey val="0"/><c:showVal val="{}"/><c:showCatName val="0"/><c:showSerName val="0"/><c:showPercent val="0"/><c:showBubbleSize val="0"/></c:dLbls>"#,
        if show_val { 1 } else { 0 }
    )
}

pub(super) fn format_number(number: f64) -> String {
    if number == 0.0 { return "0".to_string(); }
    if number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0 {
        return format!("{}", number as i64);
    }
    number.to_string()
}

fn num_cache(reference: &str, values: &[f64], format: &str) -> String {
    let mut cache = format!(
        r#"<c:numCache><c:formatCode>{}</c:formatCode><c:ptCount val="{}"/>"#,
        escape_xml(format),
        values.len()
    );
    for (index, value) in values.iter().enumerate() {
        if value.is_finite() {
            cache.push_str(&format!(
                r#"<c:pt idx="{index}"><c:v>{}</c:v></c:pt>"#,
                format_number(*value)
            ));
        }
    }
    cache.push_str("</c:numCache>");
    format!(
        r#"<c:numRef><c:f>{}</c:f>{cache}</c:numRef>"#,
        escape_xml(reference.trim())
    )
}

fn str_cache(reference: &str, labels: Option<&[String]>) -> String {
    let mut cache = String::new();
    if let Some(labels) = labels {
        cache.push_str(&format!(r#"<c:strCache><c:ptCount val="{}"/>"#, labels.len()));
        for (index, label) in labels.iter().enumerate() {
            cache.push_str(&format!(
                r#"<c:pt idx="{index}"><c:v>{}</c:v></c:pt>"#,
                escape_xml(label)
            ));
        }
        cache.push_str("</c:strCache>");
    }
    format!(
        r#"<c:strRef><c:f>{}</c:f>{cache}</c:strRef>"#,
        escape_xml(reference.trim())
    )
}

pub(super) fn series_xml(
    index: usize,
    spec: &SeriesXml,
    kind: Kind,
    chart: &ChartConfig,
    worksheets: &[Worksheet],
    sheet_index: usize,
) -> String {
    let item = series_config_item(chart, index, &spec.values_ref, spec.name_ref.as_deref());
    let mut out = format!(r#"<c:ser><c:idx val="{index}"/><c:order val="{index}"/>"#);
    if let Some(name_ref) = spec.name_ref.as_deref().filter(|value| !value.trim().is_empty()) {
        let labels = spec.name.as_ref().map(|name| vec![name.clone()]);
        out.push_str(&format!("<c:tx>{}</c:tx>", str_cache(name_ref, labels.as_deref())));
    } else if let Some(name) = spec.name.as_deref().filter(|value| !value.trim().is_empty()) {
        out.push_str(&format!(r#"<c:tx><c:v>{}</c:v></c:tx>"#, escape_xml(name.trim())));
    }
    let color = item.and_then(|value| value.get("color")).and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .or_else(|| chart.datasets.get(index).map(|dataset| dataset.color.as_str()))
        .unwrap_or("");
    out.push_str(&sp_pr_xml(color, kind));
    let series_format = item.and_then(|value| value.get("format")).and_then(Value::as_str)
        .map(str::trim).filter(|value| !value.is_empty());
    if series_format.is_some() {
        out.push_str(&labels_block(data_labels(chart), series_format));
    }
    let categories = spec.categories_ref.as_deref().filter(|value| !value.trim().is_empty());
    let cache_format = series_format.or_else(|| number_format(chart)).unwrap_or("General");
    if matches!(kind, Kind::Scatter) {
        let x_ref = categories.unwrap_or(spec.values_ref.trim());
        let (x_values, _) = resolve_values_checked(x_ref, sheet_index, worksheets);
        let (y_values, _) = resolve_values_checked(&spec.values_ref, sheet_index, worksheets);
        out.push_str(&format!(
            "<c:xVal>{}</c:xVal><c:yVal>{}</c:yVal>",
            num_cache(x_ref, &x_values, cache_format),
            num_cache(&spec.values_ref, &y_values, cache_format)
        ));
    } else {
        if let Some(reference) = categories {
            let labels = resolve_range_labels(reference, sheet_index, worksheets);
            out.push_str(&format!("<c:cat>{}</c:cat>", str_cache(reference, Some(&labels))));
        }
        let (values, _) = resolve_values_checked(&spec.values_ref, sheet_index, worksheets);
        out.push_str(&format!(
            "<c:val>{}</c:val>",
            num_cache(&spec.values_ref, &values, cache_format)
        ));
    }
    out.push_str("</c:ser>");
    out
}
