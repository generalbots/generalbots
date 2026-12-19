use serde_json::{json, Value};
use std::collections::BTreeMap;

const STORAGE_KEY: &str = "gb-sheet-structured:current";
const MAX_CELLS: usize = 500;

#[derive(Clone, Debug, Default)]
pub(super) struct Cell {
    value: Value,
    formula: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Selection {
    pub(super) start_row: usize,
    pub(super) start_col: usize,
    pub(super) end_row: usize,
    pub(super) end_col: usize,
}

#[derive(Clone, Debug)]
pub(super) struct SavedValue {
    pub(super) reference: String,
    pub(super) value: String,
}

#[derive(Clone, Debug)]
pub(super) struct Scenario {
    pub(super) name: String,
    pub(super) description: String,
    pub(super) values: Vec<SavedValue>,
}

#[derive(Default)]
pub(super) struct Storage {
    map: BTreeMap<String, String>,
    pub(super) failed: bool,
}

impl Storage {
    fn get(&self, key: &str) -> Option<String> {
        self.map.get(key).cloned()
    }

    fn set(&mut self, key: &str, value: String) -> bool {
        if self.failed {
            return false;
        }
        self.map.insert(key.to_string(), value);
        true
    }
}

pub(super) struct Env {
    cells: BTreeMap<String, Cell>,
    selection: Option<Selection>,
    pub(super) storage: Storage,
}

impl Env {
    pub(super) fn new() -> Self {
        Self {
            cells: BTreeMap::new(),
            selection: Some(Selection {
                start_row: 0,
                start_col: 0,
                end_row: 0,
                end_col: 0,
            }),
            storage: Storage::default(),
        }
    }

    pub(super) fn set_selection(&mut self, selection: Option<Selection>) {
        self.selection = selection;
    }

    pub(super) fn set_cell(&mut self, reference: &str, cell: Cell) {
        let (row, col) = parse_ref(reference).unwrap_or_else(|| { assert!(false, "cell ref"); unreachable!() });
        self.cells.insert(format!("{row},{col}"), cell);
    }

    fn cell(&self, row: usize, col: usize) -> Option<&Cell> {
        self.cells.get(&format!("{row},{col}"))
    }

    pub(super) fn cell_value_string(&self, row: usize, col: usize) -> String {
        let data = match self.cell(row, col) {
            Some(data) => data,
            None => return String::new(),
        };
        let value_text = match &data.value {
            Value::Null => String::new(),
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        if !value_text.is_empty() {
            return value_text;
        }
        data.formula.clone().unwrap_or_default()
    }

    pub(super) fn stored_scenarios(&self) -> Vec<Scenario> {
        let raw = match self.storage.get(STORAGE_KEY) {
            Some(raw) => raw,
            None => return Vec::new(),
        };
        let parsed: Value = match serde_json::from_str(&raw) {
            Ok(parsed) => parsed,
            Err(_) => return Vec::new(),
        };
        parsed
            .get("scenarios")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .map(|item| Scenario {
                        name: item.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                        description: item
                            .get("description")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        values: item
                            .get("values")
                            .and_then(Value::as_array)
                            .map(|values| {
                                values
                                    .iter()
                                    .map(|entry| SavedValue {
                                        reference: entry
                                            .get("ref")
                                            .and_then(Value::as_str)
                                            .unwrap_or("")
                                            .to_string(),
                                        value: entry
                                            .get("value")
                                            .and_then(Value::as_str)
                                            .unwrap_or("")
                                            .to_string(),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(super) fn open_scenarios(&self) -> ScenarioDialog {
        let selection = selection_refs(self.selection);
        let mut cells_error = String::new();
        let refs = match selection {
            Ok(refs) => refs,
            Err(()) => {
                cells_error = format!("Select at most {MAX_CELLS} cells.");
                Vec::new()
            }
        };
        ScenarioDialog {
            name: String::new(),
            description: String::new(),
            add_input: String::new(),
            refs,
            name_error: String::new(),
            cells_error,
            status: "Ready.".to_string(),
            status_error: false,
        }
    }
}

pub(super) struct ScenarioDialog {
    pub(super) name: String,
    pub(super) description: String,
    pub(super) add_input: String,
    pub(super) refs: Vec<String>,
    pub(super) name_error: String,
    pub(super) cells_error: String,
    pub(super) status: String,
    pub(super) status_error: bool,
}

impl ScenarioDialog {
    pub(super) fn input_count(&self) -> usize {
        3
    }

    pub(super) fn chips(&self, env: &Env) -> Vec<String> {
        self.refs
            .iter()
            .map(|reference| {
                let shown = match parse_ref(reference) {
                    Some((row, col)) => {
                        let value = env.cell_value_string(row, col);
                        if value.is_empty() {
                            "empty".to_string()
                        } else {
                            value
                        }
                    }
                    None => "empty".to_string(),
                };
                format!("{reference} · {shown} ×")
            })
            .collect()
    }

    pub(super) fn empty_state_count(&self, env: &Env) -> usize {
        if env.stored_scenarios().is_empty() {
            1
        } else {
            0
        }
    }

    pub(super) fn add_cells(&mut self) {
        let (refs, invalid) = parse_cell_list(&self.add_input);
        if refs.is_empty() && invalid.is_empty() {
            self.cells_error = "Enter at least one cell reference.".to_string();
            return;
        }
        if !invalid.is_empty() {
            self.cells_error = invalid
                .iter()
                .map(|reference| format!("Cell “{reference}” was not found. Check the reference."))
                .collect::<Vec<_>>()
                .join(" ");
            return;
        }
        let mut next = self.refs.clone();
        let mut duplicates = Vec::new();
        for reference in refs {
            if next.contains(&reference) {
                duplicates.push(reference);
            } else {
                next.push(reference);
            }
        }
        if !duplicates.is_empty() {
            self.cells_error = duplicates
                .iter()
                .map(|reference| format!("Cell “{reference}” is already in the list."))
                .collect::<Vec<_>>()
                .join(" ");
            return;
        }
        if next.len() > MAX_CELLS {
            self.cells_error = format!("Select at most {MAX_CELLS} cells.");
            return;
        }
        self.refs = next;
        self.add_input.clear();
        self.cells_error.clear();
    }

    pub(super) fn remove_chip(&mut self, index: usize) {
        if index < self.refs.len() {
            self.refs.remove(index);
            self.cells_error.clear();
        }
    }

    pub(super) fn save(&mut self, env: &mut Env) {
        self.name_error.clear();
        self.cells_error.clear();
        let name = self.name.trim().to_string();
        let scenarios = env.stored_scenarios();
        let duplicate = !name.is_empty()
            && scenarios
                .iter()
                .any(|entry| entry.name.trim().to_lowercase() == name.to_lowercase());
        let mut name_invalid = false;
        let mut cells_invalid = false;
        if name.is_empty() {
            self.name_error = "Give the scenario a name.".to_string();
            name_invalid = true;
        } else if duplicate {
            self.name_error = format!("A scenario named “{name}” already exists.");
            name_invalid = true;
        }
        if self.refs.is_empty() {
            self.cells_error = "Choose at least one cell to save.".to_string();
            cells_invalid = true;
        }
        if name_invalid {
            return;
        }
        if cells_invalid {
            return;
        }
        let values = match capture(env, &self.refs) {
            Ok(values) => values,
            Err(reference) => {
                self.cells_error =
                    format!("Cell “{reference}” was not found. Check the reference.");
                return;
            }
        };
        let mut next = scenarios;
        next.push(Scenario {
            name: name.clone(),
            description: self.description.trim().to_string(),
            values: values
                .into_iter()
                .map(|(reference, value)| SavedValue { reference, value })
                .collect(),
        });
        let payload = json!({
            "sparklines": [],
            "slicers": [],
            "scenarios": next.iter().map(|entry| json!({
                "name": entry.name,
                "description": entry.description,
                "values": entry.values.iter().map(|item| json!({
                    "ref": item.reference,
                    "value": item.value,
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "localOnly": true,
        });
        if !env
            .storage
            .set(STORAGE_KEY, serde_json::to_string(&payload).unwrap_or_default())
        {
            self.status = "Could not save the scenario in this browser. Try again.".to_string();
            self.status_error = true;
            return;
        }
        self.name.clear();
        self.description.clear();
        self.add_input.clear();
        self.refs.clear();
        self.name_error.clear();
        self.cells_error.clear();
        self.status = format!("Scenario {name} saved.");
        self.status_error = false;
    }
}

fn parse_ref(reference: &str) -> Option<(usize, usize)> {
    let trimmed = reference.trim();
    let trimmed = trimmed.strip_prefix('$').unwrap_or(trimmed);
    let letters_end = trimmed
        .char_indices()
        .take_while(|(_, ch)| ch.is_ascii_alphabetic())
        .last()
        .map(|(index, ch)| index + ch.len_utf8())
        .unwrap_or(0);
    if letters_end == 0 || letters_end > 3 {
        return None;
    }
    let letters = &trimmed[..letters_end];
    let rest = trimmed[letters_end..].strip_prefix('$').unwrap_or(&trimmed[letters_end..]);
    if rest.is_empty() || !rest.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let row_number = rest.parse::<usize>().ok()?;
    if row_number < 1 {
        return None;
    }
    let mut col: usize = 0;
    for ch in letters.chars().map(|ch| ch.to_ascii_uppercase()) {
        col = col * 26 + (ch as usize - 64);
    }
    if col > 16384 {
        return None;
    }
    Some((row_number - 1, col - 1))
}

fn ref_of(row: usize, col: usize) -> String {
    let mut n = col + 1;
    let mut out = String::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        out.insert(0, (65 + rem as u8) as char);
        n = (n - 1) / 26;
    }
    format!("{out}{}", row + 1)
}

fn selection_refs(selection: Option<Selection>) -> Result<Vec<String>, ()> {
    let selection = match selection {
        Some(selection) => selection,
        None => return Ok(Vec::new()),
    };
    let start_row = selection.start_row.min(selection.end_row);
    let end_row = selection.start_row.max(selection.end_row);
    let start_col = selection.start_col.min(selection.end_col);
    let end_col = selection.start_col.max(selection.end_col);
    if (end_row - start_row + 1) * (end_col - start_col + 1) > MAX_CELLS {
        return Err(());
    }
    let mut refs = Vec::new();
    for row in start_row..=end_row {
        for col in start_col..=end_col {
            refs.push(ref_of(row, col));
        }
    }
    Ok(refs)
}

fn parse_cell_list(raw: &str) -> (Vec<String>, Vec<String>) {
    let mut refs = Vec::new();
    let mut invalid = Vec::new();
    for token in raw
        .split(|ch: char| ch.is_whitespace() || ch == ',' || ch == ';')
        .filter(|token| !token.is_empty())
    {
        match parse_ref(token) {
            Some((row, col)) => refs.push(ref_of(row, col)),
            None => invalid.push(token.to_string()),
        }
    }
    (refs, invalid)
}

pub(super) fn capture(env: &Env, refs: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut values = Vec::new();
    for reference in refs {
        match parse_ref(reference) {
            Some((row, col)) => {
                values.push((ref_of(row, col), env.cell_value_string(row, col)));
            }
            None => return Err(reference.clone()),
        }
    }
    Ok(values)
}

pub(super) fn cell(value: Value) -> Cell {
    Cell {
        value,
        formula: None,
    }
}

pub(super) fn reset_cell(env: &mut Env, reference: &str, value: Value) {
    let (row, col) = parse_ref(reference).unwrap_or_else(|| { assert!(false, "ref"); unreachable!() });
    let key = format!("{row},{col}");
    if let Some(existing) = env.cells.get_mut(&key) {
        existing.value = value;
    } else {
        env.cells.insert(key, cell(value));
    }
}

