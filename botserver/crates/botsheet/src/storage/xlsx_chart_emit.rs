//! Option-aware chart XML emission for regenerated/edited chart parts (#4214).
//!
//! The model keeps chart family, grouping, named series order and the advanced
//! picker options (legend, data labels, axis titles/units, per-series
//! styles/axis/format, bounds and missing-value behaviour). This module writes
//! them as valid DrawingML chart XML with resolved caches so Excel/LibreOffice
//! reopen the chart without losing selected options or formula results.

use super::xlsx_chart_series_emit::{
    base_bar_dir, base_kind, data_labels, extra, extra_str, format_number, is_stacked,
    labels_block, number_format, series_kind, series_secondary, series_xml, Kind,
};
use super::xlsx_chart_xml::{escape_xml, series_config_item, SeriesXml};
use crate::types::{ChartConfig, Worksheet};
use serde_json::Value;

const C_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

struct Group {
    kind: Kind,
    secondary: bool,
    bar_dir: &'static str,
    series: Vec<usize>,
}

fn group_series(chart: &ChartConfig, series: &[SeriesXml]) -> Vec<Group> {
    let base = base_kind(chart);
    let mut groups: Vec<Group> = Vec::new();
    for index in 0..series.len() {
        let spec = &series[index];
        let item = series_config_item(chart, index, &spec.values_ref, spec.name_ref.as_deref());
        let kind = series_kind(chart, base, item, index);
        let secondary = series_secondary(chart, item, index, kind);
        let declared = item.and_then(|value| value.get("type"))
            .and_then(Value::as_str).unwrap_or("auto").trim().to_ascii_lowercase();
        let bar_dir = if kind == Kind::Bar {
            match declared.as_str() {
                "bar" => "bar",
                "column" => "col",
                _ => base_bar_dir(chart),
            }
        } else {
            "col"
        };
        if let Some(group) = groups.iter_mut().find(|group| {
            group.kind == kind && group.secondary == secondary && group.bar_dir == bar_dir
        }) {
            group.series.push(index);
        } else {
            groups.push(Group { kind, secondary, bar_dir, series: vec![index] });
        }
    }
    groups
}

fn rich_paragraph(text: &str) -> String {
    format!(
        r#"<c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/><a:t>{}</a:t></a:r></a:p></c:rich></c:tx>"#,
        escape_xml(text)
    )
}

fn axis_title(title: &str) -> String {
    format!(r#"<c:title>{}<c:overlay val="0"/></c:title>"#, rich_paragraph(title))
}

fn disp_units(unit: &str) -> String {
    format!(
        r#"<c:dispUnits><c:custUnit val="1"/><c:dispUnitsLbl><c:layout/>{}</c:dispUnitsLbl></c:dispUnits>"#,
        rich_paragraph(unit)
    )
}

fn scaling_xml(min: Option<f64>, max: Option<f64>) -> String {
    let mut out = String::from(r#"<c:scaling><c:orientation val="minMax"/>"#);
    if let Some(max) = max.filter(|value| value.is_finite()) {
        out.push_str(&format!(r#"<c:max val="{}"/>"#, format_number(max)));
    }
    if let Some(min) = min.filter(|value| value.is_finite()) {
        out.push_str(&format!(r#"<c:min val="{}"/>"#, format_number(min)));
    }
    out.push_str("</c:scaling>");
    out
}

fn axis_bounds(chart: &ChartConfig) -> (Option<f64>, Option<f64>) {
    let read = |key: &str| {
        extra(&chart.options, key).and_then(|value| match value {
            Value::Number(number) => number.as_f64(),
            Value::String(text) => text.trim().parse::<f64>().ok(),
            _ => None,
        })
    };
    (read("min"), read("max"))
}

fn axis_titles(chart: &ChartConfig) -> (Option<&str>, Option<&str>) {
    let x = extra_str(&chart.options, "xTitle")
        .or(chart.options.x_axis_title.as_deref().map(str::trim).filter(|v| !v.is_empty()));
    let y = extra_str(&chart.options, "yTitle")
        .or(chart.options.y_axis_title.as_deref().map(str::trim).filter(|v| !v.is_empty()));
    (x, y)
}

fn missing_value(chart: &ChartConfig) -> &'static str {
    match extra_str(&chart.options, "missing").map(|value| value.to_ascii_lowercase()) {
        Some(value) if value == "zero" => "zero",
        Some(value) if value == "connect" || value == "span" => "span",
        _ => "gap",
    }
}

fn legend_position(chart: &ChartConfig) -> Option<&'static str> {
    if !chart.options.show_legend {
        return None;
    }
    let raw = extra_str(&chart.options, "legend")
        .or(chart.options.legend_position.as_deref().map(str::trim).filter(|v| !v.is_empty()))
        .or_else(|| chart.definition.as_ref().and_then(|d| d.legend_position.as_deref()));
    match raw.map(|value| value.to_ascii_lowercase()).as_deref() {
        Some("none") | Some("hidden") => None,
        Some("top") | Some("t") => Some("t"),
        Some("bottom") | Some("b") => Some("b"),
        Some("left") | Some("l") => Some("l"),
        Some("right") | Some("r") | Some("auto") => Some("r"),
        Some(_) => Some("r"),
        None => Some("r"),
    }
}

fn x_axis_xml(id: u32, cross: u32, scatter: bool, title: Option<&str>, hidden: bool) -> String {
    let title_xml = title.map(axis_title).unwrap_or_default();
    if scatter {
        return format!(
            r#"<c:valAx><c:axId val="{id}"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="{}"/><c:axPos val="b"/>{title_xml}<c:numFmt formatCode="General" sourceLinked="1"/><c:majorTickMark val="out"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="{cross}"/><c:crosses val="autoZero"/><c:crossBetween val="between"/></c:valAx>"#,
            if hidden { 1 } else { 0 }
        );
    }
    format!(
        r#"<c:catAx><c:axId val="{id}"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="{}"/><c:axPos val="b"/>{title_xml}<c:majorTickMark val="out"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="{cross}"/><c:crosses val="autoZero"/><c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/></c:catAx>"#,
        if hidden { 1 } else { 0 }
    )
}

fn y_axis_xml(
    id: u32,
    cross: u32,
    position: &str,
    crosses: &str,
    chart: &ChartConfig,
    secondary_format: Option<&str>,
) -> String {
    let (min, max) = axis_bounds(chart);
    let (_, y_title) = axis_titles(chart);
    let title = if position == "l" {
        y_title.map(axis_title).unwrap_or_default()
    } else {
        String::new()
    };
    let unit = if position == "l" {
        extra_str(&chart.options, "axisUnit").map(disp_units).unwrap_or_default()
    } else {
        String::new()
    };
    let format = secondary_format.or_else(|| number_format(chart)).unwrap_or("General");
    let linked = if format == "General" { 1 } else { 0 };
    let grid = if position == "l" && chart.options.show_grid {
        "<c:majorGridlines/>"
    } else {
        ""
    };
    format!(
        r#"<c:valAx><c:axId val="{id}"/>{scaling}<c:delete val="0"/><c:axPos val="{position}"/>{grid}{title}<c:numFmt formatCode="{}" sourceLinked="{linked}"/><c:majorTickMark val="out"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="{cross}"/><c:crosses val="{crosses}"/><c:crossBetween val="between"/>{unit}</c:valAx>"#,
        escape_xml(format),
        scaling = scaling_xml(min, max),
    )
}

fn extract_hole_size(original: Option<&str>) -> String {
    original
        .and_then(|xml| {
            let start = xml.find("<c:holeSize")?;
            let end = xml[start..].find("/>").map(|offset| start + offset + 2)?;
            Some(xml[start..end].to_string())
        })
        .unwrap_or_else(|| r#"<c:holeSize val="50"/>"#.to_string())
}

pub(super) fn chart_xml(
    chart: &ChartConfig,
    worksheets: &[Worksheet],
    sheet_index: usize,
    series: &[SeriesXml],
    original: Option<&str>,
) -> String {
    let groups = group_series(chart, series);
    let show_labels = data_labels(chart);
    let chart_labels = if show_labels {
        labels_block(true, number_format(chart))
    } else {
        String::new()
    };
    let mut plots = String::new();
    let mut used_primary = false;
    let mut used_secondary = false;
    let mut scatter = false;
    let mut secondary_format: Option<String> = None;
    for group in &groups {
        if !matches!(group.kind, Kind::Pie | Kind::Doughnut) {
            if group.secondary { used_secondary = true; } else { used_primary = true; }
            if group.kind == Kind::Scatter && !group.secondary { scatter = true; }
        }
        if group.secondary && secondary_format.is_none() {
            secondary_format = group.series.iter().find_map(|index| {
                series_config_item(chart, *index, &series[*index].values_ref, series[*index].name_ref.as_deref())
                    .and_then(|item| item.get("format")).and_then(Value::as_str)
                    .map(str::trim).filter(|value| !value.is_empty()).map(str::to_string)
            });
        }
        let (x_id, y_id) = if group.secondary { (3, 4) } else { (1, 2) };
        let body: String = group.series.iter().map(|index| {
            series_xml(*index, &series[*index], group.kind, chart, worksheets, sheet_index)
        }).collect();
        let stacked = is_stacked(chart);
        plots.push_str(&match group.kind {
            Kind::Bar => {
                let overlap = if stacked { r#"<c:overlap val="100"/>"# } else { "" };
                format!(
                    r#"<c:barChart><c:barDir val="{}"/><c:grouping val="{}"/><c:varyColors val="0"/>{body}{chart_labels}<c:gapWidth val="150"/>{overlap}<c:axId val="{x_id}"/><c:axId val="{y_id}"/></c:barChart>"#,
                    group.bar_dir,
                    if stacked { "stacked" } else { "clustered" }
                )
            }
            Kind::Line => format!(
                r#"<c:lineChart><c:grouping val="{}"/><c:varyColors val="0"/>{body}{chart_labels}<c:marker val="1"/><c:axId val="{x_id}"/><c:axId val="{y_id}"/></c:lineChart>"#,
                if stacked { "stacked" } else { "standard" }
            ),
            Kind::Area => format!(
                r#"<c:areaChart><c:grouping val="{}"/><c:varyColors val="0"/>{body}{chart_labels}<c:axId val="{x_id}"/><c:axId val="{y_id}"/></c:areaChart>"#,
                if stacked { "stacked" } else { "standard" }
            ),
            Kind::Scatter => format!(
                r#"<c:scatterChart><c:scatterStyle val="lineMarker"/><c:varyColors val="0"/>{body}{chart_labels}<c:axId val="{x_id}"/><c:axId val="{y_id}"/></c:scatterChart>"#
            ),
            Kind::Radar => format!(
                r#"<c:radarChart><c:radarStyle val="marker"/><c:varyColors val="0"/>{body}{chart_labels}<c:axId val="{x_id}"/><c:axId val="{y_id}"/></c:radarChart>"#
            ),
            Kind::Pie => format!(
                r#"<c:pieChart><c:varyColors val="0"/>{body}</c:pieChart>"#
            ),
            Kind::Doughnut => format!(
                r#"<c:doughnutChart><c:varyColors val="0"/>{body}{}</c:doughnutChart>"#,
                extract_hole_size(original)
            ),
        });
    }
    let has_axes = groups.iter().any(|group| !matches!(group.kind, Kind::Pie | Kind::Doughnut));
    let (x_title, _) = axis_titles(chart);
    let mut axes = String::new();
    if has_axes {
        let secondary_fmt = secondary_format.as_deref();
        if used_primary {
            axes.push_str(&x_axis_xml(1, 2, scatter && groups.iter().all(|g| g.kind == Kind::Scatter), x_title, false));
            axes.push_str(&y_axis_xml(2, 1, "l", "autoZero", chart, None));
        }
        if used_secondary {
            axes.push_str(&x_axis_xml(3, 4, false, None, true));
            axes.push_str(&y_axis_xml(4, 3, "r", "max", chart, secondary_fmt));
        }
    }
    let legend = legend_position(chart)
        .map(|position| format!(
            r#"<c:legend><c:legendPos val="{position}"/><c:overlay val="0"/></c:legend>"#
        ))
        .unwrap_or_default();
    let title = if chart.title.trim().is_empty() {
        r#"<c:autoTitleDeleted val="1"/>"#.to_string()
    } else {
        format!(
            r#"<c:title>{}<c:overlay val="0"/></c:title><c:autoTitleDeleted val="0"/>"#,
            rich_paragraph(chart.title.trim())
        )
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><c:chartSpace xmlns:c="{C_NS}" xmlns:a="{A_NS}" xmlns:r="{R_NS}"><c:roundedCorners val="0"/><c:chart>{title}<c:plotArea><c:layout/>{plots}{axes}</c:plotArea>{legend}<c:plotVisOnly val="1"/><c:dispBlanksAs val="{}"/></c:chart></c:chartSpace>"#,
        missing_value(chart)
    )
}
