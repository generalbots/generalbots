use std::collections::{HashMap, HashSet};

pub const THRESHOLD: f64 = 0.85;
pub const FIXED_ISO: &str = "2026-03-20T12:00:00.000Z";
pub const TYPES: &[&str] = &["text", "number", "date", "currency"];

#[derive(Clone, Debug)]
pub struct Region { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }
#[derive(Clone, Debug)]
pub struct Cell {
    pub value: String,
    pub confidence: f64,
    pub page: u32,
    pub region: Region,
    pub unreadable: bool,
}
#[derive(Clone, Debug)]
pub struct Column {
    pub index: usize,
    pub header: String,
    pub sample: String,
    pub target: String,
}
#[derive(Clone, Debug)]
pub struct Structure {
    pub kind: &'static str,
    pub row: usize,
    pub page: u32,
    pub col: usize,
    pub col_span: usize,
}
#[derive(Clone, Debug)]
pub struct Parse {
    pub name: String,
    pub kind: String,
    pub pages: u32,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Cell>>,
    pub structures: Vec<Structure>,
}
#[derive(Clone, Debug)]
pub struct PreviewCell {
    pub label: String,
    pub value: String,
    pub format: String,
    pub formula: String,
    pub status: String,
}
#[derive(Clone, Debug)]
pub struct PreviewRow { pub row: usize, pub cells: Vec<PreviewCell> }
#[derive(Clone, Debug)]
pub struct Preview {
    pub file_id: String,
    pub rows: Vec<PreviewRow>,
    pub created_at: String,
}
#[derive(Clone, Debug)]
pub struct FileEntry {
    pub id: String,
    pub name: String,
    pub status: String,
    pub error: String,
}
#[derive(Clone, Debug)]
pub struct Policy {
    pub retain_days: i64,
    pub ocr_stored: bool,
    pub ocr_text: String,
    pub last_removed: Option<String>,
}
#[derive(Clone, Debug)]
pub struct Override {
    pub key: String,
    pub file_id: String,
    pub row: usize,
    pub col: usize,
    pub cell: String,
    pub original: String,
    pub corrected: String,
    pub author: String,
    pub timestamp: String,
}
#[derive(Clone, Debug)]
pub struct State {
    pub active_file_id: String,
    pub files: Vec<FileEntry>,
    pub parses: HashMap<String, Parse>,
    pub mappings: HashMap<String, Vec<String>>,
    pub confirmations: HashSet<String>,
    pub overrides: Vec<Override>,
    pub preview: Option<Preview>,
    pub policy: Policy,
}

impl Cell {
    pub fn keys() -> Vec<&'static str> {
        vec!["value", "confidence", "page", "region", "unreadable"]
    }
}
impl Region {
    pub fn keys() -> Vec<&'static str> { vec!["x", "y", "w", "h"] }
}
impl Parse {
    pub fn keys() -> Vec<&'static str> {
        vec!["name", "kind", "pages", "columns", "rows", "structures"]
    }
}
impl Preview {
    pub fn keys() -> Vec<&'static str> { vec!["fileId", "rows", "createdAt"] }
}
impl Policy {
    pub fn keys() -> Vec<&'static str> {
        vec!["retainDays", "ocrStored", "ocrText", "lastRemoved"]
    }
}

impl State {
    pub fn empty() -> Self {
        let names = [
            ("stmt", "march-statement.pdf"),
            ("inv", "invoice-batch.pdf"),
            ("photo", "receipt-photo.png"),
            ("bad", "corrupt-scan.pdf"),
        ];
        let files = names
            .iter()
            .map(|(id, name)| FileEntry {
                id: (*id).to_string(),
                name: (*name).to_string(),
                status: "queued".to_string(),
                error: String::new(),
            })
            .collect();
        State {
            active_file_id: "stmt".to_string(),
            files,
            parses: HashMap::new(),
            mappings: HashMap::new(),
            confirmations: HashSet::new(),
            overrides: Vec::new(),
            preview: None,
            policy: Policy {
                retain_days: 30,
                ocr_stored: true,
                ocr_text: "01/03/2026 OPENING BALANCE 1000.00 | 03/03/2026 OFFICE SUPPLIES 120.50"
                    .to_string(),
                last_removed: None,
            },
        }
    }

    pub fn seeded() -> Self {
        let mut state = State::empty();
        state.ensure_parse("stmt");
        state.ensure_parse("inv");
        state
    }

    pub fn ensure_parse(&mut self, file_id: &str) {
        if self.parses.contains_key(file_id) {
            return;
        }
        let name = match self.files.iter().find(|item| item.id == file_id) {
            Some(file) => file.name.clone(),
            None => file_id.to_string(),
        };
        let parse = super::ingest_fixture::simulate_parse(&name);
        self.parses.insert(file_id.to_string(), parse);
    }
}

pub fn is_low_value(present: bool, confidence: Option<f64>) -> bool {
    if !present {
        return false;
    }
    match confidence {
        Some(value) if value.is_finite() => value < THRESHOLD,
        _ => true,
    }
}

pub fn is_low_cell(cell: Option<&Cell>) -> bool {
    match cell {
        Some(item) => is_low_value(true, Some(item.confidence)),
        None => false,
    }
}

pub fn is_unreadable(cell: Option<&Cell>) -> bool {
    match cell {
        Some(item) => item.unreadable,
        None => false,
    }
}

pub fn col_name(index: i64) -> String {
    let mut value = index.max(0) + 1;
    let mut out = String::new();
    while value > 0 {
        let remainder = (value - 1) % 26;
        let ch = char::from_u32((65 + remainder) as u32);
        match ch {
            Some(letter) => out.insert(0, letter),
            None => out.insert(0, 'A'),
        }
        value = (value - 1) / 26;
    }
    out
}

pub fn cell_label(parse: Option<&Parse>, row: usize, col: usize) -> String {
    let present = match parse {
        Some(item) => item.rows.get(row).is_some(),
        None => false,
    };
    if !present {
        return "?".to_string();
    }
    format!("{}{}", col_name(col as i64), row + 1)
}

pub fn cell_at(parse: Option<&Parse>, row: usize, col: usize) -> Option<&Cell> {
    parse?.rows.get(row)?.get(col)
}

pub fn cell_key(file_id: &str, row: usize, col: usize) -> String {
    format!("{file_id}:{row}:{col}")
}

pub fn reviewable_cells(parse: Option<&Parse>) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let parse = match parse {
        Some(item) => item,
        None => return out,
    };
    for (row_index, row) in parse.rows.iter().enumerate() {
        for (col_index, value) in row.iter().enumerate() {
            if is_low_cell(Some(value)) || is_unreadable(Some(value)) {
                out.push((row_index, col_index));
            }
        }
    }
    out
}

pub fn override_for<'a>(
    state: &'a State,
    file_id: &str,
    row: usize,
    col: usize,
) -> Option<&'a Override> {
    let key = cell_key(file_id, row, col);
    state.overrides.iter().find(|item| item.key == key)
}

pub fn is_confirmed(state: &State, file_id: &str, row: usize, col: usize) -> bool {
    state.confirmations.contains(&cell_key(file_id, row, col))
}

pub fn is_resolved(state: &State, file_id: &str, row: usize, col: usize) -> bool {
    is_confirmed(state, file_id, row, col)
        || override_for(state, file_id, row, col).is_some()
}

pub fn effective_value(state: &State, file_id: &str, row: usize, col: usize) -> String {
    if let Some(corrected) = override_for(state, file_id, row, col) {
        return corrected.corrected.clone();
    }
    let parse = state.parses.get(file_id);
    match cell_at(parse, row, col) {
        Some(item) if !item.unreadable => item.value.clone(),
        _ => String::new(),
    }
}

pub fn formula_blocked(state: &State, file_id: &str, row: usize, col: usize) -> bool {
    let parse = state.parses.get(file_id);
    is_low_cell(cell_at(parse, row, col)) && !is_resolved(state, file_id, row, col)
}

pub fn to_number(raw: &str) -> Option<f64> {
    let chars: Vec<char> = raw
        .chars()
        .filter(|ch| ch.is_ascii_digit() || matches!(*ch, '.' | ',' | '-'))
        .collect();
    let len = chars.len();
    let mut grouped = String::new();
    let mut index = 0usize;
    while index < len {
        let ch = chars[index];
        if matches!(ch, '.' | ',') && index + 4 <= len {
            let three_digits = (index + 1..index + 4).all(|at| chars[at].is_ascii_digit());
            if three_digits {
                let boundary = index + 4 == len || matches!(chars[index + 4], '.' | ',');
                if boundary {
                    index += 1;
                    continue;
                }
            }
        }
        grouped.push(ch);
        index += 1;
    }
    let grouped_chars: Vec<char> = grouped.chars().collect();
    let mut decimal_fixed = String::new();
    for (at, ch) in grouped_chars.iter().enumerate() {
        if *ch == ',' {
            let tail = grouped_chars.len() - at - 1;
            let short_digits = (1..=2).contains(&tail)
                && grouped_chars[at + 1..].iter().all(|d| d.is_ascii_digit());
            if short_digits {
                decimal_fixed.push('.');
                continue;
            }
        }
        decimal_fixed.push(*ch);
    }
    let cleaned: String = decimal_fixed.chars().filter(|ch| *ch != ',').collect();
    if cleaned.is_empty() || cleaned == "-" {
        return None;
    }
    match cleaned.parse::<f64>() {
        Ok(value) if value.is_finite() => Some(value),
        _ => None,
    }
}

pub fn column_types(state: &State, file_id: &str) -> Vec<String> {
    let parse = match state.parses.get(file_id) {
        Some(item) => item,
        None => return Vec::new(),
    };
    let saved = state.mappings.get(file_id);
    parse
        .columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            let candidate = saved.and_then(|items| items.get(index));
            match candidate {
                Some(value) if TYPES.contains(&value.as_str()) => value.clone(),
                _ => column.target.clone(),
            }
        })
        .collect()
}
