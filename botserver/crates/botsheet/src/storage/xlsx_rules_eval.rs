//! Workbook-context resolution for validation list sources (#4262).
//!
//! Resolves literal quoted lists, direct ranges, structured table columns,
//! workbook/sheet scoped names and expression sources (for example IF over two
//! table columns) without rewriting the original formula token.

use std::collections::HashSet;

use crate::types::Worksheet;

use super::xlsx_rules::literal_list_values;
use super::xlsx_rules_eval_ast::Parser;
use super::xlsx_rules_eval_parse::tokenize;
use super::xlsx_rules_tables::{DefinedName, TableInfo};

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Value {
    Text(String),
    Number(f64),
    Bool(bool),
    List(Vec<String>),
    Empty,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Coord {
    pub(super) row: u32,
    pub(super) col: u32,
    pub(super) row_abs: bool,
    pub(super) col_abs: bool,
}

#[derive(Debug, Clone)]
pub(super) enum Token {
    Num(f64),
    Text(String),
    Bool(bool),
    Ident(String),
    Cell(Option<String>, Coord),
    Range(Option<String>, Coord, Coord),
    Structured(String, String),
    Op(String),
    LParen,
    RParen,
    Comma,
}

#[derive(Debug, Clone)]
pub(super) enum Expr {
    Num(f64),
    Text(String),
    Bool(bool),
    Ident(String),
    Cell(Option<String>, Coord),
    Range(Option<String>, Coord, Coord),
    Structured(String, String),
    Call(String, Vec<Expr>),
    Unary(char, Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
}

pub(crate) fn resolve_list_source(
    raw: &str,
    ws_index: usize,
    anchor_row: u32,
    anchor_col: u32,
    defined: &[DefinedName],
    tables: &[TableInfo],
    worksheets: &[Worksheet],
) -> Option<Vec<String>> {
    let mut context = EvalContext {
        worksheets,
        defined,
        tables,
        ws_index,
        anchor_row,
        anchor_col,
        current_row: anchor_row,
        current_col: anchor_col,
        visited: HashSet::new(),
        depth: 0,
    };
    match context.eval_formula(raw)? {
        Value::List(values) => Some(values),
        Value::Text(text) if !text.is_empty() => Some(vec![text]),
        _ => None,
    }
}

struct EvalContext<'a> {
    worksheets: &'a [Worksheet],
    defined: &'a [DefinedName],
    tables: &'a [TableInfo],
    ws_index: usize,
    anchor_row: u32,
    anchor_col: u32,
    current_row: u32,
    current_col: u32,
    visited: HashSet<String>,
    depth: usize,
}

impl EvalContext<'_> {
    fn eval_formula(&mut self, raw: &str) -> Option<Value> {
        let trimmed = raw.trim();
        let formula = trimmed.strip_prefix('=').unwrap_or(trimmed).trim();
        if formula.is_empty() {
            return None;
        }
        if let Some(values) = literal_list_values(formula) {
            return Some(Value::List(values));
        }
        let tokens = tokenize(formula)?;
        let ast = Parser::new(tokens).parse()?;
        self.eval_expr(&ast)
    }

    fn eval_expr(&mut self, expr: &Expr) -> Option<Value> {
        match expr {
            Expr::Num(number) => Some(Value::Number(*number)),
            Expr::Text(text) => Some(Value::Text(text.clone())),
            Expr::Bool(flag) => Some(Value::Bool(*flag)),
            Expr::Ident(name) => self.eval_ident(name),
            Expr::Cell(sheet, coord) => {
                let text = self.read_cell(sheet.as_deref(), *coord)?;
                if text.is_empty() {
                    Some(Value::Empty)
                } else {
                    Some(Value::Text(text))
                }
            }
            Expr::Range(sheet, from, to) => self.eval_range(sheet.as_deref(), *from, *to),
            Expr::Structured(table, column) => self.eval_structured(table, column),
            Expr::Call(name, args) => self.eval_call(name, args),
            Expr::Unary(operator, operand) => {
                let value = self.eval_expr(operand)?;
                let number = to_number(&value)?;
                match *operator {
                    '-' => Some(Value::Number(-number)),
                    '+' => Some(Value::Number(number)),
                    '%' => Some(Value::Number(number / 100.0)),
                    _ => None,
                }
            }
            Expr::Binary(operator, left, right) => {
                let left = self.eval_expr(left)?;
                let right = self.eval_expr(right)?;
                match operator.as_str() {
                    "&" => {
                        let left = to_text(&left)?;
                        let right = to_text(&right)?;
                        Some(Value::Text(format!("{left}{right}")))
                    }
                    "=" | "<>" | "<" | ">" | "<=" | ">=" => {
                        Some(Value::Bool(compare(operator, &left, &right)?))
                    }
                    "+" | "-" | "*" | "/" | "^" => {
                        let a = to_number(&left)?;
                        let b = to_number(&right)?;
                        let result = match operator.as_str() {
                            "+" => a + b,
                            "-" => a - b,
                            "*" => a * b,
                            "/" if b != 0.0 => a / b,
                            "/" => return None,
                            "^" => a.powf(b),
                            _ => return None,
                        };
                        Some(Value::Number(result))
                    }
                    _ => None,
                }
            }
        }
    }

    fn eval_ident(&mut self, name: &str) -> Option<Value> {
        let local = self
            .defined
            .iter()
            .find(|item| item.local_sheet == Some(self.ws_index) && item.name.eq_ignore_ascii_case(name));
        let workbook = self
            .defined
            .iter()
            .find(|item| item.local_sheet.is_none() && item.name.eq_ignore_ascii_case(name));
        let target = local.or(workbook)?.clone();
        let scope = match target.local_sheet {
            Some(sheet) => format!("sheet:{sheet}"),
            None => "workbook".to_string(),
        };
        let key = format!("{scope}:{}", target.name.to_ascii_lowercase());
        if self.depth >= 8 || !self.visited.insert(key.clone()) {
            return None;
        }
        self.depth += 1;
        let result = self.eval_formula(&target.value);
        self.depth -= 1;
        self.visited.remove(&key);
        result
    }

    fn eval_call(&mut self, name: &str, args: &[Expr]) -> Option<Value> {
        let upper = name.to_ascii_uppercase();
        let name = upper.strip_prefix("_XLFN.").unwrap_or(upper.as_str());
        match name {
            "IF" => {
                if args.len() < 2 {
                    return None;
                }
                let condition = self.eval_expr(args.first()?)?;
                if truthy(&condition)? {
                    self.eval_expr(args.get(1)?)
                } else if let Some(otherwise) = args.get(2) {
                    self.eval_expr(otherwise)
                } else {
                    Some(Value::Bool(false))
                }
            }
            "AND" | "OR" => {
                if args.is_empty() {
                    return Some(Value::Bool(name == "AND"));
                }
                let mut result = name == "AND";
                for arg in args {
                    let value = truthy(&self.eval_expr(arg)?)?;
                    if name == "AND" {
                        result = result && value;
                    } else {
                        result = result || value;
                    }
                }
                Some(Value::Bool(result))
            }
            "NOT" => Some(Value::Bool(!truthy(&self.eval_expr(args.first()?)?)?)),
            "ISBLANK" => Some(Value::Bool(matches!(
                self.eval_expr(args.first()?)?,
                Value::Empty
            ))),
            "ISNUMBER" => Some(Value::Bool(matches!(
                self.eval_expr(args.first()?)?,
                Value::Number(_)
            ))),
            "ISTEXT" => Some(Value::Bool(matches!(
                self.eval_expr(args.first()?)?,
                Value::Text(_)
            ))),
            "LEN" => {
                let text = to_text(&self.eval_expr(args.first()?)?)?;
                Some(Value::Number(text.chars().count() as f64))
            }
            _ => None,
        }
    }

    fn resolve_sheet(&self, sheet: Option<&str>) -> Option<usize> {
        match sheet {
            Some(name) => self
                .worksheets
                .iter()
                .position(|worksheet| worksheet.name.eq_ignore_ascii_case(name)),
            None => Some(self.ws_index),
        }
    }

    fn read_cell(&self, sheet: Option<&str>, coord: Coord) -> Option<String> {
        let index = self.resolve_sheet(sheet)?;
        let row = adjust_coord(coord.row, coord.row_abs, self.current_row, self.anchor_row)?;
        let col = adjust_coord(coord.col, coord.col_abs, self.current_col, self.anchor_col)?;
        let worksheet = self.worksheets.get(index)?;
        Some(cell_text(worksheet.data.get(&format!("{row},{col}"))).unwrap_or_default())
    }

    fn eval_range(&self, sheet: Option<&str>, from: Coord, to: Coord) -> Option<Value> {
        let index = self.resolve_sheet(sheet)?;
        let r1 = adjust_coord(from.row, from.row_abs, self.current_row, self.anchor_row)?;
        let c1 = adjust_coord(from.col, from.col_abs, self.current_col, self.anchor_col)?;
        let r2 = adjust_coord(to.row, to.row_abs, self.current_row, self.anchor_row)?;
        let c2 = adjust_coord(to.col, to.col_abs, self.current_col, self.anchor_col)?;
        let (start_row, end_row) = (r1.min(r2), r1.max(r2));
        let (start_col, end_col) = (c1.min(c2), c1.max(c2));
        let rows = u64::from(end_row.saturating_sub(start_row)).saturating_add(1);
        let cols = u64::from(end_col.saturating_sub(start_col)).saturating_add(1);
        if rows.saturating_mul(cols) > 1_000_000 {
            return None;
        }
        let worksheet = self.worksheets.get(index)?;
        let mut values = Vec::new();
        for row in start_row..=end_row {
            for col in start_col..=end_col {
                if let Some(value) = cell_text(worksheet.data.get(&format!("{row},{col}"))) {
                    values.push(value);
                }
            }
        }
        Some(Value::List(values))
    }

    fn eval_structured(&self, table_name: &str, column: &str) -> Option<Value> {
        let table = self
            .tables
            .iter()
            .find(|table| table.name.eq_ignore_ascii_case(table_name))?;
        let column_index = table
            .columns
            .iter()
            .position(|name| name.eq_ignore_ascii_case(column))?;
        let worksheet = self.worksheets.get(table.sheet_index)?;
        let mut values = Vec::new();
        for row in table.start_row..=table.end_row {
            let col = table.start_col.checked_add(column_index as u32)?;
            if let Some(value) = cell_text(worksheet.data.get(&format!("{row},{col}"))) {
                values.push(value);
            }
        }
        Some(Value::List(values))
    }
}

fn adjust_coord(value: u32, absolute: bool, current: u32, anchor: u32) -> Option<u32> {
    if absolute {
        return Some(value);
    }
    let adjusted = i64::from(value) + i64::from(current) - i64::from(anchor);
    if adjusted < 0 || adjusted > i64::from(u32::MAX) {
        None
    } else {
        Some(adjusted as u32)
    }
}

fn cell_text(cell: Option<&crate::types::CellData>) -> Option<String> {
    let cell = cell?;
    let owned;
    let value = if let Some(value) = cell.value.as_deref() {
        value
    } else if let Some(typed) = cell.typed.as_ref() {
        owned = typed.to_string();
        owned.as_str()
    } else {
        return None;
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn truthy(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(flag) => Some(*flag),
        Value::Number(number) => Some(*number != 0.0),
        Value::Text(text) => Some(!text.is_empty()),
        Value::Empty => Some(false),
        Value::List(values) => Some(!values.is_empty()),
    }
}

fn to_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => Some(*number),
        Value::Bool(flag) => Some(if *flag { 1.0 } else { 0.0 }),
        Value::Empty => Some(0.0),
        Value::Text(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                Some(0.0)
            } else {
                trimmed.parse::<f64>().ok().filter(|n| n.is_finite())
            }
        }
        Value::List(_) => None,
    }
}

fn to_text(value: &Value) -> Option<String> {
    match value {
        Value::Text(text) => Some(text.clone()),
        Value::Number(number) => {
            if number.fract() == 0.0 && number.abs() < 1e15 {
                Some((*number as i64).to_string())
            } else {
                Some(format!("{number}"))
            }
        }
        Value::Bool(flag) => Some(if *flag { "TRUE" } else { "FALSE" }.to_string()),
        Value::Empty => Some(String::new()),
        Value::List(_) => None,
    }
}

fn compare(operator: &str, left: &Value, right: &Value) -> Option<bool> {
    if matches!(left, Value::List(_)) || matches!(right, Value::List(_)) {
        return None;
    }
    let numeric = matches!(left, Value::Number(_)) || matches!(right, Value::Number(_));
    if numeric {
        let a = to_number(left)?;
        let b = to_number(right)?;
        return Some(match operator {
            "=" => a == b,
            "<>" => a != b,
            "<" => a < b,
            ">" => a > b,
            "<=" => a <= b,
            ">=" => a >= b,
            _ => return None,
        });
    }
    let a = to_text(left)?.to_lowercase();
    let b = to_text(right)?.to_lowercase();
    Some(match operator {
        "=" => a == b,
        "<>" => a != b,
        "<" => a < b,
        ">" => a > b,
        "<=" => a <= b,
        ">=" => a >= b,
        _ => return None,
    })
}
