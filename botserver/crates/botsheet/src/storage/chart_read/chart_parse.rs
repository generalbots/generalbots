//! Chart XML parsing (split from `chart_read` to respect the file-size ceiling).
//!
//! Walks a `xl/charts/chartN.xml` part and rebuilds the chart type, title,
//! legend position and series references into a [`ParsedChart`], which the
//! orchestrator then resolves against worksheet cell values.

use quick_xml::events::Event;

use super::{attr_value, local_name};

pub(crate) struct ParsedSeries {
    /// Literal name (`<c:tx><c:v>`) when the series names itself inline.
    pub(crate) name: String,
    /// Reference the series name is read from (`<c:tx><c:strRef><c:f>`).
    pub(crate) name_ref: String,
    /// Category reference (`<c:cat><c:strRef|numRef><c:f>`).
    pub(crate) cat_ref: String,
    /// Value reference (`<c:val><c:numRef|strRef><c:f>`).
    pub(crate) val_ref: String,
    /// Literal category points (`<c:cat><c:strLit>`).
    pub(crate) literal_categories: Vec<String>,
    /// Literal value points (`<c:val><c:numLit>`).
    pub(crate) literal_values: Vec<f64>,
}

pub(crate) struct ParsedChart {
    /// OOXML element as written (e.g. `barChart`).
    pub(crate) raw_type: String,
    /// Model family (`bar`, `line`, `pie`).
    pub(crate) chart_type: String,
    pub(crate) title: String,
    pub(crate) legend_pos: Option<String>,
    pub(crate) series: Vec<ParsedSeries>,
    /// Axis parts are present (`<c:catAx>`, `<c:valAx>`, `<c:dateAx>`).
    pub(crate) has_axes: bool,
    /// Data labels are present (`<c:dLbls>`).
    pub(crate) has_data_labels: bool,
    /// Shape/fill/text styling is present (`<c:spPr>`, `<c:txPr>`).
    pub(crate) has_style: bool,
}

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

/// Returns the series that owns the current element path, when there is one.
fn current_series<'a>(
    chart: &'a mut ParsedChart,
    stack: &[Vec<u8>],
) -> Option<&'a mut ParsedSeries> {
    // Series elements are siblings, never nested. The active series is the
    // most recently opened one, not index 0 for every sibling (which merged
    // multi-series chart references into the first series).
    if !stack.iter().any(|s| s.as_slice() == b"ser") {
        return None;
    }
    chart.series.last_mut()
}

/// Records decoded text against the title, a series reference or a literal
/// point, based on the current element path.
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
        b"barChart"
            | b"lineChart"
            | b"pieChart"
            | b"scatterChart"
            | b"doughnutChart"
            | b"areaChart"
            | b"radarChart"
            | b"bar3DChart"
            | b"line3DChart"
            | b"pie3DChart"
            | b"colChart"
            | b"col3DChart"
            | b"area3DChart"
            | b"doughnut3DChart"
    )
}

fn is_axis(name: &[u8]) -> bool {
    matches!(name, b"catAx" | b"valAx" | b"dateAx" | b"serAx")
}

/// Parses a chart part into type/title/legend/series references.
pub(crate) fn parse_chart(xml: &[u8]) -> ParsedChart {
    let mut chart = ParsedChart {
        raw_type: "barChart".to_string(),
        chart_type: "bar".to_string(),
        title: String::new(),
        legend_pos: None,
        series: Vec::new(),
        has_axes: false,
        has_data_labels: false,
        has_style: false,
    };

    let mut reader = quick_xml::Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut stack: Vec<Vec<u8>> = Vec::new();
    let mut in_title = false;
    let mut chart_type_seen = false;
    let mut title_text = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name_q = e.name();
                let name = local_name(name_q.as_ref());
                match name {
                    b"title" => in_title = true,
                    b"ser" => chart.series.push(ParsedSeries {
                        name: String::new(),
                        name_ref: String::new(),
                        cat_ref: String::new(),
                        val_ref: String::new(),
                        literal_categories: Vec::new(),
                        literal_values: Vec::new(),
                    }),
                    b"dLbls" => chart.has_data_labels = true,
                    b"spPr" | b"txPr" => chart.has_style = true,
                    _ => {}
                }
                if is_axis(name) {
                    chart.has_axes = true;
                }
                if !chart_type_seen && is_chart_type(name) {
                    // Remember the first chart-type element (it lives inside
                    // `<c:plotArea>`, beside the axes).
                    chart_type_seen = true;
                    chart.raw_type = String::from_utf8_lossy(name).to_string();
                    chart.chart_type = map_chart_type(name).to_string();
                }
                stack.push(name.to_vec());
            }
            Ok(Event::Empty(ref e)) => {
                let name_q = e.name();
                let name = local_name(name_q.as_ref());
                if name == b"legendPos" {
                    for attr in e.attributes().flatten() {
                        if local_name(attr.key.as_ref()) == b"val" {
                            chart.legend_pos = Some(attr_value(&attr));
                        }
                    }
                }
                if is_axis(name) {
                    chart.has_axes = true;
                }
                match name {
                    b"dLbls" => chart.has_data_labels = true,
                    b"spPr" | b"txPr" => chart.has_style = true,
                    _ => {}
                }
            }
            Ok(Event::Text(ref t)) => {
                let text = t.xml10_content();
                append_text(&mut chart, &stack, in_title, &mut title_text, &text);
            }
            Ok(Event::GeneralRef(ref reference)) => {
                let raw = format!("&{};", reference.as_ref());
                if let Ok(text) = quick_xml::escape::unescape(&raw) {
                    append_text(&mut chart, &stack, in_title, &mut title_text, &text);
                }
            }
            Ok(Event::End(ref e)) => {
                let name_q = e.name();
                let name = local_name(name_q.as_ref());
                if name == b"title" {
                    in_title = false;
                }
                stack.pop();
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    chart.title = title_text.trim().to_string();
    chart
}
