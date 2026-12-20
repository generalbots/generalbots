use super::*;

impl GoalEnv {
    pub fn new(seed: f64) -> Self {
        let mut cells = BTreeMap::new();
        let a1 = parse_ref("A1").unwrap_or((0, 0));
        let b1 = parse_ref("B1").unwrap_or((0, 1));
        let c1 = parse_ref("C1").unwrap_or((0, 2));
        cells.insert(
            a1,
            Cell {
                value: Some(js_number_string(seed)),
                formula: None,
            },
        );
        cells.insert(
            b1,
            Cell {
                value: Some(js_number_string(seed * 2.0)),
                formula: Some("=A1*2".to_string()),
            },
        );
        cells.insert(
            c1,
            Cell {
                value: Some("5".to_string()),
                formula: Some("=5".to_string()),
            },
        );
        Self {
            cells,
            mutations: 0,
            writes: 0,
        }
    }

    pub(super) fn cell_data(&self, row: i32, col: i32) -> Option<&Cell> {
        self.cells.get(&(row, col))
    }

    fn cell_value(&self, row: i32, col: i32) -> String {
        match self.cell_data(row, col) {
            Some(cell) => match &cell.value {
                Some(value) if !value.is_empty() => value.clone(),
                _ => cell.formula.clone().unwrap_or_default(),
            },
            None => String::new(),
        }
    }

    fn evaluate_formula(&self, formula: &str, changing: (i32, i32), candidate: f64) -> Option<f64> {
        let source = formula.trim_start();
        let source = source.strip_prefix('=').unwrap_or(source);
        let tokens = tokenize(source)?;
        if tokens.is_empty() {
            return None;
        }
        let mut parser = ExprParser {
            tokens,
            position: 0,
            env: self,
            changing,
            candidate,
        };
        let value = parser.parse_expression(0)?;
        if parser.position != parser.tokens.len() || !value.is_finite() {
            return None;
        }
        Some(value)
    }

    fn evaluate_at(&self, target: (i32, i32), changing: (i32, i32), candidate: f64) -> f64 {
        let formula = match self.cell_data(target.0, target.1) {
            Some(cell) => cell.formula.clone().unwrap_or_default(),
            None => String::new(),
        };
        if formula.is_empty() {
            let value = match self.cell_data(target.0, target.1) {
                Some(cell) => cell.value.clone().unwrap_or_default(),
                None => String::new(),
            };
            return numeric(&value).unwrap_or(f64::NAN);
        }
        match self.evaluate_formula(&formula, changing, candidate) {
            Some(value) => value,
            None => f64::NAN,
        }
    }

    pub fn solve(&self, target_ref: &str, target_value: &str, changing_ref: &str) -> SolveResult {
        let Some(target) = parse_ref(target_ref) else {
            return SolveResult {
                converged: false,
                value: f64::NAN,
                residual: f64::NAN,
                iterations: Vec::new(),
                engine: "simple".to_string(),
                reason: "invalid".to_string(),
            };
        };
        let Some(changing) = parse_ref(changing_ref) else {
            return SolveResult {
                converged: false,
                value: f64::NAN,
                residual: f64::NAN,
                iterations: Vec::new(),
                engine: "simple".to_string(),
                reason: "invalid".to_string(),
            };
        };
        let Some(value) = numeric(target_value) else {
            return SolveResult {
                converged: false,
                value: f64::NAN,
                residual: f64::NAN,
                iterations: Vec::new(),
                engine: "simple".to_string(),
                reason: "invalid".to_string(),
            };
        };
        let start = numeric(&self.cell_value(changing.0, changing.1));
        let origin = start.unwrap_or(0.0);
        let residual = |x: f64| -> f64 {
            let evaluated = self.evaluate_at(target, changing, x);
            if !evaluated.is_finite() {
                return f64::NAN;
            }
            evaluated - value
        };
        let mut iterations = Vec::new();
        let engine = "local".to_string();
        let mut record = |x: f64, r: f64| {
            let item = Iteration {
                index: iterations.len(),
                value: x,
                residual: r,
            };
            iterations.push(item);
        };
        let finish = |converged: bool,
                      x: f64,
                      r: f64,
                      reason: &str,
                      iterations: Vec<Iteration>|
         -> SolveResult {
            SolveResult {
                converged,
                value: x,
                residual: r,
                iterations,
                engine: engine.clone(),
                reason: if converged {
                    "ok".to_string()
                } else {
                    reason.to_string()
                },
            }
        };
        let close = |r: f64| r.is_finite() && r.abs() <= TOL;
        let crosses = |fa: f64, fb: f64| fa.is_finite() && fb.is_finite() && fa * fb <= 0.0;

        let r0 = residual(origin);
        record(origin, r0);
        if close(r0) {
            return finish(true, origin, r0, "ok", iterations);
        }

        let formula = match self.cell_data(target.0, target.1) {
            Some(cell) => cell.formula.clone().unwrap_or_default(),
            None => String::new(),
        };
        let changing_name = ref_of(changing.0, changing.1);
        let model = linear_model(&formula, &changing_name);
        let hint = model.and_then(|model| {
            if model.slope == 0.0 {
                None
            } else {
                Some((value - model.intercept) / model.slope)
            }
        });
        if let Some(hint) = hint {
            if hint.is_finite() && hint.abs() <= LIMIT {
                let rh = residual(hint);
                record(hint, rh);
                if close(rh) {
                    return finish(true, hint, rh, "ok", iterations);
                }
            }
        }

        let base = 1.0f64.max(origin.abs() * 0.1);
        let directions = [1.0, -1.0];
        let mut bracket: Option<(f64, f64, f64)> = None;
        for direction in directions {
            if bracket.is_some() {
                break;
            }
            let mut prev_x = origin;
            let mut prev_f = r0;
            for step in 1..=MAX_BRACKET {
                let span = base * 2f64.powi((step - 1) as i32);
                let x = (origin + direction * span).clamp(-LIMIT, LIMIT);
                if step > 1 && x == prev_x {
                    break;
                }
                let fx = residual(x);
                record(x, fx);
                if close(fx) {
                    return finish(true, x, fx, "ok", iterations);
                }
                if !fx.is_finite() {
                    break;
                }
                if crosses(prev_f, fx) {
                    bracket = Some((prev_x, prev_f, x));
                    break;
                }
                prev_x = x;
                prev_f = fx;
            }
        }
        let Some((mut left, mut fleft, mut right)) = bracket else {
            return finish(false, origin, r0, "nobacket", iterations);
        };
        let mut best_x = (left + right) / 2.0;
        let mut best_r = residual(best_x);
        for _index in 1..=MAX_ITER {
            let mid = (left + right) / 2.0;
            let fmid = residual(mid);
            record(mid, fmid);
            best_x = mid;
            best_r = fmid;
            if !fmid.is_finite() {
                break;
            }
            if close(fmid) || (right - left).abs() <= TOL * 1.0f64.max(mid.abs()) {
                break;
            }
            if fleft * fmid <= 0.0 {
                right = mid;
            } else {
                left = mid;
                fleft = fmid;
            }
        }
        finish(close(best_r), best_x, best_r, "maxiter", iterations)
    }
}

pub fn fmt_value(value: f64) -> String {
    let rounded = (value * 1e6).round() / 1e6;
    if rounded == 0.0 {
        "0".to_string()
    } else {
        format!("{rounded}")
    }
}

pub struct GoalDialog {
    pub title: String,
    pub open: bool,
    pub inputs: Vec<String>,
    pub apply_disabled: bool,
    pub result_text: String,
    pub rows: Vec<(String, String, String)>,
}

impl GoalDialog {
    pub fn open() -> Self {
        Self {
            title: "Goal Seek".to_string(),
            open: true,
            inputs: vec!["A1".to_string(), String::new(), "A1".to_string()],
            apply_disabled: true,
            result_text: String::new(),
            rows: Vec::new(),
        }
    }

    pub fn set_input(&mut self, index: usize, value: &str) {
        if let Some(slot) = self.inputs.get_mut(index) {
            *slot = value.to_string();
        }
    }

    pub fn solve(&mut self, env: &GoalEnv) {
        let target = self
            .inputs
            .first()
            .map(|value| value.trim().to_uppercase())
            .unwrap_or_default();
        let goal = self.inputs.get(1).cloned().unwrap_or_default();
        let changing = self
            .inputs
            .get(2)
            .map(|value| value.trim().to_uppercase())
            .unwrap_or_default();
        self.result_text.clear();
        self.rows.clear();
        self.apply_disabled = true;
        let Some(goal_value) = numeric(&goal) else {
            return;
        };
        if parse_ref(&target).is_none() || parse_ref(&changing).is_none() {
            return;
        }
        let result = env.solve(&target, &goal_value.to_string(), &changing);
        let shown = result
            .iterations
            .iter()
            .rev()
            .take(12)
            .rev()
            .collect::<Vec<_>>();
        for item in shown {
            self.rows.push((
                item.index.to_string(),
                fmt_value(item.value),
                fmt_value(item.residual),
            ));
        }
        if result.converged {
            self.result_text = format!("Solution: {}", fmt_value(result.value));
            self.apply_disabled = false;
        }
    }
}
