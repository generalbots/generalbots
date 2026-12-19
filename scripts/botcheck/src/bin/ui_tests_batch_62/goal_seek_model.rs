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


#[path = "goal_seek_model_part2.rs"]
mod goal_seek_model_part2;
pub use goal_seek_model_part2::{fmt_value, GoalDialog};
