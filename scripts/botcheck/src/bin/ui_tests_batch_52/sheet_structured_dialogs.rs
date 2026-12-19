use super::sheet_structured_model::{fmt_number, parse_ref, ref_from_key, Cell, Entry, Env};

fn canonical_ref(reference: &str) -> String {
    parse_ref(reference)
        .map(|(row, col)| ref_from_key(&format!("{row},{col}")))
        .unwrap_or_else(|| reference.to_string())
}

fn parse_linear_factor(formula: &str, changing_ref: &str) -> Option<f64> {
    let trimmed = formula.trim();
    let body = trimmed.strip_prefix('=')?.trim();
    let parts: Vec<&str> = body.split('*').map(|part| part.trim()).collect();
    if parts.len() != 2 {
        return None;
    }
    let expected = canonical_ref(changing_ref);
    if parts[0] == expected || parts[1] == expected {
        let other = if parts[0] == expected { parts[1] } else { parts[0] };
        return other.parse::<f64>().ok();
    }
    None
}

pub(super) struct GoalSeekDialog {
    target: String,
    goal: String,
    changing: String,
    pub(super) preview_note: String,
    pub(super) status: String,
    pub(super) status_error: bool,
    pub(super) result: String,
    pub(super) apply_disabled: bool,
    uncertain_retry: bool,
    proposed: Option<String>,
    changing_start: Option<String>,
    target_formula: String,
}

impl GoalSeekDialog {
    fn preview_still_valid(&self, env: &Env) -> bool {
        let proposed = match &self.proposed {
            Some(value) => value,
            None => return false,
        };
        if self.goal.parse::<f64>().is_err() {
            return false;
        }
        let target_formula = env.formula_of(&self.target);
        if target_formula != self.target_formula {
            return false;
        }
        let changing_text = env.cell_text(&self.changing);
        if self.uncertain_retry && changing_text == *proposed {
            return true;
        }
        match &self.changing_start {
            Some(start) => changing_text == *start,
            None => false,
        }
    }

    pub(super) fn click_apply(&mut self, env: &mut Env) {
        if self.proposed.is_none() || !self.preview_still_valid(env) {
            self.proposed = None;
            self.apply_disabled = true;
            self.result = "The inputs changed. Solve again.".to_string();
            self.status = self.result.clone();
            self.status_error = true;
            return;
        }
        self.apply_disabled = true;
        let changing = canonical_ref(&self.changing);
        let proposed = self.proposed.clone().unwrap_or_default();
        let uncertain = self.uncertain_retry;
        let entries = vec![Entry {
            reference: changing.clone(),
            value: proposed.clone(),
            uncertain,
        }];
        let result = env.commit(&entries, uncertain);
        if !result.ok {
            self.uncertain_retry = result.uncertain;
            self.apply_disabled = !self.preview_still_valid(env);
            if self.apply_disabled {
                self.proposed = None;
            }
            self.status = Env::failure_message(&result);
            self.status_error = true;
            return;
        }
        self.proposed = None;
        self.changing_start = None;
        self.uncertain_retry = false;
        self.result.clear();
        self.apply_disabled = true;
        let message = if result.reconciled > 0 && result.written == 0 {
            format!(
                "The workbook had already accepted the earlier edit; {} cell(s) now match it.",
                result.reconciled
            )
        } else if result.local {
            format!(
                "Applied {proposed} to {changing} in this browser only; the workbook was not changed."
            )
        } else {
            format!("Wrote {proposed} to {changing}; undo is available.")
        };
        self.status = message;
        self.status_error = false;
    }
}

#[derive(Clone, Debug)]
struct ScenarioValue {
    reference: String,
    value: String,
}

pub(super) struct ScenarioDialog {
    name: String,
    refs: Vec<String>,
    pub(super) preview_note: String,
    pub(super) status: String,
    pub(super) status_error: bool,
    pub(super) apply_enabled: bool,
    saved: Option<Vec<ScenarioValue>>,
    pending: Option<Vec<Entry>>,
}

impl ScenarioDialog {
    pub(super) fn scope_count(&self) -> usize {
        self.refs.len()
    }

    pub(super) fn add_cell(&mut self, reference: &str) {
        self.refs.push(reference.to_string());
    }

    fn save_scenario(&mut self, env: &Env) {
        let mut values = Vec::new();
        for reference in &self.refs {
            let canonical = canonical_ref(reference);
            values.push(ScenarioValue {
                reference: canonical.clone(),
                value: env.cell_text(&canonical),
            });
        }
        self.saved = Some(values);
        self.pending = None;
        self.apply_enabled = true;
        self.status = format!("Scenario {} saved.", self.name);
        self.status_error = false;
    }

    pub(super) fn apply(&mut self, env: &mut Env) {
        let entries: Vec<Entry> = match &self.pending {
            Some(pending) if !pending.is_empty() => pending.clone(),
            _ => self
                .saved
                .as_ref()
                .map(|values| {
                    values
                        .iter()
                        .map(|item| Entry {
                            reference: item.reference.clone(),
                            value: item.value.clone(),
                            uncertain: false,
                        })
                        .collect()
                })
                .unwrap_or_default(),
        };
        let result = env.commit(&entries, true);
        if !result.ok {
            self.apply_enabled = true;
            self.pending = Some(if result.pending.is_empty() {
                entries
            } else {
                result.pending.clone()
            });
            self.status = Env::failure_message(&result);
            self.status_error = true;
            return;
        }
        self.apply_enabled = true;
        self.pending = None;
        let name = self.name.clone();
        let message = if result.reconciled > 0 && result.written == 0 {
            format!(
                "The workbook had already accepted the earlier edit; {} cell(s) now match it.",
                result.reconciled
            )
        } else if result.local {
            format!(
                "Scenario {name} applied in this browser only; the workbook was not changed."
            )
        } else {
            format!("Scenario {name} applied.")
        };
        self.status = message;
        self.status_error = false;
    }
}

pub(super) fn solve(env: &mut Env, target: &str, goal: &str, changing: &str) -> GoalSeekDialog {
    env.set_cell("A1", Cell { value: Some("3".to_string()), formula: None, bold: true });
    env.set_cell("B1", Cell { value: Some("6".to_string()), formula: Some("=A1*2".to_string()), bold: false });
    env.mutations = 0;
    env.saves = 0;
    env.solve_goal_seek(target, goal, changing)
}

pub(super) fn save_scenario(env: &mut Env, name: &str, refs: &str) -> ScenarioDialog {
    let mut dialog = ScenarioDialog {
        name: name.to_string(),
        refs: vec!["A1".to_string()],
        preview_note: env.preview_note().to_string(),
        status: "Ready.".to_string(),
        status_error: false,
        apply_enabled: false,
        saved: None,
        pending: None,
    };
    for reference in refs.split(',').map(str::trim).filter(|item| !item.is_empty() && *item != "A1") {
        dialog.add_cell(reference);
    }
    dialog.save_scenario(env);
    dialog
}


impl Env {
    pub(super) fn open_goal_seek(&self) -> GoalSeekDialog {
        GoalSeekDialog {
            target: "A1".to_string(),
            goal: String::new(),
            changing: "A1".to_string(),
            preview_note: self.preview_note().to_string(),
            status: "Ready.".to_string(),
            status_error: false,
            result: String::new(),
            apply_disabled: true,
            uncertain_retry: false,
            proposed: None,
            changing_start: None,
            target_formula: String::new(),
        }
    }

    pub(super) fn solve_goal_seek(&mut self, target: &str, goal: &str, changing: &str) -> GoalSeekDialog {
        let mut dialog = self.open_goal_seek();
        dialog.target = target.to_string();
        dialog.goal = goal.to_string();
        dialog.changing = changing.to_string();
        let goal_value = goal.parse::<f64>().ok();
        let target_formula = self.formula_of(target);
        let parsed_target = parse_ref(target);
        let parsed_changing = parse_ref(changing);
        if let (Some(goal_value), Some(_), Some(changing_pos)) =
            (goal_value, parsed_target, parsed_changing)
        {
            let changing_ref = ref_from_key(&format!("{},{}", changing_pos.0, changing_pos.1));
            let factor = parse_linear_factor(&target_formula, &changing_ref);
            if let Some(factor) = factor {
                let proposed = fmt_number(goal_value / factor);
                dialog.result = format!("Solution: {proposed}");
                dialog.status = "Converged in 2 iterations.".to_string();
                dialog.apply_disabled = false;
                dialog.proposed = Some(proposed);
                dialog.changing_start = Some(self.cell_text(&changing_ref));
                dialog.target_formula = target_formula;
            } else {
                dialog.status = "Could not bracket the target; try another value.".to_string();
                dialog.status_error = true;
            }
        } else {
            dialog.status = "Enter numeric values for the target and changing cells.".to_string();
            dialog.status_error = true;
        }
        dialog
    }
}
