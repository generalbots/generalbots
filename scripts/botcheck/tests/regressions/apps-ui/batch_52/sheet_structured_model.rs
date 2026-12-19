use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Cell {
    pub(super) value: Option<String>,
    pub(super) formula: Option<String>,
    pub(super) bold: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub(super) reference: String,
    pub(super) value: String,
    pub(super) uncertain: bool,
}

#[derive(Clone, Debug)]
enum UpdateResult {
    Accepted,
    Stale,
    TimedOut,
    Queued,
    Locked(String),
}

#[derive(Clone, Debug)]
pub(super) struct CommitResult {
    pub(super) ok: bool,
    pub(super) changed: usize,
    pub(super) written: usize,
    pub(super) reconciled: usize,
    pub(super) total: usize,
    pub(super) partial: bool,
    pub(super) uncertain: bool,
    pub(super) local: bool,
    pub(super) pending: Vec<Entry>,
    pub(super) error: Option<String>,
}

pub(super) struct Env {
    cells: BTreeMap<String, Cell>,
    pub(super) mutations: usize,
    pub(super) saves: usize,
    pub(super) refs: Vec<String>,
    writer: bool,
    pub(super) offline: bool,
    pub(super) partial: bool,
    pub(super) stale: bool,
    pub(super) hang: bool,
    undo_stack: Vec<Vec<(String, Option<Cell>)>>,
}

pub(super) fn parse_ref(reference: &str) -> Option<(usize, usize)> {
    let trimmed = reference.trim();
    let trimmed = trimmed.strip_prefix('$').unwrap_or(trimmed);
    let letters_end = trimmed
        .char_indices()
        .take_while(|(_, ch)| ch.is_ascii_alphabetic())
        .last()
        .map(|(index, ch)| index + ch.len_utf8())?;
    if letters_end > 3 {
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
    let mut col = 0usize;
    for ch in letters.chars().map(|ch| ch.to_ascii_uppercase()) {
        col = col * 26 + (ch as usize - 64);
    }
    if col > 16384 {
        return None;
    }
    Some((row_number - 1, col - 1))
}

fn key_of(reference: &str) -> Option<String> {
    parse_ref(reference).map(|(row, col)| format!("{row},{col}"))
}

pub(super) fn ref_from_key(key: &str) -> String {
    let mut parts = key.split(',');
    let row = parts.next().and_then(|value| value.parse::<usize>().ok()).unwrap_or(0);
    let col = parts.next().and_then(|value| value.parse::<usize>().ok()).unwrap_or(0);
    let mut n = col + 1;
    let mut letters = String::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        letters.insert(0, (65 + rem as u8) as char);
        n = (n - 1) / 26;
    }
    format!("{letters}{}", row + 1)
}

pub(super) fn fmt_number(value: f64) -> String {
    let rounded = (value * 1e6).round() / 1e6;
    if rounded.fract() == 0.0 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    }
}

impl Env {
    pub(super) fn new(writer: bool) -> Self {
        Self {
            cells: BTreeMap::new(),
            mutations: 0,
            saves: 0,
            refs: Vec::new(),
            writer,
            offline: false,
            partial: false,
            stale: false,
            hang: false,
            undo_stack: Vec::new(),
        }
    }

    pub(super) fn set_cell(&mut self, reference: &str, cell: Cell) {
        let key = key_of(reference).unwrap_or_else(|| { assert!(false, "valid cell ref"); unreachable!() });
        self.cells.insert(key, cell);
        self.mutations += 1;
    }

    pub(super) fn original_set(&mut self, reference: &str, cell: Cell) {
        let key = key_of(reference).unwrap_or_else(|| { assert!(false, "valid cell ref"); unreachable!() });
        self.cells.insert(key, cell);
    }

    pub(super) fn cell_text(&self, reference: &str) -> String {
        let key = match key_of(reference) {
            Some(key) => key,
            None => return String::new(),
        };
        let data = match self.cells.get(&key) {
            Some(data) => data,
            None => return String::new(),
        };
        if let Some(value) = &data.value {
            if !value.is_empty() {
                return value.clone();
            }
        }
        data.formula.clone().unwrap_or_default()
    }

    pub(super) fn value_of(&self, reference: &str) -> String {
        self.cell_text(reference)
    }

    pub(super) fn formula_of(&self, reference: &str) -> String {
        let key = match key_of(reference) {
            Some(key) => key,
            None => return String::new(),
        };
        self.cells
            .get(&key)
            .and_then(|data| data.formula.clone())
            .unwrap_or_default()
    }

    pub(super) fn bold_of(&self, reference: &str) -> bool {
        key_of(reference)
            .and_then(|key| self.cells.get(&key).map(|cell| cell.bold))
            .unwrap_or(false)
    }

    pub(super) fn scope_line(&self, count: usize) -> String {
        format!(
            "Write scope: workbook Budget 2027 · sheet Q1 · {count} cell(s) will change"
        )
    }

    pub(super) fn preview_note(&self) -> &'static str {
        if self.writer {
            "Preview stays in this browser. Apply changes the workbook."
        } else {
            "Local only — kept in this browser, not saved to the workbook."
        }
    }

    fn apply_grid_writes(&mut self, entries: &[Entry]) {
        for item in entries {
            let key = match key_of(&item.reference) {
                Some(key) => key,
                None => continue,
            };
            let mut existing = self.cells.get(&key).cloned().unwrap_or_default();
            let text = item.value.clone();
            let is_formula = text.starts_with('=');
            existing.value = Some(if is_formula { String::new() } else { text.clone() });
            existing.formula = if is_formula { Some(text) } else { None };
            self.cells.insert(key, existing);
            self.mutations += 1;
        }
    }

    fn update_cell(&mut self, reference: &str) -> UpdateResult {
        self.saves += 1;
        self.refs.push(reference.to_string());
        if self.hang {
            return UpdateResult::TimedOut;
        }
        if self.stale {
            return UpdateResult::Stale;
        }
        if self.partial && self.saves > 1 {
            return UpdateResult::Locked("cell is locked".to_string());
        }
        if self.offline {
            return UpdateResult::Queued;
        }
        UpdateResult::Accepted
    }

    fn write_failure(result: &UpdateResult) -> String {
        match result {
            UpdateResult::TimedOut => "the workbook did not acknowledge the edit in time".to_string(),
            UpdateResult::Stale => "the workbook changed since this preview was built".to_string(),
            UpdateResult::Queued => "the workbook is offline and did not accept the edit".to_string(),
            UpdateResult::Locked(message) => message.clone(),
            UpdateResult::Accepted => "the workbook did not confirm the save".to_string(),
        }
    }

    pub(super) fn commit(&mut self, entries: &[Entry], reconcile: bool) -> CommitResult {
        let mut prepared = Vec::new();
        for entry in entries {
            if key_of(&entry.reference).is_some() {
                prepared.push(entry.clone());
            }
        }
        if prepared.is_empty() {
            return CommitResult {
                ok: false,
                changed: 0,
                written: 0,
                reconciled: 0,
                total: 0,
                partial: false,
                uncertain: false,
                local: false,
                pending: Vec::new(),
                error: Some("the workbook did not confirm the save".to_string()),
            };
        }
        if !self.writer {
            let count = prepared.len();
            self.apply_grid_writes(&prepared);
            return CommitResult {
                ok: true,
                changed: count,
                written: count,
                reconciled: 0,
                total: count,
                partial: false,
                uncertain: false,
                local: true,
                pending: Vec::new(),
                error: None,
            };
        }
        let mut reconciled = Vec::new();
        let mut work = Vec::new();
        for item in prepared {
            if reconcile && item.uncertain && self.cell_text(&item.reference) == item.value {
                reconciled.push(item);
            } else {
                work.push(item);
            }
        }
        let total = work.len() + reconciled.len();
        if work.is_empty() {
            return CommitResult {
                ok: true,
                changed: reconciled.len(),
                written: 0,
                reconciled: reconciled.len(),
                total,
                partial: false,
                uncertain: false,
                local: false,
                pending: Vec::new(),
                error: None,
            };
        }
        let snapshot: Vec<(String, Option<Cell>)> = work
            .iter()
            .filter_map(|item| key_of(&item.reference))
            .map(|key| {
                let previous = self.cells.get(&key).cloned();
                (key, previous)
            })
            .collect();
        let mut accepted = Vec::new();
        let mut rejected = Vec::new();
        for item in work {
            let outcome = self.update_cell(&item.reference);
            match outcome {
                UpdateResult::Accepted => accepted.push(item),
                other => rejected.push((item, other)),
            }
        }
        if !accepted.is_empty() {
            self.apply_grid_writes(&accepted);
            self.undo_stack.push(snapshot);
        }
        if !rejected.is_empty() {
            let changed = accepted.len() + reconciled.len();
            let pending = rejected
                .iter()
                .map(|(item, outcome)| Entry {
                    reference: item.reference.clone(),
                    value: item.value.clone(),
                    uncertain: matches!(outcome, UpdateResult::TimedOut),
                })
                .collect();
            let uncertain = rejected
                .iter()
                .any(|(_, outcome)| matches!(outcome, UpdateResult::TimedOut));
            let error = Env::write_failure(&rejected[0].1);
            return CommitResult {
                ok: false,
                changed,
                written: accepted.len(),
                reconciled: reconciled.len(),
                total,
                partial: changed > 0,
                uncertain,
                local: false,
                pending,
                error: Some(error),
            };
        }
        CommitResult {
            ok: true,
            changed: accepted.len() + reconciled.len(),
            written: accepted.len(),
            reconciled: reconciled.len(),
            total,
            partial: false,
            uncertain: false,
            local: false,
            pending: Vec::new(),
            error: None,
        }
    }

    pub(super) fn failure_message(result: &CommitResult) -> String {
        let error = result
            .error
            .clone()
            .unwrap_or_else(|| "the workbook did not confirm the save".to_string());
        if result.partial {
            format!(
                "Applied {} of {} changes; {error}. Review the remaining cells.",
                result.changed, result.total
            )
        } else if result.uncertain {
            format!(
                "Not confirmed: {error}. Nothing changed in this browser; check the cell before retrying."
            )
        } else {
            format!("Not applied: {error}. The preview is still available.")
        }
    }

    pub(super) fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub(super) fn undo(&mut self) {
        if let Some(entry) = self.undo_stack.pop() {
            for (key, previous) in entry {
                match previous {
                    Some(cell) => {
                        self.cells.insert(key.clone(), cell);
                    }
                    None => {
                        self.cells.remove(&key);
                    }
                }
                if self.writer {
                    self.saves += 1;
                    self.refs.push(ref_from_key(&key));
                }
            }
        }
    }

}
