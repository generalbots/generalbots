use serde_json::Value;
use std::collections::BTreeMap;

pub const SOURCE: &str = "sheet/sheet-inline/01_sidebar_a.js";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteOutcome {
    Ok,
    Fail,
    Queued,
    Stale,
    Unacknowledged,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProposalState {
    Pending,
    Applied,
    Stale,
    Undone,
}

#[derive(Clone, Debug)]
struct Change {
    reference: String,
    row: usize,
    col: usize,
    before: String,
    after: String,
}

#[derive(Clone, Debug)]
pub struct Proposal {
    action: String,
    data: Value,
    changes: Vec<Change>,
    state: ProposalState,
    applying: bool,
    apply_enabled: bool,
    discard_enabled: bool,
    undo_enabled: bool,
    refresh_exists: bool,
    pub status: String,
    pub diff: String,
}

pub struct SheetEnv {
    pub cells: BTreeMap<String, String>,
    pub writes: Vec<(String, String)>,
    pub reloads: Vec<String>,
    pub undo_entries: Vec<BTreeMap<String, String>>,
    outcome: WriteOutcome,
    pub response_text: String,
    pub proposal: Option<Proposal>,
    pub note: Option<String>,
}

fn col_name(mut col: usize) -> String {
    col += 1;
    let mut name = String::new();
    while col > 0 {
        let remainder = (col - 1) % 26;
        name.insert(0, (b'A' + remainder as u8) as char);
        col = (col - 1) / 26;
    }
    name
}

fn parse_a1(reference: &str) -> Option<(usize, usize)> {
    let trimmed = reference.trim();
    let split = trimmed
        .find(|ch: char| ch.is_ascii_digit())
        .unwrap_or(trimmed.len());
    let (letters, digits) = trimmed.split_at(split);
    if letters.is_empty() || digits.is_empty() {
        return None;
    }
    let mut col = 0usize;
    for ch in letters.chars() {
        if !ch.is_ascii_alphabetic() {
            return None;
        }
        col = col * 26 + (ch.to_ascii_uppercase() as usize - 'A' as usize + 1);
    }
    let row: usize = digits.parse().ok()?;
    if row == 0 {
        return None;
    }
    Some((row - 1, col - 1))
}

fn preview(changes: &[Change]) -> String {
    changes
        .iter()
        .map(|change| {
            let before = if change.before.is_empty() {
                "(empty)"
            } else {
                &change.before
            };
            format!("{} · {} → {}", change.reference, before, change.after)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

impl SheetEnv {
    pub fn new(outcome: WriteOutcome) -> Self {
        let mut cells = BTreeMap::new();
        cells.insert("0,0".to_string(), "1".to_string());
        cells.insert("0,1".to_string(), "2".to_string());
        cells.insert("1,0".to_string(), "3".to_string());
        cells.insert("1,1".to_string(), "4".to_string());
        Self {
            cells,
            writes: Vec::new(),
            reloads: Vec::new(),
            undo_entries: Vec::new(),
            outcome,
            response_text: String::new(),
            proposal: None,
            note: None,
        }
    }

    pub fn cell(&self, row: usize, col: usize) -> String {
        self.cells
            .get(&format!("{row},{col}"))
            .cloned()
            .unwrap_or_default()
    }

    fn build_changes(&self, action: &str, data: &Value) -> Result<Vec<Change>, &'static str> {
        if !data.is_object() {
            return Err("invalid");
        }
        let mut changes = Vec::new();
        let mut seen = Vec::new();
        let mut add = |reference: &str, after: String, changes: &mut Vec<Change>| -> bool {
            let Some((row, col)) = parse_a1(reference) else {
                return false;
            };
            let address = format!("{}{}", col_name(col), row + 1);
            if seen.iter().any(|item: &String| item == &address) {
                return true;
            }
            seen.push(address.clone());
            changes.push(Change {
                reference: address,
                row,
                col,
                before: self.cell(row, col),
                after,
            });
            true
        };
        match action {
            "sheet.cell.set" => {
                let reference = data.get("cell").and_then(Value::as_str).unwrap_or("");
                if reference.is_empty() {
                    return Err("invalid");
                }
                let after = match data.get("value") {
                    Some(Value::Null) | None => String::new(),
                    Some(value) => value.to_string().trim_matches('"').to_string(),
                };
                if !add(reference, after, &mut changes) {
                    return Err("invalid");
                }
            }
            "sheet.formula.set" => {
                let reference = data.get("cell").and_then(Value::as_str).unwrap_or("");
                if reference.is_empty() {
                    return Err("invalid");
                }
                let after = data
                    .get("formula")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if !add(reference, after, &mut changes) {
                    return Err("invalid");
                }
            }
            "sheet.range.set" | "sheet.cells.set" => {
                let range_text = data
                    .get("range")
                    .or_else(|| data.get("cell"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let parts: Vec<&str> = range_text.split(':').collect();
                let Some((start_row, start_col)) = parse_a1(parts[0]) else {
                    return Err("invalid");
                };
                let (end_row, end_col) = parts
                    .get(1)
                    .and_then(|part| parse_a1(part))
                    .unwrap_or((start_row, start_col));
                let top = start_row.min(end_row);
                let left = start_col.min(end_col);
                let rows = data
                    .get("values")
                    .or_else(|| data.get("rows"))
                    .and_then(Value::as_array)
                    .ok_or("invalid")?;
                if rows.is_empty() {
                    return Err("invalid");
                }
                let matrix: Vec<&Vec<Value>> = if rows[0].is_array() {
                    rows.iter()
                        .map(|row| row.as_array().ok_or("invalid"))
                        .collect::<Result<Vec<_>, _>>()?
                } else {
                    vec![rows]
                };
                for (r, row) in matrix.iter().enumerate() {
                    for (c, value) in row.iter().enumerate() {
                        let reference = format!("{}{}", col_name(left + c), top + r + 1);
                        let after = match value {
                            Value::Null => String::new(),
                            other => other.to_string().trim_matches('"').to_string(),
                        };
                        add(&reference, after, &mut changes);
                    }
                }
            }
            _ => return Err("unsupported"),
        }
        if changes.is_empty() {
            return Err("invalid");
        }
        Ok(changes)
    }

    pub fn deliver(&mut self, raw: &str) {
        self.proposal = None;
        self.note = None;
        let Ok(data) = serde_json::from_str::<Value>(raw) else {
            self.response_text = raw.to_string();
            return;
        };
        let prose = data
            .get("response")
            .or_else(|| data.get("result"))
            .and_then(Value::as_str)
            .map(str::to_string);
        self.response_text = prose.unwrap_or_else(|| raw.to_string());
        if data.get("action").is_none() && data.get("data").is_none() {
            return;
        }
        let action = data
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let payload = data.get("data").cloned().unwrap_or(Value::Null);
        match self.build_changes(&action, &payload) {
            Ok(changes) => {
                let diff = preview(&changes);
                self.proposal = Some(Proposal {
                    action,
                    data: payload,
                    changes,
                    state: ProposalState::Pending,
                    applying: false,
                    apply_enabled: true,
                    discard_enabled: true,
                    undo_enabled: false,
                    refresh_exists: false,
                    status: String::new(),
                    diff,
                });
            }
            Err(kind) => self.note = Some(kind.to_string()),
        }
    }

    pub fn apply(&mut self) {
        let Some((state, applying, stale_preview)) = self.proposal.as_ref().map(|proposal| {
            (
                proposal.state.clone(),
                proposal.applying,
                proposal
                    .changes
                    .iter()
                    .any(|change| self.cell(change.row, change.col) != change.before),
            )
        }) else {
            return;
        };
        if state != ProposalState::Pending || applying {
            return;
        }
        if stale_preview {
            let proposal = self.proposal.as_mut().unwrap_or_else(|| { assert!(false, "proposal stays mounted"); unreachable!() });
            proposal.state = ProposalState::Stale;
            proposal.applying = false;
            proposal.apply_enabled = false;
            proposal.refresh_exists = true;
            proposal.status =
                "The cell changed while the proposal waited. Refresh it before applying.".to_string();
            return;
        }
        let changes = {
            let proposal = self.proposal.as_mut().unwrap_or_else(|| { assert!(false, "proposal stays mounted"); unreachable!() });
            proposal.applying = true;
            proposal.apply_enabled = false;
            proposal.discard_enabled = false;
            proposal.changes.clone()
        };
        let mut before_snapshot = BTreeMap::new();
        for change in &changes {
            before_snapshot.insert(format!("{},{}", change.row, change.col), change.before.clone());
            self.cells
                .insert(format!("{},{}", change.row, change.col), change.after.clone());
            self.writes.push((change.reference.clone(), change.after.clone()));
        }
        let outcome = self.outcome.clone();
        {
            let proposal = self.proposal.as_mut().unwrap_or_else(|| { assert!(false, "proposal stays mounted"); unreachable!() });
            proposal.applying = false;
        }
        match outcome {
            WriteOutcome::Ok => {
                self.undo_entries.push(before_snapshot);
                let proposal = self.proposal.as_mut().unwrap_or_else(|| { assert!(false, "proposal stays mounted"); unreachable!() });
                proposal.state = ProposalState::Applied;
                proposal.apply_enabled = false;
                proposal.discard_enabled = true;
                proposal.undo_enabled = true;
                proposal.status = "Change applied.".to_string();
            }
            WriteOutcome::Fail => {
                self.restore(&changes);
                let proposal = self.proposal.as_mut().unwrap_or_else(|| { assert!(false, "proposal stays mounted"); unreachable!() });
                proposal.state = ProposalState::Pending;
                proposal.apply_enabled = true;
                proposal.discard_enabled = true;
                proposal.status = "The change was not saved. Try again. (offline)".to_string();
            }
            WriteOutcome::Queued => {
                let reference = changes
                    .first()
                    .map(|change| change.reference.clone())
                    .unwrap_or_default();
                let proposal = self.proposal.as_mut().unwrap_or_else(|| { assert!(false, "proposal stays mounted"); unreachable!() });
                proposal.state = ProposalState::Pending;
                proposal.apply_enabled = true;
                proposal.discard_enabled = true;
                proposal.undo_enabled = false;
                proposal.status = format!(
                    "{reference} was not saved yet — the change is queued for the next connection."
                );
            }
            WriteOutcome::Stale => {
                self.restore(&changes);
                let proposal = self.proposal.as_mut().unwrap_or_else(|| { assert!(false, "proposal stays mounted"); unreachable!() });
                proposal.state = ProposalState::Stale;
                proposal.apply_enabled = false;
                proposal.refresh_exists = true;
                proposal.status =
                    "The cell changed while the proposal waited. Refresh it before applying."
                        .to_string();
            }
            WriteOutcome::Unacknowledged => {
                self.restore(&changes);
                let proposal = self.proposal.as_mut().unwrap_or_else(|| { assert!(false, "proposal stays mounted"); unreachable!() });
                proposal.state = ProposalState::Pending;
                proposal.apply_enabled = true;
                proposal.discard_enabled = true;
                proposal.status = "The change was not saved. Try again. (write failed)".to_string();
            }
        }
    }

    fn restore(&mut self, changes: &[Change]) {
        for change in changes {
            self.cells
                .insert(format!("{},{}", change.row, change.col), change.before.clone());
        }
    }

    pub fn refresh(&mut self) {
        let Some(proposal) = self.proposal.as_ref() else {
            return;
        };
        let action = proposal.action.clone();
        let data = proposal.data.clone();
        let Ok(changes) = self.build_changes(&action, &data) else {
            return;
        };
        let diff = preview(&changes);
        let proposal = self.proposal.as_mut().unwrap_or_else(|| { assert!(false, "proposal stays mounted"); unreachable!() });
        proposal.changes = changes;
        proposal.state = ProposalState::Pending;
        proposal.apply_enabled = true;
        proposal.refresh_exists = false;
        proposal.undo_enabled = false;
        proposal.status.clear();
        proposal.diff = diff;
    }

    pub fn undo(&mut self) {
        let applied = self
            .proposal
            .as_ref()
            .map(|proposal| proposal.state == ProposalState::Applied)
            .unwrap_or(false);
        if !applied {
            return;
        }
        if let Some(snapshot) = self.undo_entries.pop() {
            for (key, value) in snapshot {
                self.cells.insert(key, value);
            }
            let proposal = self.proposal.as_mut().unwrap_or_else(|| { assert!(false, "proposal stays mounted"); unreachable!() });
            proposal.state = ProposalState::Undone;
            proposal.status = "Change undone.".to_string();
        }
    }

    pub fn button(&self, marker: &str) -> bool {
        let Some(proposal) = self.proposal.as_ref() else {
            return false;
        };
        match marker {
            "apply" => true,
            "discard" => proposal.discard_enabled,
            "undo" => true,
            "refresh" => proposal.refresh_exists,
            _ => false,
        }
    }

    pub fn disabled(&self, marker: &str) -> bool {
        let Some(proposal) = self.proposal.as_ref() else {
            return true;
        };
        match marker {
            "apply" => !proposal.apply_enabled,
            "discard" => !proposal.discard_enabled,
            "undo" => !proposal.undo_enabled,
            _ => true,
        }
    }
}
