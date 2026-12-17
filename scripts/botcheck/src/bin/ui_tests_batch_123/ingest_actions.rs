use super::ingest_model::{
    cell_at, cell_label, col_name, detect_profile, is_data_row, is_low, FIXED_ISO,
};
use super::ingest_state::{
    ensure_parse, BatchSummary, Preview, PreviewCell, PreviewRow, State,
};

impl State {
    pub fn build_preview(&self, file_id: &str) -> Preview {
        let parse = match self.parses.get(file_id) {
            Some(parse) => parse,
            None => {
                return Preview {
                    file_id: file_id.to_string(),
                    rows: Vec::new(),
                    created_at: FIXED_ISO.to_string(),
                }
            }
        };
        let profile = detect_profile(Some(parse));
        let result = self.running_balance(file_id);
        let types = self.column_types(file_id);
        let mut inputs = Vec::new();
        if profile.columns.balance >= 0 {
            inputs.push(profile.columns.balance);
        }
        if profile.columns.debit >= 0 {
            inputs.push(profile.columns.debit);
        }
        if profile.columns.credit >= 0 {
            inputs.push(profile.columns.credit);
        }
        let mut rows = Vec::new();
        for row in 1..parse.rows.len() {
            if !is_data_row(parse, row) {
                continue;
            }
            let mut cells = Vec::new();
            for col in 0..parse.columns.len() {
                let raw = cell_at(Some(parse), row, col);
                let unconfirmed = is_low(raw) && !self.is_resolved(file_id, row, col);
                let blocked = unconfirmed
                    || (inputs.contains(&(col as i32))
                        && self.formula_blocked(file_id, row, col));
                let flag = result.rows.iter().find(|item| item.row == row);
                let is_balance =
                    profile.kind == "bank" && col as i32 == profile.columns.balance;
                let formula = if !blocked && is_balance {
                    if row == 1 {
                        format!("={}{}", col_name(col as i32), row + 1)
                    } else {
                        let credit = if profile.columns.credit >= 0 {
                            format!("{}{}", col_name(profile.columns.credit), row + 1)
                        } else {
                            "0".to_string()
                        };
                        let debit = if profile.columns.debit >= 0 {
                            format!("{}{}", col_name(profile.columns.debit), row + 1)
                        } else {
                            "0".to_string()
                        };
                        format!("={}{}+{}-{}", col_name(col as i32), row, credit, debit)
                    }
                } else {
                    String::new()
                };
                let status = if blocked {
                    "blocked".to_string()
                } else if is_balance
                    && matches!(flag, Some(item) if !item.blocked)
                {
                    "mismatch".to_string()
                } else {
                    "ok".to_string()
                };
                let value = if blocked {
                    String::new()
                } else {
                    self.effective_value(file_id, row, col)
                };
                let format = match types.get(col) {
                    Some(value) => value.clone(),
                    None => String::new(),
                };
                cells.push(PreviewCell {
                    label: cell_label(Some(parse), row, col as i32),
                    value,
                    format,
                    formula,
                    status,
                });
            }
            rows.push(PreviewRow { row, cells });
        }
        Preview {
            file_id: file_id.to_string(),
            rows,
            created_at: FIXED_ISO.to_string(),
        }
    }

    pub fn batch_summary(&self) -> BatchSummary {
        let mut out = BatchSummary {
            queued: 0,
            parsing: 0,
            review: 0,
            ready: 0,
            failed: 0,
            total: self.files.len(),
        };
        for file in &self.files {
            match file.status.as_str() {
                "queued" => out.queued += 1,
                "parsing" => out.parsing += 1,
                "review" => out.review += 1,
                "ready" => out.ready += 1,
                "failed" => out.failed += 1,
                _ => {}
            }
        }
        out
    }

    pub fn start_batch(&mut self) {
        for file in &mut self.files {
            if file.status != "queued" {
                continue;
            }
            let lower = file.name.to_lowercase();
            if lower.contains("corrupt") || lower.contains("bad") {
                file.status = "failed".to_string();
                file.error = format!("{}: parse failed (simulated)", file.name);
            } else {
                file.status = "parsing".to_string();
            }
        }
    }

    pub fn complete_batch(&mut self) {
        let mut ids = Vec::new();
        for file in &mut self.files {
            if file.status == "parsing" {
                file.status = "review".to_string();
                ids.push(file.id.clone());
            }
        }
        for id in ids {
            ensure_parse(self, &id);
        }
        if let Some(first) = self.files.iter().find(|file| file.status == "review") {
            self.active_file_id = first.id.clone();
        }
    }

    pub fn mark_ready(&mut self, file_id: &str) {
        for file in &mut self.files {
            if file.id == file_id && file.status == "review" {
                file.status = "ready".to_string();
            }
        }
    }

    pub fn activate(&mut self, file_id: &str) -> bool {
        let allowed = match self.files.iter().find(|file| file.id == file_id) {
            Some(file) => file.status != "failed",
            None => false,
        };
        if !allowed {
            return false;
        }
        self.active_file_id = file_id.to_string();
        ensure_parse(self, file_id);
        true
    }

}
