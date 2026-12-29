//! Chart XML parsing (split from `chart_read` to respect the file-size ceiling).
//!
//! Walks a `xl/charts/chartN.xml` part and rebuilds the chart type, title,
//! legend, series references and advanced presentation options (grouping/bar
//! direction, labels, axis titles/units, series styles, secondary axes).

use quick_xml::events::Event;

use super::{local_name, ParsedChart};

fn map_chart_type(name: &[u8]) -> &'static str {
    match name {
        b"pieChart" | b"pie3DChart" | b"doughnutChart" | b"doughnut3DChart" => "pie",
        b"lineChart" | b"line3DChart" | b"scatterChart" | b"areaChart" | b"area3DChart" => "line",
        b"barChart" | b"bar3DChart" | b"colChart" | b"col3DChart" | b"radarChart" => "bar",
        _ => "bar",
    }
}

fn stack_ends_with(stack: &[Vec<u8>], expected: &[&[u8]]) -> bool {
    if stack.len() < expected.len() {
        return false;
    }
    let start = stack.len() - expected.len();
    expected
        .iter()
        .enumerate()
        .all(|(i, exp)| stack[start + i].as_slice() == *exp)
}

fn current_series<'a>(
    chart: &'a mut ParsedChart,
    stack: &[Vec<u8>],
) -> Option<&'a mut super::ParsedSeries> {
    if !stack.iter().any(|s| s.as_slice() == b"ser") {
        return None;
    }
    chart.series.last_mut()
}

fn append_text(
    chart: &mut ParsedChart,
    stack: &[Vec<u8>],
    in_title: bool,
    title_text: &mut String,
    text: &str,
) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    if in_title
        && !stack.iter().any(|s| s.as_slice() == b"plotArea")
        && stack_ends_with(stack, &[b"title", b"tx", b"rich", b"p", b"r", b"t"])
    {
        title_text.push_str(text);
        return;
    }
    let target = if stack_ends_with(stack, &[b"ser", b"tx", b"strRef", b"f"]) {
        Target::NameRef
    } else if stack_ends_with(stack, &[b"ser", b"tx", b"v"]) {
        Target::Name
    } else if stack_ends_with(stack, &[b"ser", b"cat", b"strRef", b"f"])
        || stack_ends_with(stack, &[b"ser", b"cat", b"numRef", b"f"])
        || stack_ends_with(stack, &[b"ser", b"xVal", b"numRef", b"f"])
        || stack_ends_with(stack, &[b"ser", b"xVal", b"strRef", b"f"])
    {
        Target::CatRef
    } else if stack_ends_with(stack, &[b"ser", b"cat", b"strLit", b"pt", b"v"])
        || stack_ends_with(stack, &[b"ser", b"cat", b"numLit", b"pt", b"v"])
        || stack_ends_with(stack, &[b"ser", b"xVal", b"numLit", b"pt", b"v"])
    {
        Target::LiteralCategory
    } else if stack_ends_with(stack, &[b"ser", b"val", b"numRef", b"f"])
        || stack_ends_with(stack, &[b"ser", b"val", b"strRef", b"f"])
        || stack_ends_with(stack, &[b"ser", b"yVal", b"numRef", b"f"])
        || stack_ends_with(stack, &[b"ser", b"yVal", b"strRef", b"f"])
    {
        Target::ValRef
    } else if stack_ends_with(stack, &[b"ser", b"val", b"numLit", b"pt", b"v"])
        || stack_ends_with(stack, &[b"ser", b"yVal", b"numLit", b"pt", b"v"])
    {
        Target::LiteralValue
    } else {
        return;
    };
    let Some(series) = current_series(chart, stack) else {
        return;
    };
    match target {
        Target::NameRef => series.name_ref.push_str(text),
        Target::Name => series.name.push_str(text),
        Target::CatRef => series.cat_ref.push_str(text),
        Target::ValRef => series.val_ref.push_str(text),
        Target::LiteralCategory => series.literal_categories.push(text.to_string()),
        Target::LiteralValue => {
            if let Ok(value) = text.parse::<f64>() {
                series.literal_values.push(value);
            }
        }
    }
}

enum Target {
    Name,
    NameRef,
    CatRef,
    ValRef,
    LiteralCategory,
    LiteralValue,
}

fn is_chart_type(name: &[u8]) -> bool {
    matches!(
        name,
        b"barChart" | b"lineChart" | b"pieChart" | b"scatterChart" | b"doughnutChart"
            | b"areaChart" | b"radarChart" | b"bar3DChart" | b"line3DChart" | b"pie3DChart"
            | b"colChart" | b"col3DChart" | b"area3DChart" | b"doughnut3DChart"
    )
}

fn is_axis(name: &[u8]) -> bool {
    matches!(name, b"catAx" | b"valAx" | b"dateAx" | b"serAx")
}

/// Parses a chart part into type/title/legend/series references and options.
pub(crate) fn parse_chart(xml: &[u8]) -> ParsedChart {
    use super::chart_parse_state::{apply_attributes, finalize, ParsedGroup};

    let mut chart = ParsedChart::empty();
    let mut reader = quick_xml::Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut stack: Vec<Vec<u8>> = Vec::new();
    let mut in_title = false;
    let mut in_axis_title = false;
    let mut axis_title_text = String::new();
    let mut axis_unit_text = String::new();
    let mut chart_type_seen = false;
    let mut title_text = String::new();
    let mut current_plot: Option<String> = None;
    let mut plot_series_start = 0usize;
    let mut plot_ax_ids: Vec<u32> = Vec::new();
    let mut current_axis: Option<&'static str> = None;
    let mut current_ax_id: Option<u32> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name_q = e.name();
                let name = local_name(name_q.as_ref());
                let local = String::from_utf8_lossy(name).to_string();
                if is_chart_type(name) {
                    if !chart_type_seen {
                        chart_type_seen = true;
                        chart.raw_type = local.clone();
                        chart.chart_type = map_chart_type(name).to_string();
                    }
                    current_plot = Some(local);
                    plot_series_start = chart.series.len();
                    plot_ax_ids.clear();
                }
                match name {
                    b"title" => {
                        in_title = true;
                        if current_axis.is_some() {
                            in_axis_title = true;
                            axis_title_text.clear();
                        }
                    }
                    b"ser" => chart.series.push(super::ParsedSeries {
                        name: String::new(),
                        name_ref: String::new(),
                        cat_ref: String::new(),
                        val_ref: String::new(),
                        literal_categories: Vec::new(),
                        literal_values: Vec::new(),
                        color: None,
                        format: None,
                        series_type: String::new(),
                        secondary_axis: false,
                    }),
                    b"dLbls" => chart.has_data_labels = true,
                    b"spPr" | b"txPr" => chart.has_style = true,
                    _ => {}
                }
                apply_attributes(
                    &mut chart,
                    &stack,
                    name,
                    e,
                    current_axis,
                    current_plot.is_some(),
                    &mut current_ax_id,
                    &mut plot_ax_ids,
                );
                if is_axis(name) {
                    chart.has_axes = true;
                    current_axis = Some(if name == b"valAx" { "val" } else { "x" });
                    current_ax_id = None;
                }
                stack.push(name.to_vec());
            }
            Ok(Event::Empty(ref e)) => {
                let name_q = e.name();
                let name = local_name(name_q.as_ref());
                match name {
                    b"dLbls" => chart.has_data_labels = true,
                    b"spPr" | b"txPr" => chart.has_style = true,
                    _ => {}
                }
                apply_attributes(
                    &mut chart,
                    &stack,
                    name,
                    e,
                    current_axis,
                    current_plot.is_some(),
                    &mut current_ax_id,
                    &mut plot_ax_ids,
                );
                if is_axis(name) {
                    chart.has_axes = true;
                }
            }
            Ok(Event::Text(ref t)) => {
                let text = t.xml10_content();
                if in_axis_title && stack_ends_with(&stack, &[b"p", b"r", b"t"]) {
                    axis_title_text.push_str(text.trim());
                } else if stack.iter().any(|s| s.as_slice() == b"dispUnitsLbl")
                    && stack_ends_with(&stack, &[b"p", b"r", b"t"])
                {
                    axis_unit_text.push_str(text.trim());
                } else {
                    append_text(&mut chart, &stack, in_title, &mut title_text, &text);
                }
            }
            Ok(Event::GeneralRef(ref reference)) => {
                let raw = format!("&{};", reference.as_ref());
                if let Ok(text) = quick_xml::escape::unescape(&raw) {
                    if in_axis_title && stack_ends_with(&stack, &[b"p", b"r", b"t"]) {
                        axis_title_text.push_str(text.trim());
                    } else {
                        append_text(&mut chart, &stack, in_title, &mut title_text, &text);
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let name_q = e.name();
                let name = local_name(name_q.as_ref());
                if name == b"title" {
                    if in_axis_title {
                        let trimmed = axis_title_text.trim().to_string();
                        if !trimmed.is_empty() {
                            if current_axis == Some("val") {
                                chart.y_title = Some(trimmed);
                            } else {
                                chart.x_title = Some(trimmed);
                            }
                        }
                        in_axis_title = false;
                        axis_title_text.clear();
                    }
                    in_title = false;
                }
                if is_chart_type(name) {
                    let kind = String::from_utf8_lossy(name).to_string();
                    if current_plot.as_deref() == Some(kind.as_str()) {
                        chart.groups.push(ParsedGroup {
                            kind,
                            series_start: plot_series_start,
                            series_end: chart.series.len(),
                            ax_ids: std::mem::take(&mut plot_ax_ids),
                        });
                        current_plot = None;
                    }
                }
                if is_axis(name) {
                    current_axis = None;
                    current_ax_id = None;
                }
                stack.pop();
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    finalize(&mut chart, title_text, axis_unit_text);
    chart
}
