use super::audit_eval_engine::evaluate;
use super::audit_graph_core::col_name;

pub fn selection_ref(selection: Option<(i64, i64)>) -> String {
    match selection {
        Some((row, col)) => format!("{}{}", col_name(col), row + 1),
        None => String::new(),
    }
}

pub fn jump_simulation(
    target: Option<(i64, i64, i64)>,
    active_index: i64,
) -> (Vec<i64>, Vec<[i64; 4]>) {
    let mut switches = Vec::new();
    let mut ranges = Vec::new();
    let (sheet_idx, row, col) = match target {
        Some(target) => target,
        None => return (switches, ranges),
    };
    if sheet_idx != active_index {
        switches.push(sheet_idx);
    }
    ranges.push([row, col, row, col]);
    (switches, ranges)
}

pub fn local_watch_value(cached: &str, formula: &str) -> String {
    if formula.is_empty() {
        return cached.to_string();
    }
    let result = evaluate(formula, None);
    if result.error.is_empty() {
        result.value
    } else {
        result.error
    }
}

pub fn arrow_count(origin: &str, active_sheet: i64, targets: &[(&str, i64)]) -> usize {
    targets
        .iter()
        .filter(|(id, sheet)| *id != origin && *sheet == active_sheet)
        .take(60)
        .count()
}

#[derive(Default)]
pub struct FormulaCell {
    pub text: String,
    pub formula: String,
    pub audit_value: Option<String>,
    pub has_class: bool,
}

impl FormulaCell {
    pub fn apply(&mut self) {
        if self.formula.is_empty() {
            if let Some(value) = self.audit_value.take() {
                self.text = value;
                self.has_class = false;
            }
            return;
        }
        if self.audit_value.is_none() {
            self.audit_value = Some(self.text.clone());
        }
        self.text = self.formula.clone();
        self.has_class = true;
    }
    pub fn restore(&mut self) {
        if let Some(value) = self.audit_value.take() {
            self.text = value;
            self.has_class = false;
        }
    }
}

pub struct FormulaView {
    pub showing: bool,
    pub events: Vec<bool>,
}

impl FormulaView {
    pub fn set(&mut self, enabled: bool, cell: &mut FormulaCell) -> bool {
        if self.showing == enabled {
            return self.showing;
        }
        self.showing = enabled;
        if enabled {
            cell.apply();
        } else {
            cell.restore();
        }
        self.events.push(self.showing);
        self.showing
    }
    pub fn toggle(&mut self, cell: &mut FormulaCell) -> bool {
        self.set(!self.showing, cell)
    }
}

pub struct WatchScheduler {
    pub watch_non_empty: bool,
    pub queued: bool,
    pub queue: usize,
}

impl WatchScheduler {
    pub fn schedule(&mut self) {
        if self.queued || !self.watch_non_empty {
            return;
        }
        self.queued = true;
        self.queue += 1;
    }
    pub fn flush_raf(&mut self) -> usize {
        let queued = self.queue;
        self.queue = 0;
        if queued > 0 {
            self.queued = false;
        }
        queued
    }
}
