use super::ingest_model::{
    cell_at, cell_key, cell_label, detect_profile, is_data_row, is_low, is_unreadable,
    reviewable_cells, simulate_parse, to_number, Parse, FIXED_ISO, MAX_OVERRIDES, TYPES,
};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct FileEntry {
    pub id: String,
    pub name: String,
    pub status: String,
    pub error: String,
}

impl FileEntry {
    fn queued(id: &str, name: &str) -> Self {
        FileEntry {
            id: id.to_string(),
            name: name.to_string(),
            status: "queued".to_string(),
            error: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OverrideEntry {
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

#[derive(Clone, Debug, PartialEq)]
pub struct Policy {
    pub retain_days: i32,
    pub ocr_stored: bool,
    pub ocr_text: String,
    pub last_removed: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreviewCell {
    pub label: String,
    pub value: String,
    pub format: String,
    pub formula: String,
    pub status: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreviewRow {
    pub row: usize,
    pub cells: Vec<PreviewCell>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub file_id: String,
    pub rows: Vec<PreviewRow>,
    pub created_at: String,
}

#[derive(Clone, Debug)]
pub struct State {
    pub version: i32,
    pub local_only: bool,
    pub active_file_id: String,
    pub files: Vec<FileEntry>,
    pub parses: HashMap<String, Parse>,
    pub mappings: HashMap<String, Vec<String>>,
    pub confirmations: HashMap<String, bool>,
    pub overrides: Vec<OverrideEntry>,
    pub preview: Option<Preview>,
    pub policy: Policy,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BalanceRow {
    pub row: usize,
    pub blocked: bool,
    pub expected: Option<f64>,
    pub stated: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RunningBalance {
    pub kind: String,
    pub rows: Vec<BalanceRow>,
    pub mismatch: usize,
    pub blocked: usize,
    pub available: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BatchSummary {
    pub queued: usize,
    pub parsing: usize,
    pub review: usize,
    pub ready: usize,
    pub failed: usize,
    pub total: usize,
}

pub fn empty_state() -> State {
    State {
        version: 1,
        local_only: true,
        active_file_id: "stmt".to_string(),
        files: vec![
            FileEntry::queued("stmt", "march-statement.pdf"),
            FileEntry::queued("inv", "invoice-batch.pdf"),
            FileEntry::queued("photo", "receipt-photo.png"),
            FileEntry::queued("bad", "corrupt-scan.pdf"),
        ],
        parses: HashMap::new(),
        mappings: HashMap::new(),
        confirmations: HashMap::new(),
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

pub fn storage_key_for(sheet_id: &str) -> String {
    format!("gb-sheet-ingest:{sheet_id}")
}

pub fn ensure_parse(state: &mut State, file_id: &str) {
    if state.parses.contains_key(file_id) {
        return;
    }
    let name = match state.files.iter().find(|file| file.id == file_id) {
        Some(file) => file.name.clone(),
        None => file_id.to_string(),
    };
    state.parses.insert(file_id.to_string(), simulate_parse(&name));
}

impl State {
    pub fn override_for(&self, file_id: &str, row: usize, col: usize) -> Option<&OverrideEntry> {
        let key = cell_key(file_id, row, col);
        self.overrides.iter().find(|item| item.key == key)
    }

    pub fn is_confirmed(&self, file_id: &str, row: usize, col: usize) -> bool {
        let key = cell_key(file_id, row, col);
        match self.confirmations.get(&key) {
            Some(value) => *value,
            None => false,
        }
    }

    pub fn is_resolved(&self, file_id: &str, row: usize, col: usize) -> bool {
        self.is_confirmed(file_id, row, col)
            || self.override_for(file_id, row, col).is_some()
    }

    pub fn effective_value(&self, file_id: &str, row: usize, col: usize) -> String {
        if let Some(corrected) = self.override_for(file_id, row, col) {
            return corrected.corrected.clone();
        }
        let parse = self.parses.get(file_id);
        match cell_at(parse, row, col) {
            Some(item) if !is_unreadable(Some(item)) => item.value.clone(),
            _ => String::new(),
        }
    }

    pub fn formula_blocked(&self, file_id: &str, row: usize, col: usize) -> bool {
        let parse = self.parses.get(file_id);
        is_low(cell_at(parse, row, col)) && !self.is_resolved(file_id, row, col)
    }

    pub fn column_types(&self, file_id: &str) -> Vec<String> {
        let parse = match self.parses.get(file_id) {
            Some(parse) => parse,
            None => return Vec::new(),
        };
        let saved = self.mappings.get(file_id);
        parse
            .columns
            .iter()
            .enumerate()
            .map(|(index, column)| {
                let requested = saved
                    .and_then(|values| values.get(index))
                    .map(|value| value.as_str());
                super::ingest_model::one_of(requested, TYPES, &column.target)
            })
            .collect()
    }

    pub fn reviewable_cells(&self, file_id: &str) -> Vec<(usize, usize)> {
        let parse = self.parses.get(file_id);
        reviewable_cells(parse)
    }

    pub fn running_balance(&self, file_id: &str) -> RunningBalance {
        let parse = match self.parses.get(file_id) {
            Some(parse) => parse,
            None => {
                let profile = detect_profile(None);
                return RunningBalance {
                    kind: profile.kind,
                    rows: Vec::new(),
                    mismatch: 0,
                    blocked: 0,
                    available: 0,
                };
            }
        };
        let profile = detect_profile(Some(parse));
        let mut out = RunningBalance {
            kind: profile.kind.clone(),
            rows: Vec::new(),
            mismatch: 0,
            blocked: 0,
            available: 0,
        };
        if profile.kind != "bank" || profile.columns.balance < 0 {
            return out;
        }
        let balance_col = profile.columns.balance as usize;
        let debit_col = profile.columns.debit;
        let credit_col = profile.columns.credit;
        let mut running = 0.0_f64;
        let mut seeded = false;
        for row in 1..parse.rows.len() {
            if !is_data_row(parse, row) {
                continue;
            }
            let mut cols = vec![balance_col as i32];
            if debit_col >= 0 {
                cols.push(debit_col);
            }
            if credit_col >= 0 {
                cols.push(credit_col);
            }
            let blocked = cols
                .iter()
                .any(|col| self.formula_blocked(file_id, row, *col as usize));
            let stated = to_number(Some(&self.effective_value(file_id, row, balance_col)));
            let debit = if debit_col >= 0 {
                to_number(Some(&self.effective_value(file_id, row, debit_col as usize)))
            } else {
                None
            };
            let credit = if credit_col >= 0 {
                to_number(Some(&self.effective_value(file_id, row, credit_col as usize)))
            } else {
                None
            };
            let stated_present = stated.is_some();
            if stated_present && !seeded {
                running = match stated {
                    Some(value) => value,
                    None => 0.0,
                };
                seeded = true;
            } else if seeded {
                let credit_amount = match credit {
                    Some(value) => value,
                    None => 0.0,
                };
                let debit_amount = match debit {
                    Some(value) => value,
                    None => 0.0,
                };
                running += credit_amount - debit_amount;
            }
            if !seeded {
                continue;
            }
            if stated_present || debit.is_some() || credit.is_some() {
                out.available += 1;
            }
            if blocked {
                out.blocked += 1;
                out.rows.push(BalanceRow {
                    row,
                    blocked: true,
                    expected: None,
                    stated,
                });
            } else if stated_present {
                let stated_value = match stated {
                    Some(value) => value,
                    None => 0.0,
                };
                if (stated_value - running).abs() > 0.01 {
                    out.mismatch += 1;
                    out.rows.push(BalanceRow {
                        row,
                        blocked: false,
                        expected: Some(running),
                        stated,
                    });
                }
            }
        }
        out
    }

    pub fn save_policy(&mut self, days: &str, stored: bool) -> bool {
        let trimmed = days.trim();
        let parsed = if trimmed.is_empty() {
            Some(0.0_f64)
        } else {
            match trimmed.parse::<f64>() {
                Ok(value) if value.is_finite() => Some(value),
                _ => None,
            }
        };
        let parsed = match parsed {
            Some(value) if (1.0..=3650.0).contains(&value) => value,
            _ => return false,
        };
        self.policy.retain_days = parsed.floor() as i32;
        self.policy.ocr_stored = stored;
        true
    }

    pub fn remove_ocr_text(&mut self) {
        self.policy.ocr_text.clear();
        self.policy.ocr_stored = false;
        self.policy.last_removed = Some(FIXED_ISO.to_string());
    }
}

pub fn status_label(status: &str) -> String {
    match status {
        "queued" => "Queued".to_string(),
        "parsing" => "Parsing".to_string(),
        "review" => "Review".to_string(),
        "ready" => "Ready".to_string(),
        "failed" => "Failed".to_string(),
        _ => "Queued".to_string(),
    }
}

pub fn summary_text(summary: &BatchSummary) -> String {
    format!(
        "Queued {}, parsing {}, review {}, ready {}, failed {}.",
        summary.queued, summary.parsing, summary.review, summary.ready, summary.failed
    )
}

pub fn push_correction(
    state: &mut State,
    parse: &Parse,
    file_id: &str,
    row: usize,
    col: usize,
    raw_input: &str,
) -> bool {
    let corrected = raw_input.trim();
    if corrected.is_empty() {
        return false;
    }
    let original_cell = cell_at(Some(parse), row, col);
    let original = if is_unreadable(original_cell) {
        String::new()
    } else {
        match original_cell {
            Some(item) => item.value.clone(),
            None => String::new(),
        }
    };
    let limited: String = corrected.chars().take(200).collect();
    state.overrides.push(OverrideEntry {
        key: cell_key(file_id, row, col),
        file_id: file_id.to_string(),
        row,
        col,
        cell: cell_label(Some(parse), row, col as i32),
        original,
        corrected: limited,
        author: "Local reviewer".to_string(),
        timestamp: FIXED_ISO.to_string(),
    });
    if state.overrides.len() > MAX_OVERRIDES {
        state.overrides.truncate(MAX_OVERRIDES);
    }
    true
}

pub fn override_log_line(item: &OverrideEntry) -> String {
    let original = if item.original.is_empty() {
        "No value read (left empty)"
    } else {
        &item.original
    };
    format!(
        "{}: {} \u{2192} {} by {} at {}",
        item.cell, original, item.corrected, item.author, item.timestamp
    )
}
