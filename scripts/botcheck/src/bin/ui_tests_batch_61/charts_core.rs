use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(crate) struct Series {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) values: Vec<f64>,
    pub(crate) color: String,
    pub(crate) axis: String,
}

#[derive(Clone, Debug)]
pub(crate) struct Chart {
    pub(crate) id: String,
    pub(crate) slide_index: f64,
    pub(crate) chart_type: String,
    pub(crate) categories: Vec<String>,
    pub(crate) series: Vec<Series>,
    pub(crate) title: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TranslateMode {
    Default,
    ValueLabelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mount {
    None,
    Host,
    Body,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Active {
    None,
    Body,
    Trigger,
    Input(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum InputKind {
    SeriesName(usize),
    CategoryName(usize),
    Value(usize, usize),
}

#[derive(Clone, Debug)]
pub(crate) struct InputState {
    pub(crate) value: String,
    pub(crate) selection_start: usize,
    pub(crate) selection_end: usize,
    pub(crate) mounted: bool,
    pub(crate) aria_label: String,
    pub(crate) kind: InputKind,
}

#[derive(Clone, Debug)]
pub(crate) struct Preview {
    pub(crate) frame_id: usize,
    pub(crate) svg_id: usize,
    pub(crate) legend: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct GridLayout {
    pub(crate) series_inputs: Vec<(usize, usize)>,
    pub(crate) category_inputs: Vec<usize>,
    pub(crate) value_inputs: Vec<Vec<usize>>,
}

#[derive(Clone, Debug)]
pub(crate) struct Step {
    pub(crate) ch: char,
    pub(crate) focus_ok: bool,
    pub(crate) mounted_ok: bool,
    pub(crate) caret_ok: bool,
    pub(crate) selection_start: usize,
    pub(crate) selection_end: usize,
    pub(crate) caret: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct TypeReport {
    pub(crate) value: String,
    pub(crate) caret: usize,
    pub(crate) steps: Vec<Step>,
}

pub(crate) struct DialogState {
    pub(crate) grid: GridLayout,
    pub(crate) inputs: BTreeMap<usize, InputState>,
    pub(crate) sections: usize,
    pub(crate) frame: Preview,
    pub(crate) working: Chart,
    pub(crate) existing_id: Option<String>,
    pub(crate) footer_keys: Vec<String>,
}

pub(crate) fn default_chart(slide_index: f64) -> Chart {
    Chart {
        id: String::new(),
        slide_index,
        chart_type: "column".to_string(),
        categories: vec!["Q1".to_string(), "Q2".to_string(), "Q3".to_string()],
        series: vec![Series {
            id: "s1".to_string(),
            name: "Series 1".to_string(),
            values: vec![12.0, 19.0, 15.0],
            color: String::new(),
            axis: "primary".to_string(),
        }],
        title: String::new(),
    }
}

pub(crate) fn parse_num(value: &str) -> f64 {
    match value.trim().parse::<f64>() {
        Ok(number) if number.is_finite() => number,
        _ => 0.0,
    }
}

pub(crate) fn format_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

pub(crate) fn translate(
    pub(crate) mode: TranslateMode,
    pub(crate) seen: &mut Vec<String>,
    pub(crate) key: &str,
    pub(crate) fallback: &str,
    pub(crate) params: &[(&str, String)],
) -> String {
    seen.push(key.to_string());
    let mut out = match mode {
        TranslateMode::Default => fallback.to_string(),
        TranslateMode::ValueLabelled => {
            if key == "slides-charts-value-labelled" {
                format!("LOC {fallback}")
            } else {
                fallback.to_string()
            }
        }
    };
    for (name, value) in params {
        out = out.replace(&format!("{{ {name} }}"), value);
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

pub(crate) fn series_label(mode: TranslateMode, seen: &mut Vec<String>, working: &Chart, index: usize) -> String {
    let raw = match working.series.get(index) {
        Some(series) => series.name.trim().to_string(),
        None => String::new(),
    };
    if !raw.is_empty() {
        return raw;
    }
    let base = translate(mode, seen, "slides-charts-series", "Series", &[]);
    format!("{base} {}", index + 1)
}

pub(crate) fn category_label(mode: TranslateMode, seen: &mut Vec<String>, working: &Chart, index: usize) -> String {
    let raw = match working.categories.get(index) {
        Some(category) => category.trim().to_string(),
        None => String::new(),
    };
    if !raw.is_empty() {
        return raw;
    }
    let base = translate(mode, seen, "slides-charts-category", "Category", &[]);
    format!("{base} {}", index + 1)
}

pub(crate) fn value_label(
    pub(crate) mode: TranslateMode,
    pub(crate) seen: &mut Vec<String>,
    pub(crate) working: &Chart,
    pub(crate) row: usize,
    pub(crate) series_index: usize,
) -> String {
    let series = series_label(mode, seen, working, series_index);
    let category = category_label(mode, seen, working, row);
    let params = [("series", series), ("category", category)];
    translate(
        mode,
        seen,
        "slides-charts-value-labelled",
        "Value for { $series }, { $category }",
        &params,
    )
}

pub(crate) fn sync_labels(mode: TranslateMode, seen: &mut Vec<String>, dialog: &mut DialogState) {
    let working = dialog.working.clone();
    for input in dialog.inputs.values_mut() {
        if !input.mounted {
            continue;
        }
        input.aria_label = match &input.kind {
            InputKind::SeriesName(index) => translate(
                mode,
                seen,
                "slides-charts-series-name-n",
                "Series { $n } name",
                &[("n", (index + 1).to_string())],
            ),
            InputKind::CategoryName(index) => translate(
                mode,
                seen,
                "slides-charts-category-n",
                "Category { $n }",
                &[("n", (index + 1).to_string())],
            ),
            InputKind::Value(row, series_index) => {
                value_label(mode, seen, &working, *row, *series_index)
            }
        };
    }
}

