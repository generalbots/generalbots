
#[derive(Clone, Debug, Default)]
struct Cell {
    value: Option<String>,
    formula: Option<String>,
    typed: Option<Value>,
}

impl Cell {
    fn val(v: &str) -> Self {
        Self { value: Some(v.to_string()), ..Self::default() }
    }
    fn typed(v: &str, t: &str, typed_value: Value) -> Self {
        Self {
            value: Some(v.to_string()),
            typed: Some(json!({"t": t, "v": typed_value})),
            ..Self::default()
        }
    }
    fn text(&self) -> String {
        self.value.clone().unwrap_or_default()
    }
}

type Cells = HashMap<String, Cell>;

fn key(r: i32, c: i32) -> String {
    format!("{r},{c}")
}

#[derive(Clone, Debug)]
struct SortKey {
    rank: i32,
    number: Option<f64>,
    text: String,
}

fn cell_sort_text(cell: Option<&Cell>) -> String {
    cell.and_then(|c| c.value.clone()).unwrap_or_default()
}

fn typed_number(cell: Option<&Cell>) -> Option<f64> {
    let typed = cell?.typed.as_ref()?.as_object()?;
    if typed.get("t").and_then(Value::as_str) != Some("number") {
        return None;
    }
    let value = typed.get("v")?;
    let n = value
        .as_f64()
        .or_else(|| value.as_str().and_then(|s| s.parse::<f64>().ok()))?;
    if n.is_finite() { Some(n) } else { None }
}

fn numeric_text(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let re = Regex::new(r"^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$").ok()?;
    if !re.is_match(trimmed) {
        return None;
    }
    let n = trimmed.parse::<f64>().ok()?;
    if n.is_finite() { Some(n) } else { None }
}

fn sort_key(cell: Option<&Cell>) -> SortKey {
    let text = cell_sort_text(cell);
    if let Some(typed) = typed_number(cell) {
        return SortKey { rank: 0, number: Some(typed), text };
    }
    if let Some(numeric) = numeric_text(&text) {
        return SortKey { rank: 1, number: Some(numeric), text };
    }
    if text.trim().is_empty() {
        return SortKey { rank: 3, number: None, text };
    }
    SortKey { rank: 2, number: None, text }
}

fn compare_cells(a: Option<&Cell>, b: Option<&Cell>) -> i32 {
    let ka = sort_key(a);
    let kb = sort_key(b);
    if ka.rank != kb.rank {
        return ka.rank - kb.rank;
    }
    if let (Some(na), Some(nb)) = (ka.number, kb.number) {
        if na != nb {
            return if na < nb { -1 } else { 1 };
        }
    }
    match ka.text.cmp(&kb.text) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Greater => 1,
        std::cmp::Ordering::Equal => 0,
    }
}

fn sort_by_cell<T, F>(items: &mut Vec<T>, get: F, sort_index: usize, ascending: bool)
where
    F: Fn(&T) -> Option<&Cell>,
{
    let mut decorated: Vec<(usize, T)> = items.drain(..).enumerate().collect();
    decorated.sort_by(|(ia, a), (ib, b)| {
        let key = compare_cells(get(a), get(b));
        if key != 0 {
            return if ascending { key.cmp(&0) } else { (-key).cmp(&0) };
        }
        ia.cmp(ib)
    });
    *items = decorated.into_iter().map(|(_, item)| item).collect();
}

fn sort_rows(rows: &mut Vec<Vec<Option<Cell>>>, sort_index: usize, ascending: bool) {
    sort_by_cell(
        rows,
        |row| row.get(sort_index).and_then(|cell| cell.as_ref()),
        sort_index,
        ascending,
    );
}

