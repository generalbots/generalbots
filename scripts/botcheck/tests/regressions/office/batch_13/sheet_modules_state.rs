
fn validate_cell(value: &str, rule: &Value) -> bool {
    let kind = rule.get("validation_type").and_then(Value::as_str).unwrap_or("");
    match kind {
        "number" => !value.is_empty() && value.trim().parse::<f64>().is_ok(),
        "integer" => Regex::new(r"^-?\d+$")
            .map(|re| re.is_match(value.trim()))
            .unwrap_or(false),
        "list" => match rule.get("allowed_values").and_then(Value::as_array) {
            Some(values) if !values.is_empty() => values
                .iter()
                .any(|item| item.as_str().map(|s| s == value).unwrap_or(false)),
            _ => true,
        },
        "date" => Regex::new(r"^\d{4}-\d{2}-\d{2}$")
            .map(|re| re.is_match(value))
            .unwrap_or(false),
        "text_length" => {
            let len = value.chars().count() as i64;
            let min = rule
                .get("value1")
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0);
            let max = rule
                .get("value2")
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(i64::MAX);
            len >= min && len <= max
        }
        _ => true,
    }
}

fn round_js(x: f64) -> f64 {
    if x >= 0.0 {
        (x + 0.5).floor()
    } else {
        (x - 0.5).ceil()
    }
}

fn i18n_t(key: &str, fallback: Option<&str>) -> String {
    fallback.unwrap_or(key).to_string()
}

fn frozen_for_sheet(sheet: &Value) -> (i64, i64) {
    let rows = sheet
        .pointer("/worksheets/0/frozen_rows")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let cols = sheet
        .pointer("/worksheets/0/frozen_cols")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    (rows, cols)
}

fn select_column_range(total_rows: i32, col: i32) -> (i32, i32, i32, i32) {
    (0, col, total_rows - 1, col)
}

fn select_row_range(total_cols: i32, row: i32) -> (i32, i32, i32, i32) {
    (row, 0, row, total_cols - 1)
}

#[derive(Default)]
struct Widths {
    col_px: HashMap<i32, i32>,
    row_px: HashMap<i32, i32>,
}

impl Widths {
    fn apply(&mut self, sheet: &Value) {
        self.col_px.clear();
        self.row_px.clear();
        let ws = sheet.pointer("/worksheets/0");
        if let Some(cols) = ws
            .and_then(|w| w.get("column_widths"))
            .and_then(Value::as_object)
        {
            for (k, v) in cols {
                if let (Ok(idx), Some(chars)) = (k.parse::<i32>(), v.as_f64()) {
                    self.col_px.insert(idx, (chars * 7.0 + 5.0).max(28.0).round() as i32);
                }
            }
        }
        if let Some(rows) = ws
            .and_then(|w| w.get("row_heights"))
            .and_then(Value::as_object)
        {
            for (k, v) in rows {
                if let (Ok(idx), Some(points)) = (k.parse::<i32>(), v.as_f64()) {
                    self.row_px
                        .insert(idx, (points * 96.0 / 72.0).max(18.0).round() as i32);
                }
            }
        }
    }

    fn col_width(&self, idx: i32) -> i32 {
        self.col_px.get(&idx).copied().filter(|w| *w != 0).unwrap_or(96)
    }

    fn row_height(&self, idx: i32) -> i32 {
        self.row_px.get(&idx).copied().filter(|h| *h != 0).unwrap_or(24)
    }

    fn col_x(&self, idx: i32) -> i32 {
        let mut x = 48;
        for c in 0..idx {
            x += self.col_width(c);
        }
        x
    }

    fn resize_column(&mut self, idx: i32, w: f64) {
        self.col_px
            .insert(idx, round_js(w.max(24.0)).max(24.0) as i32);
    }

    fn resize_row(&mut self, idx: i32, h: f64) {
        self.row_px
            .insert(idx, round_js(h.max(12.0)).max(12.0) as i32);
    }
}

fn parse_num(text: &str) -> Option<f64> {
    if text.is_empty() {
        return None;
    }
    text.parse::<f64>().ok()
}

fn matches_filter(value: &str, filter: Option<&Value>) -> bool {
    let Some(f) = filter else { return true };
    if let Some(values) = f.get("values").and_then(Value::as_array) {
        if !values.is_empty() {
            return values
                .iter()
                .any(|item| item.as_str().map(|s| s == value).unwrap_or(false));
        }
    }
    if let Some(cond) = f.get("condition").and_then(Value::as_str) {
        let cond = cond.trim();
        if let Some(needle) = cond.strip_prefix("contains:") {
            return value.to_lowercase().contains(&needle.to_lowercase());
        }
        let re = match Regex::new(r"^(>=|<=|<>|>|<|=)\s*(.+)$") {
            Ok(r) => r,
            Err(_) => return true,
        };
        if let Some(caps) = re.captures(cond) {
            let op = &caps[1];
            let rhs_text = &caps[2];
            let rhs = parse_num(rhs_text);
            let num = parse_num(value);
            if let (Some(rhs), Some(num)) = (rhs, num) {
                return match op {
                    ">" => num > rhs,
                    "<" => num < rhs,
                    ">=" => num >= rhs,
                    "<=" => num <= rhs,
                    "=" => num == rhs,
                    "<>" => num != rhs,
                    _ => false,
                };
            }
            return value == rhs_text;
        }
        return value.to_lowercase().contains(&cond.to_lowercase());
    }
    if let Some(v1) = f.get("value1").and_then(Value::as_str) {
        if !v1.is_empty() {
            if let Some(v2) = f.get("value2").and_then(Value::as_str) {
                if !v2.is_empty() {
                    if let (Some(v1), Some(v2), Some(n)) =
                        (parse_num(v1), parse_num(v2), parse_num(value))
                    {
                        return n >= v1 && n <= v2;
                    }
                }
            }
            return value == v1;
        }
    }
    true
}

#[derive(Clone, Default)]
struct UndoEntry {
    old: HashMap<String, Option<Cell>>,
    new: HashMap<String, Option<Cell>>,
}

#[derive(Default)]
struct UndoStack {
    undo: Vec<UndoEntry>,
    redo: Vec<UndoEntry>,
    pending: Option<(Vec<String>, HashMap<String, Option<Cell>>)>,
}

impl UndoStack {
    fn snapshot(cells: &Cells, keys: &[String]) -> HashMap<String, Option<Cell>> {
        keys.iter()
            .map(|k| (k.clone(), cells.get(k).cloned()))
            .collect()
    }

    fn before_bulk(&mut self, keys: &[String], cells: &Cells) {
        self.pending = Some((keys.to_vec(), Self::snapshot(cells, keys)));
    }

    fn record_bulk(&mut self, cells: &Cells) {
        if let Some((keys, old)) = self.pending.take() {
            let new = Self::snapshot(cells, &keys);
            self.undo.push(UndoEntry { old, new });
        }
    }

    fn apply(cells: &mut Cells, snap: &HashMap<String, Option<Cell>>) {
        for (k, cell) in snap {
            match cell {
                Some(c) => {
                    cells.insert(k.clone(), c.clone());
                }
                None => {
                    cells.insert(k.clone(), Cell::val(""));
                }
            }
        }
    }

    fn undo(&mut self, cells: &mut Cells) {
        if let Some(entry) = self.undo.pop() {
            Self::apply(cells, &entry.old);
            self.redo.push(entry);
        }
    }

    fn redo(&mut self, cells: &mut Cells) {
        if let Some(entry) = self.redo.pop() {
            Self::apply(cells, &entry.new);
            self.undo.push(entry);
        }
    }
}

