//! Parsed chart state and option attributes (#4214), split from `chart_parse`.

use quick_xml::events::BytesStart;

use super::{attr_value, local_name};

pub(crate) struct ParsedSeries {
    pub(crate) name: String,
    pub(crate) name_ref: String,
    pub(crate) cat_ref: String,
    pub(crate) val_ref: String,
    pub(crate) literal_categories: Vec<String>,
    pub(crate) literal_values: Vec<f64>,
    pub(crate) color: Option<String>,
    pub(crate) format: Option<String>,
    pub(crate) series_type: String,
    pub(crate) secondary_axis: bool,
}

pub(crate) struct ParsedGroup {
    pub(crate) kind: String,
    pub(crate) series_start: usize,
    pub(crate) series_end: usize,
    pub(crate) ax_ids: Vec<u32>,
}

pub(crate) struct ParsedChart {
    pub(crate) raw_type: String,
    pub(crate) chart_type: String,
    pub(crate) title: String,
    pub(crate) legend_pos: Option<String>,
    pub(crate) series: Vec<ParsedSeries>,
    pub(crate) groups: Vec<ParsedGroup>,
    pub(crate) has_axes: bool,
    pub(crate) has_data_labels: bool,
    pub(crate) has_style: bool,
    pub(crate) bar_dir: Option<String>,
    pub(crate) grouping: Option<String>,
    pub(crate) bar_grouping: Option<String>,
    pub(crate) data_labels_show: bool,
    pub(crate) x_title: Option<String>,
    pub(crate) y_title: Option<String>,
    pub(crate) axis_unit: Option<String>,
    pub(crate) axis_format: Option<String>,
    pub(crate) disp_blanks: Option<String>,
    pub(crate) axis_min: Option<f64>,
    pub(crate) axis_max: Option<f64>,
    pub(crate) show_grid: bool,
    pub(crate) secondary_axes: Vec<u32>,
}

impl ParsedChart {
    pub(super) fn empty() -> Self {
        Self {
            raw_type: "barChart".to_string(),
            chart_type: "bar".to_string(),
            title: String::new(),
            legend_pos: None,
            series: Vec::new(),
            groups: Vec::new(),
            has_axes: false,
            has_data_labels: false,
            has_style: false,
            bar_dir: None,
            grouping: None,
            bar_grouping: None,
            data_labels_show: false,
            x_title: None,
            y_title: None,
            axis_unit: None,
            axis_format: None,
            disp_blanks: None,
            axis_min: None,
            axis_max: None,
            show_grid: false,
            secondary_axes: Vec::new(),
        }
    }
}

fn tag_attr(event: &BytesStart<'_>, key: &[u8]) -> Option<String> {
    event.attributes().flatten().find_map(|attr| {
        (local_name(attr.key.as_ref()) == key).then(|| attr_value(&attr))
    })
}

fn remember_series_style(chart: &mut ParsedChart, stack: &[Vec<u8>], event: &BytesStart<'_>) {
    if let Some(hex) = tag_attr(event, b"val") {
        if stack.iter().any(|s| s.as_slice() == b"ser")
            && stack.iter().any(|s| s.as_slice() == b"spPr")
        {
            if let Some(series) = chart.series.last_mut() {
                series.color = Some(format!("#{}", hex.trim_start_matches('#')));
            }
        }
    }
}

fn is_bar_plot_name(name: &[u8]) -> bool {
    matches!(name, b"barChart" | b"bar3DChart" | b"colChart" | b"col3DChart")
}

fn is_bar_group_kind(kind: &str) -> bool {
    matches!(kind, "barChart" | "bar3DChart" | "colChart" | "col3DChart")
}

pub(super) fn apply_attributes(
    chart: &mut ParsedChart,
    stack: &[Vec<u8>],
    name: &[u8],
    event: &BytesStart<'_>,
    current_axis: Option<&'static str>,
    current_plot: bool,
    current_ax_id: &mut Option<u32>,
    plot_ax_ids: &mut Vec<u32>,
) {
    let in_bar_plot = stack.iter().any(|item| is_bar_plot_name(item));
    match name {
        b"legendPos" => chart.legend_pos = tag_attr(event, b"val"),
        b"barDir" if in_bar_plot => {
            if chart.bar_dir.is_none() {
                chart.bar_dir = tag_attr(event, b"val");
            }
        }
        b"grouping" if in_bar_plot => {
            if chart.bar_grouping.is_none() {
                chart.bar_grouping = tag_attr(event, b"val");
            }
        }
        b"grouping" => {
            if chart.grouping.is_none() {
                chart.grouping = tag_attr(event, b"val");
            }
        }
        b"showVal" => {
            if tag_attr(event, b"val").as_deref() == Some("1") {
                chart.data_labels_show = true;
            }
        }
        b"dispBlanksAs" => chart.disp_blanks = tag_attr(event, b"val"),
        b"numFmt" => {
            if let Some(code) = tag_attr(event, b"formatCode") {
                if current_axis.is_some() {
                    let secondary = (*current_ax_id)
                        .is_some_and(|id| chart.secondary_axes.contains(&id));
                    if !secondary {
                        chart.axis_format = Some(code);
                    }
                } else if stack.iter().any(|s| s.as_slice() == b"ser") {
                    if let Some(series) = chart.series.last_mut() {
                        series.format = Some(code);
                    }
                }
            }
        }
        b"srgbClr" => remember_series_style(chart, stack, event),
        b"axId" => {
            if let Some(value) = tag_attr(event, b"val").and_then(|v| v.parse::<u32>().ok()) {
                if current_axis.is_some() {
                    *current_ax_id = Some(value);
                } else if current_plot {
                    plot_ax_ids.push(value);
                }
            }
        }
        b"axPos" => {
            if current_axis == Some("val") && tag_attr(event, b"val").as_deref() == Some("r") {
                if let Some(id) = *current_ax_id {
                    chart.secondary_axes.push(id);
                }
            }
        }
        b"min" | b"max" => {
            if current_axis == Some("val") && stack.iter().any(|s| s.as_slice() == b"scaling") {
                if let Some(value) = tag_attr(event, b"val").and_then(|v| v.parse::<f64>().ok()) {
                    if name == b"min" { chart.axis_min = Some(value); }
                    else { chart.axis_max = Some(value); }
                }
            }
        }
        b"majorGridlines" => {
            if current_axis == Some("val") {
                chart.show_grid = true;
            }
        }
        _ => {}
    }
}

fn advanced_hint(chart: &ParsedChart) -> bool {
    chart.groups.len() > 1
        || chart.data_labels_show
        || chart.x_title.is_some()
        || chart.y_title.is_some()
        || chart.axis_unit.is_some()
        || chart.axis_format.as_deref().is_some_and(|value| !value.eq_ignore_ascii_case("General"))
        || chart.disp_blanks.as_deref().is_some_and(|value| value != "gap")
        || chart.axis_min.is_some()
        || chart.axis_max.is_some()
        || !chart.secondary_axes.is_empty()
        || chart.series.iter().any(|series| series.color.is_some() || series.format.is_some())
}

pub(super) fn finalize(chart: &mut ParsedChart, title_text: String, unit_text: String) {
    chart.title = title_text.trim().to_string();
    let unit = unit_text.trim();
    if !unit.is_empty() {
        chart.axis_unit = Some(unit.to_string());
    }
    for group in &chart.groups {
        let dir = chart.bar_dir.as_deref().unwrap_or("col");
        let series_type = match group.kind.as_str() {
            "barChart" | "bar3DChart" | "colChart" | "col3DChart" => {
                if dir == "bar" { "bar" } else { "column" }
            }
            "lineChart" | "line3DChart" => "line",
            "areaChart" | "area3DChart" => "area",
            "scatterChart" => "scatter",
            _ => "auto",
        };
        let secondary = group.ax_ids.iter().any(|id| chart.secondary_axes.contains(id));
        for index in group.series_start..group.series_end {
            if let Some(series) = chart.series.get_mut(index) {
                series.series_type = series_type.to_string();
                series.secondary_axis = secondary;
            }
        }
    }
    if let Some(group) = chart.groups.iter().find(|group| is_bar_group_kind(&group.kind)) {
        if !is_bar_group_kind(&chart.raw_type) {
            chart.raw_type = group.kind.clone();
        }
        chart.grouping = chart.bar_grouping.clone();
    }
    let bar_family = is_bar_group_kind(&chart.raw_type);
    if bar_family {
        chart.chart_type = "bar".to_string();
        let dir = chart.bar_dir.as_deref().unwrap_or("col");
        let stacked = matches!(
            chart.grouping.as_deref(),
            Some("stacked") | Some("percentStacked")
        );
        if stacked {
            chart.chart_type = if dir == "bar" { "stacked-bar" } else { "stacked-column" }.to_string();
        } else if (advanced_hint(chart) || chart.groups.len() > 1)
            && matches!(chart.grouping.as_deref(), None | Some("clustered"))
        {
            chart.chart_type = if dir == "bar" { "clustered-bar" } else { "clustered-column" }.to_string();
        }
    } else if chart.groups.len() > 1 {
        chart.chart_type = "combo".to_string();
    }
}
