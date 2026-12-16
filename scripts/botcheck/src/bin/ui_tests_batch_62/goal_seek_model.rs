use std::collections::BTreeMap;

const MAX_ITER: usize = 80;
const MAX_BRACKET: usize = 50;
const LIMIT: f64 = 1e9;
const TOL: f64 = 1e-6;

#[derive(Clone, Debug)]
pub struct Cell {
    pub value: Option<String>,
    pub formula: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Iteration {
    pub index: usize,
    pub value: f64,
    pub residual: f64,
}

#[derive(Clone, Debug)]
pub struct SolveResult {
    pub converged: bool,
    pub value: f64,
    pub residual: f64,
    pub iterations: Vec<Iteration>,
    pub engine: String,
    pub reason: String,
}

#[derive(Clone, Copy, Debug)]
struct LinearModel {
    slope: f64,
    intercept: f64,
}

pub struct GoalEnv {
    cells: BTreeMap<(i32, i32), Cell>,
    pub mutations: usize,
    pub writes: usize,
}

fn js_number_string(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

pub fn parse_ref(reference: &str) -> Option<(i32, i32)> {
    let trimmed = reference.trim();
    let mut chars = trimmed.chars().peekable();
    if chars.peek() == Some(&'$') {
        chars.next();
    }
    let mut letters = String::new();
    while let Some(&ch) = chars.peek() {
        if ch.is_ascii_alphabetic() {
            letters.push(ch.to_ascii_uppercase());
            chars.next();
        } else {
            break;
        }
    }
    if letters.is_empty() || letters.len() > 3 {
        return None;
    }
    if chars.peek() == Some(&'$') {
        chars.next();
    }
    let mut digits = String::new();
    while let Some(&ch) = chars.peek() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            chars.next();
        } else {
            break;
        }
    }
    if digits.is_empty() || chars.next().is_some() {
        return None;
    }
    let row = digits.parse::<i32>().ok()?;
    if row < 1 {
        return None;
    }
    let mut col = 0i32;
    for ch in letters.chars() {
        col = col * 26 + (ch as i32 - 64);
    }
    if col > 16384 {
        return None;
    }
    Some((row - 1, col - 1))
}

pub fn ref_of(row: i32, col: i32) -> String {
    let mut n = col + 1;
    let mut out = String::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        out.insert(0, char::from_u32((65 + rem) as u32).unwrap_or('A'));
        n = (n - 1) / 26;
    }
    format!("{out}{}", row + 1)
}

pub fn numeric(value: &str) -> Option<f64> {
    if value.is_empty() {
        return None;
    }
    let cleaned = value.replace(',', "");
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    match trimmed.parse::<f64>() {
        Ok(number) if number.is_finite() => Some(number),
        _ => None,
    }
}

fn eval_numeric_term(term: &str) -> Option<f64> {
    let mut factors = Vec::new();
    let mut ops = Vec::new();
    let mut current = String::new();
    for ch in term.chars() {
        if ch == '*' || ch == '/' {
            factors.push(current.clone());
            current.clear();
            ops.push(ch);
        } else {
            current.push(ch);
        }
    }
    factors.push(current);
    let mut result = match factors.first().and_then(|part| part.parse::<f64>().ok()) {
        Some(value) if value.is_finite() => value,
        _ => return None,
    };
    for (index, op) in ops.iter().enumerate() {
        let operand = match factors.get(index + 1).and_then(|part| part.parse::<f64>().ok()) {
            Some(value) if value.is_finite() => value,
            _ => return None,
        };
        if *op == '*' {
            result *= operand;
        } else {
            if operand == 0.0 {
                return None;
            }
            result /= operand;
        }
    }
    Some(result)
}

fn normalize_formula(formula: &str) -> String {
    let trimmed = formula.trim_start();
    let without_equals = trimmed.strip_prefix('=').unwrap_or(trimmed);
    without_equals
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '$')
        .collect::<String>()
        .to_uppercase()
}

fn linear_model(formula: &str, changing_ref: &str) -> Option<LinearModel> {
    let clean = normalize_formula(formula);
    let variable = normalize_formula(changing_ref);
    if clean.is_empty() || variable.is_empty() {
        return None;
    }
    let mut terms = Vec::new();
    let mut current = String::new();
    for ch in clean.chars() {
        if (ch == '+' || ch == '-') && !current.is_empty() {
            terms.push(current);
            current = String::new();
        }
        current.push(ch);
    }
    if !current.is_empty() {
        terms.push(current);
    }
    if terms.is_empty() {
        return None;
    }
    let mut slope = 0.0;
    let mut intercept = 0.0;
    for raw_term in terms {
        let mut term = raw_term.as_str();
        let mut sign = 1.0;
        if let Some(rest) = term.strip_prefix('+') {
            term = rest;
        } else if let Some(rest) = term.strip_prefix('-') {
            sign = -1.0;
            term = rest;
        }
        if term.is_empty() {
            return None;
        }
        if !term.contains(&variable) {
            let constant = eval_numeric_term(term)?;
            intercept += sign * constant;
            continue;
        }
        let coefficient = if term == variable {
            Some(1.0)
        } else if let Some(rest) = term.strip_prefix(&variable) {
            if let Some(number) = rest.strip_prefix('*') {
                number.parse::<f64>().ok()
            } else if let Some(number) = rest.strip_prefix('/') {
                number.parse::<f64>().ok().and_then(|parsed| {
                    if parsed == 0.0 {
                        None
                    } else {
                        Some(1.0 / parsed)
                    }
                })
            } else {
                None
            }
        } else if let Some(rest) = term.strip_suffix(&variable) {
            rest.strip_suffix('*')
                .and_then(|number| number.parse::<f64>().ok())
        } else {
            None
        };
        let coefficient = coefficient?;
        if !coefficient.is_finite() {
            return None;
        }
        slope += sign * coefficient;
    }
    Some(LinearModel { slope, intercept })
}

enum Token {
    Number(f64),
    Word(String),
    Op(char),
}

fn tokenize(source: &str) -> Option<Vec<Token>> {
    let chars = source.chars().collect::<Vec<_>>();
    let mut index = 0;
    let mut tokens = Vec::new();
    while index < chars.len() {
        let ch = chars[index];
        if ch.is_whitespace() {
            index += 1;
            continue;
        }
        if ch.is_ascii_digit() || ch == '.' {
            let start = index;
            while index < chars.len() && (chars[index].is_ascii_digit() || chars[index] == '.') {
                index += 1;
            }
            if index < chars.len() && (chars[index] == 'e' || chars[index] == 'E') {
                index += 1;
                if index < chars.len() && (chars[index] == '+' || chars[index] == '-') {
                    index += 1;
                }
                while index < chars.len() && chars[index].is_ascii_digit() {
                    index += 1;
                }
            }
            let raw = chars[start..index].iter().collect::<String>();
            let value = raw.parse::<f64>().ok()?;
            tokens.push(Token::Number(value));
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '$' {
            let start = index;
            while index < chars.len()
                && (chars[index].is_ascii_alphanumeric() || chars[index] == '$')
            {
                index += 1;
            }
            let word = chars[start..index].iter().collect::<String>();
            tokens.push(Token::Word(word));
            continue;
        }
        if "+-*/^()".contains(ch) {
            tokens.push(Token::Op(ch));
            index += 1;
            continue;
        }
        return None;
    }
    Some(tokens)
}

struct ExprParser<'a> {
    tokens: Vec<Token>,
    position: usize,
    env: &'a GoalEnv,
    changing: (i32, i32),
    candidate: f64,
}

impl<'a> ExprParser<'a> {
    fn peek_op(&self) -> Option<char> {
        match self.tokens.get(self.position) {
            Some(Token::Op(op)) => Some(*op),
            _ => None,
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        let token = self.tokens.get(self.position)?;
        match token {
            Token::Number(value) => {
                let value = *value;
                self.position += 1;
                Some(value)
            }
            Token::Word(word) => {
                let word = word.clone();
                self.position += 1;
                let (row, col) = parse_ref(&word)?;
                if (row, col) == self.changing {
                    return Some(self.candidate);
                }
                let cell = self.env.cell_data(row, col);
                match cell.and_then(|data| data.value.as_deref()) {
                    Some(value) if !value.is_empty() => {
                        Some(numeric(value).unwrap_or(0.0))
                    }
                    _ => Some(0.0),
                }
            }
            Token::Op('(') => {
                self.position += 1;
                let value = self.parse_expression(0)?;
                if self.peek_op() != Some(')') {
                    return None;
                }
                self.position += 1;
                Some(value)
            }
            Token::Op('-') | Token::Op('+') => {
                let sign = if matches!(token, Token::Op('-')) { -1.0 } else { 1.0 };
                self.position += 1;
                let value = self.parse_primary()?;
                Some(sign * value)
            }
            _ => None,
        }
    }

    fn parse_expression(&mut self, min_prec: i32) -> Option<f64> {
        let mut left = self.parse_primary()?;
        loop {
            let Some(op) = self.peek_op() else {
                break;
            };
            let prec = match op {
                '+' | '-' => 3,
                '*' | '/' => 4,
                '^' => 5,
                _ => break,
            };
            if prec < min_prec {
                break;
            }
            self.position += 1;
            let right = self.parse_expression(if op == '^' { prec } else { prec + 1 })?;
            left = match op {
                '+' => left + right,
                '-' => left - right,
                '*' => left * right,
                '/' => {
                    if right == 0.0 {
                        return None;
                    }
                    left / right
                }
                '^' => left.powf(right),
                _ => return None,
            };
        }
        Some(left)
    }
}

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

    fn cell_data(&self, row: i32, col: i32) -> Option<&Cell> {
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
