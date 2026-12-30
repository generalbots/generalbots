use serde_json::Value;
use std::collections::BTreeMap;


#[derive(Clone, Debug)]
struct RenameCall {
    index: usize,
    name: String,
    workbook_id: String,
}

#[derive(Clone, Debug)]
struct RenamePrompt {
    index: usize,
    old_name: String,
    prefill: String,
    title: String,
    message: String,
}

struct RenameState {
    workbook_id: String,
    names: Vec<String>,
    prompt: Option<RenamePrompt>,
    alert: Option<String>,
    renames: Vec<RenameCall>,
    pending: Option<RenameCall>,
    in_flight: bool,
    native_prompts: usize,
    shared_dialog: bool,
    renders: usize,
}

impl RenameState {
    fn new() -> Self {
        Self {
            workbook_id: "wb-3794".to_string(),
            names: vec!["Alpha".to_string(), "Beta".to_string()],
            prompt: None,
            alert: None,
            renames: Vec::new(),
            pending: None,
            in_flight: false,
            native_prompts: 0,
            shared_dialog: true,
            renders: 0,
        }
    }

    fn open_rename(&mut self, index: usize) {
        if self.in_flight || !self.shared_dialog || index >= self.names.len() {
            return;
        }
        let old_name = self.names[index].clone();
        self.prompt = Some(RenamePrompt {
            index,
            old_name: old_name.clone(),
            prefill: old_name,
            title: "Rename worksheet".to_string(),
            message: "New worksheet name:".to_string(),
        });
        self.alert = None;
    }

    fn accept_rename(&mut self, value: &str) {
        let prompt = match self.prompt.take() {
            Some(value) => value,
            None => return,
        };
        let next = value.trim();
        if next.is_empty() || next == prompt.old_name {
            return;
        }
        let duplicate = self.names.iter().enumerate().any(|(index, name)| {
            index != prompt.index && name.trim().to_lowercase() == next.to_lowercase()
        });
        if duplicate {
            self.alert = Some(format!(
                "A worksheet named “{next}” already exists."
            ));
            return;
        }
        if self.workbook_id.as_str() != "wb-3794"
            || prompt.index >= self.names.len()
            || self.names[prompt.index] != prompt.old_name
        {
            return;
        }
        let call = RenameCall {
            index: prompt.index,
            name: next.to_string(),
            workbook_id: self.workbook_id.clone(),
        };
        self.renames.push(call.clone());
        self.pending = Some(call);
        self.in_flight = true;
    }

    fn resolve_rename(&mut self, ok: bool, offline: bool) {
        let call = match self.pending.take() {
            Some(value) => value,
            None => return,
        };
        self.in_flight = false;
        if ok {
            if call.index < self.names.len() {
                self.names[call.index] = call.name;
            }
            self.renders += 1;
        } else {
            self.alert = Some(if offline {
                "You are offline. The worksheet was not renamed.".to_string()
            } else {
                "The worksheet could not be renamed. Try again.".to_string()
            });
        }
    }

    fn cancel_prompt(&mut self) {
        self.prompt = None;
    }
}

#[derive(Clone, Debug, Default)]
struct CellNote {
    value: Option<String>,
    note: String,
    has_comment: bool,
}

#[derive(Clone, Debug)]
struct NoteTarget {
    workbook_id: String,
    worksheet_index: usize,
    row: usize,
    col: usize,
}

#[derive(Clone, Debug)]
struct NotePrompt {
    target: NoteTarget,
    title: String,
    prefill: String,
}

#[derive(Clone, Debug)]
struct NoteRequest {
    sheet_id: String,
    worksheet_index: usize,
    row: usize,
    col: usize,
    note: String,
}

struct NoteState {
    workbook_id: String,
    active: usize,
    data: Vec<BTreeMap<String, CellNote>>,
    grid: BTreeMap<String, CellNote>,
    prompt: Option<NotePrompt>,
    notice: Option<String>,
    requests: Vec<NoteRequest>,
    pending: Option<(NoteTarget, String, bool)>,
    in_flight: bool,
    renders: usize,
}

fn cell_key(row: usize, col: usize) -> String {
    format!("{row},{col}")
}

fn cell_ref(row: usize, col: usize) -> String {
    let mut index = col + 1;
    let mut name = String::new();
    while index > 0 {
        let rem = (index - 1) % 26;
        name.insert(0, (b'A' + rem as u8) as char);
        index = (index - 1) / 26;
    }
    format!("{name}{}", row + 1)
}

impl NoteState {
    fn new() -> Self {
        Self {
            workbook_id: "wb-3794".to_string(),
            active: 0,
            data: vec![BTreeMap::new(), BTreeMap::new()],
            grid: BTreeMap::new(),
            prompt: None,
            notice: None,
            requests: Vec::new(),
            pending: None,
            in_flight: false,
            renders: 0,
        }
    }

    fn seed(&mut self, row: usize, col: usize, value: &str, note: Option<&str>) {
        let key = cell_key(row, col);
        let cell = CellNote {
            value: Some(value.to_string()),
            note: note.unwrap_or("").to_string(),
            has_comment: note.is_some(),
        };
        self.grid.insert(key.clone(), cell.clone());
        self.data[0].insert(key, cell);
    }

    fn grid_cell(&self, row: usize, col: usize) -> Option<&CellNote> {
        self.grid.get(&cell_key(row, col))
    }

    fn worksheet_cell(&self, sheet: usize, row: usize, col: usize) -> Option<&CellNote> {
        self.data.get(sheet).and_then(|map| map.get(&cell_key(row, col)))
    }

    fn is_current_target(&self, target: &NoteTarget) -> bool {
        self.workbook_id == target.workbook_id && self.active == target.worksheet_index
    }

    fn open_add_note(&mut self, row: usize, col: usize) {
        if self.in_flight {
            return;
        }
        let target = NoteTarget {
            workbook_id: self.workbook_id.clone(),
            worksheet_index: self.active,
            row,
            col,
        };
        let existing = self
            .grid_cell(row, col)
            .map(|cell| cell.note.clone())
            .unwrap_or_default();
        self.prompt = Some(NotePrompt {
            title: format!("Note on {}", cell_ref(row, col)),
            prefill: existing,
            target,
        });
        self.notice = None;
    }

    fn cancel_prompt(&mut self) {
        self.prompt = None;
    }

    fn accept_note(&mut self, value: &str) {
        let prompt = match self.prompt.take() {
            Some(value) => value,
            None => return,
        };
        let next = value.trim().to_string();
        if next.is_empty() {
            self.notice = Some("Enter a note, or use Clear note to remove it.".to_string());
            return;
        }
        if !self.is_current_target(&prompt.target) {
            return;
        }
        let request = NoteRequest {
            sheet_id: prompt.target.workbook_id.clone(),
            worksheet_index: prompt.target.worksheet_index,
            row: prompt.target.row,
            col: prompt.target.col,
            note: next.clone(),
        };
        self.requests.push(request);
        self.pending = Some((prompt.target, next, false));
        self.in_flight = true;
    }

    fn request_clear_note(&mut self, row: usize, col: usize) {
        if self.in_flight {
            return;
        }
        let target = NoteTarget {
            workbook_id: self.workbook_id.clone(),
            worksheet_index: self.active,
            row,
            col,
        };
        self.requests.push(NoteRequest {
            sheet_id: target.workbook_id.clone(),
            worksheet_index: target.worksheet_index,
            row,
            col,
            note: String::new(),
        });
        self.pending = Some((target, String::new(), true));
        self.in_flight = true;
    }

    fn apply_local_note(&mut self, target: &NoteTarget, note: &str) {
        let key = cell_key(target.row, target.col);
        let is_current = self.is_current_target(target);
        let grid_value = if is_current {
            self.grid_cell(target.row, target.col)
                .and_then(|cell| cell.value.clone())
        } else {
            None
        };
        if let Some(map) = self.data.get_mut(target.worksheet_index) {
            let mut base = map.get(&key).cloned().unwrap_or_default();
            if base.value.is_none() && is_current {
                base.value = grid_value;
            }
            base.note = note.to_string();
            base.has_comment = !note.is_empty();
            map.insert(key.clone(), base);
        }
        if !is_current {
            return;
        }
        let mut cell = self.grid_cell(target.row, target.col).cloned().unwrap_or_default();
        cell.note = note.to_string();
        cell.has_comment = !note.is_empty();
        self.grid.insert(key, cell);
        self.renders += 1;
    }

    fn resolve_note(&mut self, ok: bool, offline: bool) {
        let (target, note, is_clear) = match self.pending.take() {
            Some(value) => value,
            None => return,
        };
        self.in_flight = false;
        if !ok {
            self.notice = Some(if is_clear {
                if offline {
                    "You are offline. The note was not removed.".to_string()
                } else {
                    "The note could not be removed. Try again.".to_string()
                }
            } else if offline {
                "You are offline. The note was not saved.".to_string()
            } else {
                "The note could not be saved. Try again.".to_string()
            });
            return;
        }
        self.apply_local_note(&target, &note);
        self.notice = None;
    }
}

#[derive(Debug)]
struct RenameAdapterResult {
    ok: bool,
    status: u16,
    error: String,
    name: String,
    offline: bool,
}

fn rename_adapter(ok: bool, status: u16, text: &str, name: &str) -> RenameAdapterResult {
    let parsed: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => Value::Null,
    };
    if ok {
        return RenameAdapterResult {
            ok: true,
            status,
            error: String::new(),
            name: name.to_string(),
            offline: false,
        };
    }
    RenameAdapterResult {
        ok: false,
        status,
        error: parsed
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        name: String::new(),
        offline: false,
    }
}
