use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub fn key_of(ws: usize, row: i64, col: i64) -> String {
    format!("{ws}:{row}:{col}")
}

pub fn coord_of(key: &str) -> (usize, i64, i64) {
    let mut parts = key.split(':');
    let ws = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let row = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let col = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    (ws, row, col)
}

pub fn col_index(name: &str) -> i64 {
    let mut n = 0i64;
    for byte in name.bytes() {
        n = n * 26 + (byte as i64 - 64);
    }
    n - 1
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellOp {
    pub id: String,
    pub actor: String,
    pub clock: i64,
    pub cell: String,
    pub value: Option<String>,
}

pub fn dominates(left: &CellOp, right: &CellOp) -> bool {
    let rank_l = (left.clock, left.actor.as_str(), left.id.as_str());
    let rank_r = (right.clock, right.actor.as_str(), right.id.as_str());
    rank_l > rank_r
}

#[derive(Clone, Debug, Default)]
pub struct CellState {
    pub winners: BTreeMap<String, CellOp>,
}

impl CellState {
    pub fn apply(&mut self, op: CellOp) -> bool {
        if let Some(current) = self.winners.get(&op.cell) {
            if !dominates(&op, current) {
                return false;
            }
        }
        self.winners.insert(op.cell.clone(), op);
        true
    }

    pub fn op(&self, cell: &str) -> Option<CellOp> {
        self.winners.get(cell).cloned()
    }

    pub fn max_clock(&self) -> i64 {
        self.winners
            .values()
            .map(|op| op.clock)
            .max()
            .unwrap_or(0)
    }

    pub fn size(&self) -> usize {
        self.winners.len()
    }
}

#[derive(Clone, Debug, Default)]
pub struct UndoRecord {
    pub changes: Vec<(String, Option<String>, Option<String>)>,
}

#[derive(Clone, Debug, Default)]
pub struct UndoBucket {
    pub undo: Vec<UndoRecord>,
    pub redo: Vec<UndoRecord>,
}

#[derive(Clone, Debug, Default)]
pub struct UndoState {
    pub stacks: BTreeMap<String, UndoBucket>,
    pub clock: i64,
}

#[derive(Clone, Debug, Default)]
pub struct StepOp {
    pub cell: String,
    pub value: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct UndoOutcome {
    pub ok: bool,
    pub reason: String,
    pub ops: Vec<StepOp>,
    pub skipped: Vec<String>,
}

impl UndoState {
    pub fn observe(&mut self, value: i64) {
        if value > self.clock {
            self.clock = value;
        }
    }

    pub fn reset(&mut self, value: i64) {
        self.stacks.clear();
        self.clock = value;
    }

    pub fn record(
        &mut self,
        actor: &str,
        cell: &str,
        before: Option<String>,
        after: Option<String>,
    ) {
        let bucket = self.stacks.entry(actor.to_string()).or_default();
        bucket.undo.push(UndoRecord {
            changes: vec![(cell.to_string(), before, after)],
        });
        bucket.redo.clear();
    }

    pub fn depth(&self, actor: &str) -> (usize, usize) {
        let bucket = self.stacks.get(actor);
        match bucket {
            Some(found) => (found.undo.len(), found.redo.len()),
            None => (0, 0),
        }
    }

    pub fn step(&mut self, actor: &str, direction: &str, state: &CellState) -> UndoOutcome {
        let bucket = self.stacks.entry(actor.to_string()).or_default();
        let is_redo = direction == "redo";
        let record = if is_redo {
            bucket.redo.pop()
        } else {
            bucket.undo.pop()
        };
        let Some(record) = record else {
            return UndoOutcome {
                ok: false,
                reason: "empty".to_string(),
                ..UndoOutcome::default()
            };
        };
        let mut ops = Vec::new();
        let mut skipped = Vec::new();
        for (cell, before, after) in &record.changes {
            let winner = state.op(cell);
            match winner {
                Some(winner) if winner.actor == actor => {
                    let value = if is_redo { after.clone() } else { before.clone() };
                    ops.push(StepOp {
                        cell: cell.clone(),
                        value,
                    });
                }
                _ => skipped.push(cell.clone()),
            }
        }
        if ops.is_empty() {
            return UndoOutcome {
                ok: false,
                reason: "overwritten".to_string(),
                ops,
                skipped,
            };
        }
        if is_redo {
            bucket.undo.push(record);
        } else {
            bucket.redo.push(record);
        }
        UndoOutcome {
            ok: true,
            reason: String::new(),
            ops,
            skipped,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Collab {
    pub cells: CellState,
    pub undo: UndoState,
}

#[derive(Clone, Debug, Default)]
pub struct Metrics {
    pub materializations: usize,
    pub scratch_sessions: usize,
    pub loads: usize,
    pub saves: usize,
    pub accepted: usize,
    pub stale: usize,
    pub replays: usize,
    pub undo: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Store {
    pub workbook: Value,
    pub oplog_version: i64,
    pub ops: Vec<Value>,
    pub writes: usize,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub key: String,
    pub id: String,
    pub user: String,
    pub workbook: Value,
    pub ops: Vec<Value>,
    pub version: i64,
    pub dirty: bool,
    pub deleted: bool,
    pub save_count: usize,
}

pub struct Server {
    pub store: Store,
    pub metrics: Metrics,
    pub sessions: BTreeMap<String, Session>,
    pub collab: BTreeMap<String, Collab>,
}

pub fn opt_to_value(value: Option<String>) -> Value {
    match value {
        Some(text) => Value::String(text),
        None => Value::Null,
    }
}

pub fn value_to_opt(value: Option<&Value>) -> Option<String> {
    match value {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(text.clone()),
        Some(Value::Number(number)) => Some(number.to_string()),
        Some(Value::Bool(flag)) => Some(flag.to_string()),
        Some(other) => Some(other.to_string()),
    }
}

pub fn numeric(value: &Value) -> i64 {
    value
        .as_i64()
        .or_else(|| value.as_f64().map(|number| number as i64))
        .unwrap_or(0)
}

fn number_to_js_string(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if value.fract() == 0.0 && value.abs() < 1e21 {
        return format!("{}", value as i64);
    }
    format!("{value}")
}

fn eval_expression(expression: &str) -> Result<f64, ()> {
    struct Parser<'a> {
        bytes: &'a [u8],
        at: usize,
    }
    impl<'a> Parser<'a> {
        fn skip(&mut self) {
            while self.at < self.bytes.len() && (self.bytes[self.at] as char).is_whitespace() {
                self.at += 1;
            }
        }
        fn peek(&mut self) -> Option<u8> {
            self.skip();
            self.bytes.get(self.at).copied()
        }
        fn parse_expr(&mut self) -> Result<f64, ()> {
            let mut value = self.parse_term()?;
            loop {
                match self.peek() {
                    Some(b'+') => {
                        self.at += 1;
                        value += self.parse_term()?;
                    }
                    Some(b'-') => {
                        self.at += 1;
                        value -= self.parse_term()?;
                    }
                    _ => break,
                }
            }
            Ok(value)
        }
        fn parse_term(&mut self) -> Result<f64, ()> {
            let mut value = self.parse_factor()?;
            loop {
                match self.peek() {
                    Some(b'*') => {
                        self.at += 1;
                        value *= self.parse_factor()?;
                    }
                    Some(b'/') => {
                        self.at += 1;
                        let divisor = self.parse_factor()?;
                        if divisor == 0.0 {
                            return Err(());
                        }
                        value /= divisor;
                    }
                    _ => break,
                }
            }
            Ok(value)
        }
        fn parse_factor(&mut self) -> Result<f64, ()> {
            match self.peek() {
                Some(b'+') => {
                    self.at += 1;
                    self.parse_factor()
                }
                Some(b'-') => {
                    self.at += 1;
                    Ok(-self.parse_factor()?)
                }
                Some(b'(') => {
                    self.at += 1;
                    let value = self.parse_expr()?;
                    if self.peek() != Some(b')') {
                        return Err(());
                    }
                    self.at += 1;
                    Ok(value)
                }
                Some(byte) if (byte as char).is_ascii_digit() || byte == b'.' => {
                    let start = self.at;
                    while self.at < self.bytes.len()
                        && ((self.bytes[self.at] as char).is_ascii_digit()
                            || self.bytes[self.at] == b'.')
                    {
                        self.at += 1;
                    }
                    let text = std::str::from_utf8(&self.bytes[start..self.at]).map_err(|_| ())?;
                    text.parse::<f64>().map_err(|_| ())
                }
                _ => Err(()),
            }
        }
    }
    let mut parser = Parser {
        bytes: expression.as_bytes(),
        at: 0,
    };
    let value = parser.parse_expr()?;
    parser.skip();
    if parser.at != parser.bytes.len() || !value.is_finite() {
        return Err(());
    }
    Ok(value)
}

fn compiled_regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(regex) => regex,
        Err(error) => {
            assert!(false, "regex {pattern}: {error}");
            loop {}
        }
    }
}

pub fn eval_formula(text: &str, worksheet: &Value) -> String {
    let expression = if text.len() > 1 { &text[1..] } else { "" };
    let reference = compiled_regex(r"\b([A-Z]+)([0-9]+)\b");
    let mut replaced = String::new();
    let mut last = 0usize;
    let mut bad = false;
    for capture in reference.captures_iter(expression) {
        let Some(whole) = capture.get(0) else {
            continue;
        };
        replaced.push_str(&expression[last..whole.start()]);
        let col = capture.get(1).map(|m| m.as_str()).unwrap_or("A");
        let row_text = capture.get(2).map(|m| m.as_str()).unwrap_or("1");
        let row = row_text.parse::<i64>().unwrap_or(0);
        let key = format!("{},{}", row - 1, col_index(col));
        let raw = worksheet
            .get("data")
            .and_then(|data| data.get(&key))
            .and_then(|cell| cell.get("value"))
            .and_then(|value| match value {
                Value::Null => None,
                Value::String(text) => Some(text.clone()),
                other => Some(other.to_string()),
            })
            .unwrap_or_default();
        if raw.is_empty() || raw.starts_with('#') {
            bad = true;
            replaced.push('0');
        } else {
            match raw.parse::<f64>() {
                Ok(number) if number.is_finite() => {
                    replaced.push_str(&number_to_js_string(number));
                }
                _ => {
                    bad = true;
                    replaced.push('0');
                }
            }
        }
        last = whole.end();
    }
    replaced.push_str(&expression[last..]);
    let allowed = compiled_regex(r"^[0-9+\-*/(). ]+$");
    if bad || !allowed.is_match(&replaced) {
        return "#VALUE!".to_string();
    }
    match eval_expression(&replaced) {
        Ok(value) if value.is_finite() => number_to_js_string(value),
        _ => "#VALUE!".to_string(),
    }
}

#[path = "five_editor_model/part2.rs"]
mod part2;

#[path = "five_editor_model/part3.rs"]
mod part3;

pub use self::part2::recalc;
