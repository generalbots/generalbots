use std::collections::BTreeMap;

#[derive(Clone)]
enum Cell {
    Text(String),
    Number(f64),
}

#[derive(Clone, Debug, PartialEq)]
struct Series {
    label: String,
    data: Vec<Option<f64>>,
}

#[derive(Clone, Debug)]
struct Bound {
    labels: Vec<String>,
    series: Vec<Series>,
}

fn format_number(value: f64) -> String {
    if !value.is_finite() {
        return "NaN".to_string();
    }
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        value.to_string()
    }
}

fn parse_ref(text: &str) -> Option<(usize, usize)> {
    let cleaned = text.replace('$', "").trim().to_ascii_uppercase();
    let split = cleaned.find(|ch: char| ch.is_ascii_digit())?;
    if split == 0 || split > 3 {
        return None;
    }
    let letters = &cleaned[..split];
    let digits = &cleaned[split..];
    if digits.is_empty() || !digits.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let mut col = 0usize;
    for ch in letters.chars() {
        if !ch.is_ascii_uppercase() {
            return None;
        }
        col = col * 26 + (ch as usize - 64);
    }
    let row = digits.parse::<usize>().ok()?;
    if row < 1 || col > 16384 {
        return None;
    }
    Some((row - 1, col - 1))
}

fn parse_range(text: &str) -> Option<((usize, usize), (usize, usize))> {
    let refs: Vec<&str> = text.trim().split(':').collect();
    if refs.len() != 2 {
        return None;
    }
    let start = parse_ref(refs[0])?;
    let end = parse_ref(refs[1])?;
    Some((
        (start.0.min(end.0), start.1.min(end.1)),
        (start.0.max(end.0), start.1.max(end.1)),
    ))
}

fn cell_value(cells: &BTreeMap<(usize, usize), Cell>, row: usize, col: usize) -> String {
    match cells.get(&(row, col)) {
        Some(Cell::Text(text)) => text.clone(),
        Some(Cell::Number(number)) => format_number(*number),
        None => String::new(),
    }
}

fn is_numeric(raw: &str) -> bool {
    !raw.is_empty() && raw.parse::<f64>().is_ok()
}

fn bind_single_range(cells: &BTreeMap<(usize, usize), Cell>, text: &str) -> Bound {
    let range = match parse_range(text) {
        Some(value) => value,
        None => {
            return Bound {
                labels: Vec::new(),
                series: Vec::new(),
            }
        }
    };
    let (start, end) = range;
    let label_column_is_data = if start.1 == end.1 {
        true
    } else {
        (start.0..=end.0).all(|row| {
            let value = cell_value(cells, row, start.1);
            value.is_empty() || is_numeric(&value)
        })
    };
    let first_data_col = if label_column_is_data {
        start.1
    } else {
        start.1 + 1
    };
    if first_data_col > end.1 {
        return Bound {
            labels: Vec::new(),
            series: Vec::new(),
        };
    }
    let first_row_has_header = (first_data_col..=end.1).any(|col| {
        let value = cell_value(cells, start.0, col);
        !value.is_empty() && !is_numeric(&value)
    });
    let first_data_row = start.0 + usize::from(first_row_has_header);
    let mut labels = Vec::new();
    let mut rows: Vec<Vec<Option<f64>>> = Vec::new();
    for row in first_data_row..=end.0 {
        if label_column_is_data {
            labels.push((row + 1).to_string());
        } else {
            let raw = cell_value(cells, row, start.1);
            labels.push(if raw.is_empty() {
                (row + 1).to_string()
            } else {
                raw
            });
        }
        let mut values = Vec::new();
        for col in first_data_col..=end.1 {
            let raw = cell_value(cells, row, col);
            let numeric = raw.parse::<f64>().ok().filter(|value| value.is_finite());
            values.push(if raw.is_empty() { None } else { numeric });
        }
        rows.push(values);
    }
    let mut series = Vec::new();
    for col in first_data_col..=end.1 {
        let header = if first_row_has_header {
            cell_value(cells, start.0, col)
        } else {
            String::new()
        };
        let data = rows
            .iter()
            .map(|row| row[col - first_data_col])
            .collect();
        series.push(Series {
            label: header,
            data,
        });
    }
    Bound { labels, series }
}

fn bind_range(cells: &BTreeMap<(usize, usize), Cell>, text: &str) -> Bound {
    bind_single_range(cells, text)
}

fn has_numbers(bound: &Bound) -> bool {
    bound
        .series
        .iter()
        .any(|series| series.data.iter().any(|value| value.is_some()))
}

#[derive(Clone, Debug)]
struct Chart {
    id: String,
    chart_type: String,
    range: String,
    labels: Vec<String>,
    datasets: Vec<Series>,
}

struct Picker {
    cells: BTreeMap<(usize, usize), Cell>,
    chart_type: String,
    range: String,
    apply_disabled: bool,
    status: String,
    preview_text: String,
    preview_svg: Option<String>,
    dialog_open: bool,
    focus_requested: bool,
    notifications: Vec<String>,
    charts: Vec<Chart>,
    source_id: Option<String>,
}

impl Picker {
    fn open(
        cells: BTreeMap<(usize, usize), Cell>,
        chart_type: &str,
        range: &str,
        source_id: Option<&str>,
        existing: Vec<Chart>,
    ) -> Self {
        let mut picker = Self {
            cells,
            chart_type: chart_type.to_string(),
            range: range.to_string(),
            apply_disabled: true,
            status: String::new(),
            preview_text: String::new(),
            preview_svg: None,
            dialog_open: true,
            focus_requested: false,
            notifications: Vec::new(),
            charts: existing,
            source_id: source_id.map(ToString::to_string),
        };
        picker.refresh();
        picker
    }

    fn refresh(&mut self) {
        let range_valid = parse_range(&self.range).is_some();
        let bound = bind_range(&self.cells, &self.range);
        let usable = range_valid && has_numbers(&bound);
        self.apply_disabled = !usable;
        if !range_valid {
            self.status = "Enter a range such as A1:D10.".to_string();
            self.preview_text = "Enter a range such as A1:D10.".to_string();
            self.preview_svg = None;
            return;
        }
        if !usable {
            self.status = "No numeric data in the selected range.".to_string();
            self.preview_text = "No numeric data in the selected range.".to_string();
            self.preview_svg = None;
            return;
        }
        self.preview_text.clear();
        let svg = self.render_svg(&bound);
        self.preview_svg = Some(svg);
        self.status = format!("Preview updated for {}.", self.chart_type);
    }

    fn render_svg(&self, bound: &Bound) -> String {
        let total: f64 = bound
            .series
            .first()
            .map(|series| series.data.iter().flatten().copied().sum())
            .unwrap_or(0.0);
        format!("<svg><text>{}</text></svg>", format_number(total))
    }

    fn edit_range(&mut self, cells: BTreeMap<(usize, usize), Cell>, range: &str) {
        self.cells = cells;
        self.range = range.to_string();
        self.refresh();
    }

    fn click_apply(&mut self) {
        if parse_range(&self.range).is_none() {
            self.apply_disabled = true;
            self.status = "Enter a range such as A1:D10.".to_string();
            self.focus_requested = true;
            return;
        }
        let bound = bind_range(&self.cells, &self.range);
        if !has_numbers(&bound) {
            self.apply_disabled = true;
            self.status = "No numeric data in the selected range.".to_string();
            self.preview_text = "No numeric data in the selected range.".to_string();
            self.focus_requested = true;
            return;
        }
        let chart = Chart {
            id: match &self.source_id {
                Some(id) => id.clone(),
                None => "local-3791".to_string(),
            },
            chart_type: self.chart_type.clone(),
            range: self.range.clone(),
            labels: bound.labels,
            datasets: bound.series,
        };
        if let Some(source_id) = self.source_id.clone() {
            if let Some(index) = self
                .charts
                .iter()
                .position(|existing| existing.id == source_id)
            {
                self.charts[index] = chart;
            }
        } else {
            self.charts.push(chart);
        }
        let message = format!("Local chart added: {}.", self.chart_type);
        self.status = message.clone();
        self.notifications.push(message);
        self.dialog_open = false;
    }
}

fn cells(entries: &[(usize, usize, Cell)]) -> BTreeMap<(usize, usize), Cell> {
    let mut map = BTreeMap::new();
    for (row, col, cell) in entries {
        map.insert((*row, *col), cell.clone());
    }
    map
}

fn num(value: f64) -> Cell {
    Cell::Number(value)
}

fn text(value: &str) -> Cell {
    Cell::Text(value.to_string())
}
