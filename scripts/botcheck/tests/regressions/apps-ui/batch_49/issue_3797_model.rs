use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
struct CellData {
    formula: String,
    value: String,
}

#[derive(Clone, Debug)]
struct Preview {
    target: String,
    goal: f64,
    changing: String,
    proposed: f64,
    target_formula: String,
    changing_start: String,
    workbook: String,
    worksheet: usize,
}

struct GoalSeek {
    target_input: String,
    value_input: String,
    changing_input: String,
    cells: BTreeMap<(usize, usize), CellData>,
    workbook: String,
    worksheet: usize,
    reviewed: Option<Preview>,
    last_solution: Option<f64>,
    stale: bool,
    apply_disabled: bool,
    apply_label: String,
    result_text: String,
    status_text: String,
    focus_value: bool,
    writes: Vec<(String, String)>,
}

fn parse_ref(text: &str) -> Option<(usize, usize)> {
    let cleaned = text.replace('$', "").trim().to_ascii_uppercase();
    let split = cleaned.find(|ch: char| ch.is_ascii_digit())?;
    if split == 0 || split > 3 {
        return None;
    }
    let letters = &cleaned[..split];
    let digits = &cleaned[split..];
    if digits.is_empty() || !digits.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let mut col = 0usize;
    for ch in letters.chars() {
        if !ch.is_ascii_uppercase() {
            return None;
        }
        col = col * 26 + (ch as usize - 64);
    }
    let row = digits.parse::<usize>().ok()?;
    if row < 1 {
        return None;
    }
    Some((row - 1, col - 1))
}

fn upper_ref(text: &str) -> String {
    text.trim().to_ascii_uppercase()
}

fn fmt_value(value: f64) -> String {
    let rounded = (value * 1_000_000.0).round() / 1_000_000.0;
    if rounded.fract() == 0.0 {
        format!("{}", rounded as i64)
    } else {
        rounded.to_string()
    }
}

fn numeric(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|value| value.is_finite())
}

impl GoalSeek {
    fn new(
        cells: BTreeMap<(usize, usize), CellData>,
        target: &str,
        goal: &str,
        changing: &str,
    ) -> Self {
        Self {
            target_input: target.to_string(),
            value_input: goal.to_string(),
            changing_input: changing.to_string(),
            cells,
            workbook: "sheet-1".to_string(),
            worksheet: 0,
            reviewed: None,
            last_solution: None,
            stale: false,
            apply_disabled: true,
            apply_label: "Apply".to_string(),
            result_text: String::new(),
            status_text: String::new(),
            focus_value: false,
            writes: Vec::new(),
        }
    }

    fn cell(&self, pos: (usize, usize)) -> CellData {
        self.cells.get(&pos).cloned().unwrap_or_default()
    }

    fn formula_of(&self, pos: (usize, usize)) -> String {
        self.cell(pos).formula
    }

    fn cell_text(&self, pos: (usize, usize)) -> String {
        let data = self.cell(pos);
        if !data.value.is_empty() {
            data.value
        } else {
            data.formula
        }
    }

    fn cell_value(&self, reference: &str) -> String {
        match parse_ref(reference) {
            Some(pos) => self.cell(pos).value,
            None => String::new(),
        }
    }

    fn set_cell(&mut self, reference: &str, formula: &str, value: &str) {
        if let Some(pos) = parse_ref(reference) {
            self.cells.insert(
                pos,
                CellData {
                    formula: formula.to_string(),
                    value: value.to_string(),
                },
            );
        }
    }

    fn clear_preview(&mut self, announce_stale: bool) {
        self.last_solution = None;
        self.reviewed = None;
        self.apply_disabled = true;
        self.result_text.clear();
        if announce_stale {
            self.stale = true;
            self.apply_label = "Re-solve first".to_string();
            let message = "The inputs changed. Solve again.".to_string();
            self.result_text = message.clone();
            self.status_text = message;
        } else {
            self.stale = false;
            self.apply_label = "Apply".to_string();
        }
    }

    fn capture_preview(
        &self,
        target: &str,
        goal: f64,
        changing: &str,
        proposed: f64,
    ) -> Option<Preview> {
        let target_pos = parse_ref(target)?;
        let changing_pos = parse_ref(changing)?;
        Some(Preview {
            target: target.to_string(),
            goal,
            changing: changing.to_string(),
            proposed,
            target_formula: self.formula_of(target_pos),
            changing_start: self.cell_text(changing_pos),
            workbook: self.workbook.clone(),
            worksheet: self.worksheet,
        })
    }

    fn solve_linear(&self, target: &str, goal: f64, changing: &str) -> Option<f64> {
        let target_pos = parse_ref(target)?;
        let formula = self.formula_of(target_pos);
        let body = formula.strip_prefix('=')?;
        let (ref_part, op, factor_part) = if let Some(pos) = body.find('*') {
            (&body[..pos], '*', &body[pos + 1..])
        } else if let Some(pos) = body.find('/') {
            (&body[..pos], '/', &body[pos + 1..])
        } else {
            return None;
        };
        if upper_ref(ref_part) != upper_ref(changing) {
            return None;
        }
        let factor = factor_part.trim().parse::<f64>().ok()?;
        if factor == 0.0 {
            return None;
        }
        let coefficient = if op == '*' { factor } else { 1.0 / factor };
        let solution = goal / coefficient;
        if solution.is_finite() {
            Some(solution)
        } else {
            None
        }
    }

    fn solve(&mut self) {
        self.clear_preview(false);
        let target = upper_ref(&self.target_input);
        let changing = upper_ref(&self.changing_input);
        let goal = numeric(&self.value_input);
        let target_pos = parse_ref(&target);
        let changing_pos = parse_ref(&changing);
        let goal = match goal {
            Some(value) if target_pos.is_some() && changing_pos.is_some() => value,
            _ => {
                self.status_text =
                    "Enter numeric values for the target and changing cells.".to_string();
                self.focus_value = true;
                self.apply_disabled = true;
                return;
            }
        };
        match self.solve_linear(&target, goal, &changing) {
            Some(value) => {
                let proposed = fmt_value(value).parse::<f64>().unwrap_or(value);
                self.last_solution = Some(proposed);
                self.reviewed = self.capture_preview(&target, goal, &changing, proposed);
                self.result_text = format!("Solution: {}", fmt_value(proposed));
                self.status_text = "Converged in 1 iterations.".to_string();
                self.apply_disabled = false;
                self.stale = false;
                self.apply_label = "Apply".to_string();
            }
            None => {
                self.status_text = "Could not bracket the target; try another value.".to_string();
                self.apply_disabled = true;
            }
        }
    }

    fn invalidate_from_input(&mut self) {
        if self.reviewed.is_some() || self.last_solution.is_some() || self.stale {
            self.clear_preview(true);
        } else {
            self.result_text.clear();
        }
    }

    fn edit_input(&mut self, index: usize, value: &str) {
        match index {
            0 => self.target_input = value.to_string(),
            1 => self.value_input = value.to_string(),
            2 => self.changing_input = value.to_string(),
            _ => return,
        }
        self.invalidate_from_input();
    }

    fn set_input_silent(&mut self, index: usize, value: &str) {
        match index {
            0 => self.target_input = value.to_string(),
            1 => self.value_input = value.to_string(),
            2 => self.changing_input = value.to_string(),
            _ => {}
        }
    }

    fn preview_still_valid(&self) -> bool {
        let preview = match &self.reviewed {
            Some(value) => value,
            None => return false,
        };
        let inputs_target = upper_ref(&self.target_input);
        let inputs_changing = upper_ref(&self.changing_input);
        let inputs_goal = numeric(&self.value_input);
        if inputs_target != preview.target
            || inputs_changing != preview.changing
            || inputs_goal != Some(preview.goal)
        {
            return false;
        }
        if self.workbook != preview.workbook || self.worksheet != preview.worksheet {
            return false;
        }
        let target_pos = match parse_ref(&preview.target) {
            Some(value) => value,
            None => return false,
        };
        let changing_pos = match parse_ref(&preview.changing) {
            Some(value) => value,
            None => return false,
        };
        if self.formula_of(target_pos) != preview.target_formula {
            return false;
        }
        if self.cell_text(changing_pos) != preview.changing_start {
            return false;
        }
        true
    }

    fn apply(&mut self) {
        let reviewed = match self.reviewed.clone() {
            Some(value) => value,
            None => {
                self.clear_preview(true);
                return;
            }
        };
        if !self.preview_still_valid() {
            self.clear_preview(true);
            return;
        }
        self.apply_disabled = true;
        let changing = reviewed.changing.clone();
        let proposed = fmt_value(reviewed.proposed);
        self.writes.push((changing.clone(), proposed.clone()));
        if let Some(pos) = parse_ref(&changing) {
            let mut cell = self.cells.get(&pos).cloned().unwrap_or_default();
            cell.value = proposed.clone();
            self.cells.insert(pos, cell);
        }
        self.reviewed = None;
        self.last_solution = None;
        self.stale = false;
        self.apply_label = "Apply".to_string();
        self.status_text = format!("Wrote {proposed} to {changing}; undo is available.");
    }

    fn set_worksheet(&mut self, index: usize) {
        self.worksheet = index;
    }
}

fn base_cells() -> BTreeMap<(usize, usize), CellData> {
    let mut cells = BTreeMap::new();
    cells.insert(
        parse_ref("A1").unwrap_or((0, 0)),
        CellData {
            formula: String::new(),
            value: "3".to_string(),
        },
    );
    cells.insert(
        parse_ref("B1").unwrap_or((0, 1)),
        CellData {
            formula: "=A1*2".to_string(),
            value: "6".to_string(),
        },
    );
    cells.insert(
        parse_ref("C1").unwrap_or((0, 2)),
        CellData {
            formula: String::new(),
            value: "0".to_string(),
        },
    );
    cells.insert(
        parse_ref("D1").unwrap_or((0, 3)),
        CellData {
            formula: "=C1/2".to_string(),
            value: "0".to_string(),
        },
    );
    cells
}
