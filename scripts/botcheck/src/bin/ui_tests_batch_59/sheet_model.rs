use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Ok,
    Reject,
    Offline,
    Deferred,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub ok: bool,
    pub status: String,
    pub before: String,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub text: String,
    pub status: String,
}

#[derive(Clone, Debug)]
pub struct PendingToken {
    reference: String,
    value: String,
    before: String,
    row: usize,
    col: usize,
}

#[derive(Clone, Debug)]
pub struct PendingPlan {
    token: PendingToken,
    reference: String,
    value: String,
    previous_formula: String,
    remaining: Vec<(String, String)>,
    total: usize,
}

#[derive(Clone, Debug)]
pub enum PlanResult {
    Done(bool),
    Pending(PendingPlan),
}

pub struct SheetEnv {
    pub mode: Mode,
    pub formula_input: String,
    cells: BTreeMap<String, String>,
    pub fetch_calls: Vec<String>,
    pub cell_updated: Vec<(usize, usize, String)>,
    pub reports: Vec<Report>,
    pub notifications: Vec<(String, bool)>,
    pub announcements: Vec<String>,
    pub pending_writes: BTreeSet<String>,
    pub range_requests: usize,
}

fn parse_cell_ref(reference: &str) -> Option<(usize, usize)> {
    let upper = reference.to_uppercase();
    let letters: String = upper.chars().take_while(|ch| ch.is_ascii_uppercase()).collect();
    let digits: String = upper.chars().skip(letters.len()).collect();
    if letters.is_empty() || digits.is_empty() || !digits.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let mut col = 0usize;
    for ch in letters.bytes() {
        col = col * 26 + (ch as usize - 64);
    }
    let row = digits.parse::<usize>().ok()?.checked_sub(1)?;
    Some((row, col - 1))
}

impl SheetEnv {
    pub fn new(mode: Mode) -> Self {
        let mut cells = BTreeMap::new();
        cells.insert("1,1".to_string(), "12".to_string());
        Self {
            mode,
            formula_input: "12".to_string(),
            cells,
            fetch_calls: Vec::new(),
            cell_updated: Vec::new(),
            reports: Vec::new(),
            notifications: Vec::new(),
            announcements: Vec::new(),
            pending_writes: BTreeSet::new(),
            range_requests: 0,
        }
    }

    fn report(&mut self, text: impl Into<String>, status: &str) {
        self.reports.push(Report {
            text: text.into(),
            status: status.to_string(),
        });
    }

    pub fn report_texts(&self) -> String {
        self.reports
            .iter()
            .map(|report| report.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn done_count(&self, needle: &str) -> usize {
        self.reports
            .iter()
            .filter(|report| report.status == "done" && report.text.contains(needle))
            .count()
    }

    fn failure_message(&self, status: &str, reference: &str) -> String {
        match status {
            "queued" => format!(
                "{reference} was not saved yet — the change is queued for the next connection."
            ),
            "stale" => format!(
                "Could not update {reference}. The workbook changed first, so the previous value was kept."
            ),
            _ => format!("Could not update {reference}. The previous value was kept."),
        }
    }

    fn begin_commit(&mut self, reference: &str, value: &str) -> (Outcome, Option<PendingToken>) {
        let (row, col) = parse_cell_ref(reference).unwrap_or((0, 0));
        let key = format!("{row},{col}");
        let before = self.cells.get(&key).cloned().unwrap_or_default();
        self.fetch_calls.push(reference.to_string());
        self.pending_writes.insert("wb1".to_string());
        let token = PendingToken {
            reference: reference.to_string(),
            value: value.to_string(),
            before: before.clone(),
            row,
            col,
        };
        if self.mode == Mode::Deferred {
            let outcome = Outcome {
                ok: false,
                status: "pending".to_string(),
                before,
                error: None,
            };
            return (outcome, Some(token));
        }
        let status = match self.mode {
            Mode::Ok => "committed",
            Mode::Reject => "rejected",
            Mode::Offline => "queued",
            Mode::Deferred => "rejected",
        };
        (self.finish_commit(&token, status), None)
    }

    fn finish_commit(&mut self, token: &PendingToken, status: &str) -> Outcome {
        self.pending_writes.remove("wb1");
        if status == "committed" {
            let key = format!("{},{}", token.row, token.col);
            self.cells.insert(key, token.value.clone());
            self.range_requests += 1;
            self.cell_updated
                .push((token.row, token.col, token.value.clone()));
            return Outcome {
                ok: true,
                status: "committed".to_string(),
                before: token.before.clone(),
                error: None,
            };
        }
        if self.formula_input == token.value {
            self.formula_input = token.before.clone();
        }
        let message = self.failure_message(status, &token.reference);
        self.notifications.push((message.clone(), true));
        self.announcements.push(message.clone());
        Outcome {
            ok: false,
            status: status.to_string(),
            before: token.before.clone(),
            error: Some(message),
        }
    }

    pub fn commit_cell(&mut self, reference: &str, value: &str) -> Outcome {
        let (outcome, token) = self.begin_commit(reference, value);
        match token {
            Some(token) => self.finish_commit(&token, "rejected"),
            None => outcome,
        }
    }

    fn step_failure_text(&self, reference: &str, status: &str) -> String {
        match status {
            "queued" => format!(
                "Cell '{reference}' is queued and has not been saved yet. Review the change before relying on it."
            ),
            "stale" => format!(
                "Could not update {reference}. The workbook changed first; the previous value was kept."
            ),
            _ => format!(
                "Could not update {reference}. The previous value was kept. Review the change and try again."
            ),
        }
    }

    fn execute_step_sync(&mut self, reference: &str, value: &str) -> bool {
        let previous = self.formula_input.clone();
        self.formula_input = value.to_string();
        self.report(format!("Updating cell '{reference}'…"), "info");
        let outcome = self.commit_cell(reference, value);
        if outcome.status == "committed" {
            self.report(format!("Cell '{reference}' = {value}"), "done");
            true
        } else {
            if self.formula_input == value {
                self.formula_input = previous;
            }
            let message = self.step_failure_text(reference, &outcome.status);
            self.report(message, "warn");
            false
        }
    }

    fn finish_plan(&mut self, failed: usize, total: usize) -> bool {
        if failed > 0 {
            self.report(
                format!(
                    "Automation FAILED — {failed} of {total} steps did not complete (nothing was changed)"
                ),
                "warn",
            );
            false
        } else {
            self.report(
                format!("Automation complete: {total}/{total} steps"),
                "done",
            );
            true
        }
    }

    pub fn run_plan(&mut self, steps: &[(String, String)]) -> PlanResult {
        if self.mode == Mode::Deferred {
            let (reference, value) = steps
                .first()
                .cloned()
                .unwrap_or_else(|| ("B2".to_string(), String::new()));
            let previous_formula = self.formula_input.clone();
            self.formula_input = value.clone();
            self.report(format!("Updating cell '{reference}'…"), "info");
            let (_outcome, token) = self.begin_commit(&reference, &value);
            if let Some(token) = token {
                return PlanResult::Pending(PendingPlan {
                    token,
                    reference,
                    value,
                    previous_formula,
                    remaining: steps.iter().skip(1).cloned().collect(),
                    total: steps.len(),
                });
            }
        }
        let mut failed = 0usize;
        for (reference, value) in steps {
            if !self.execute_step_sync(reference, value) {
                failed += 1;
                break;
            }
        }
        let result = self.finish_plan(failed, steps.len());
        PlanResult::Done(result)
    }

    pub fn resolve_pending_plan(&mut self, pending: PendingPlan, status: &str) -> bool {
        let outcome = self.finish_commit(&pending.token, status);
        let mut failed = 0usize;
        if outcome.status == "committed" {
            self.report(
                format!("Cell '{}' = {}", pending.reference, pending.value),
                "done",
            );
        } else {
            if self.formula_input == pending.value {
                self.formula_input = pending.previous_formula;
            }
            let message = self.step_failure_text(&pending.reference, &outcome.status);
            self.report(message, "warn");
            failed = 1;
        }
        if failed == 0 {
            for (reference, value) in &pending.remaining {
                if !self.execute_step_sync(reference, value) {
                    failed += 1;
                    break;
                }
            }
        }
        self.finish_plan(failed, pending.total)
    }

    pub fn keyboard_enter(&mut self, value: &str) -> Outcome {
        self.formula_input = value.to_string();
        self.commit_cell("B2", value)
    }
}

pub fn plan(value: &str, extra: Option<(&str, &str)>) -> Vec<(String, String)> {
    let mut steps = vec![("B2".to_string(), value.to_string())];
    if let Some((reference, cell_value)) = extra {
        steps.push((reference.to_string(), cell_value.to_string()));
    }
    steps
}
