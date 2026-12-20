use super::audit_eval_parse::{slice_js, Ast};
use super::audit_eval_value::{
    display, is_err, js_text_val, numeric, EvalVal, MAX_NODES, MAX_RANGE,
};
use super::audit_eval_engine::{EvalCtx, State, Step};
use std::collections::HashSet;

pub fn flatten(values: Vec<EvalVal>) -> Vec<EvalVal> {
    let mut out = Vec::new();
    for value in values {
        match value {
            EvalVal::Array(items) => {
                let mut nested = flatten(items);
                out.append(&mut nested);
            }
            other => out.push(other),
        }
    }
    out
}

pub fn push_step(steps: &mut Vec<Step>, node: &Ast, value: &EvalVal, depth: i64, source: &str) {
    if steps.len() >= MAX_NODES {
        return;
    }
    steps.push(Step {
        start: node.start,
        end: node.end,
        expr: slice_js(source, node.start, node.end),
        value: display(value),
        depth,
    });
}

pub fn binary(op: &str, left: &EvalVal, right: &EvalVal) -> EvalVal {
    if is_err(left) {
        return left.clone();
    }
    if is_err(right) {
        return right.clone();
    }
    if op == "&" {
        return EvalVal::Text(format!("{}{}", js_text_val(left), js_text_val(right)));
    }
    let a = numeric(left);
    let b = numeric(right);
    if op == "^" {
        let result = a.unwrap_or(0.0).powf(b.unwrap_or(0.0));
        return if result.is_nan() {
            EvalVal::Err("#NUM!".to_string())
        } else {
            EvalVal::Num(result)
        };
    }
    if op == "/" {
        if b.is_none() || b == Some(0.0) {
            return EvalVal::Err("#DIV/0!".to_string());
        }
        return EvalVal::Num(a.unwrap_or(0.0) / b.unwrap_or(1.0));
    }
    if op == "*" {
        return EvalVal::Num(a.unwrap_or(0.0) * b.unwrap_or(0.0));
    }
    if op == "+" || op == "-" {
        let a_val = a.unwrap_or(0.0);
        let b_val = b.unwrap_or(0.0);
        return EvalVal::Num(if op == "+" {
            a_val + b_val
        } else {
            a_val - b_val
        });
    }
    let result = match (a, b) {
        (Some(x), Some(y)) => match op {
            "=" => x == y,
            "<>" | "!=" => x != y,
            "<" => x < y,
            ">" => x > y,
            "<=" => x <= y,
            ">=" => x >= y,
            _ => false,
        },
        _ => {
            let x = js_text_val(left);
            let y = js_text_val(right);
            match op {
                "=" => x == y,
                "<>" | "!=" => x != y,
                "<" => x < y,
                ">" => x > y,
                "<=" => x <= y,
                ">=" => x >= y,
                _ => false,
            }
        }
    };
    EvalVal::Bool(result)
}

fn wildcard_match(text: &str, pattern: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return text == pattern;
    }
    let mut rest = text;
    if let Some(first) = parts.first() {
        if !first.is_empty() {
            if !rest.starts_with(first) {
                return false;
            }
            rest = &rest[first.len()..];
        }
    }
    for part in parts.iter().skip(1).take(parts.len().saturating_sub(2)) {
        if part.is_empty() {
            continue;
        }
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    if let Some(last) = parts.last() {
        if !last.is_empty() && !rest.ends_with(last) {
            return false;
        }
    }
    true
}

pub fn criterion_match(value: &EvalVal, criterion: &EvalVal) -> bool {
    let raw = js_text_val(criterion);
    let trimmed = raw.trim();
    let (op, expected) = if let Some(rest) = trimmed.strip_prefix("<=") {
        ("<=", rest)
    } else if let Some(rest) = trimmed.strip_prefix(">=") {
        (">=", rest)
    } else if let Some(rest) = trimmed.strip_prefix("<>") {
        ("<>", rest)
    } else if let Some(rest) = trimmed.strip_prefix('>') {
        (">", rest)
    } else if let Some(rest) = trimmed.strip_prefix('<') {
        ("<", rest)
    } else if let Some(rest) = trimmed.strip_prefix('=') {
        ("=", rest)
    } else {
        ("=", trimmed)
    };
    let a = numeric(value);
    let b = numeric(&EvalVal::Text(expected.to_string()));
    if let (Some(a), Some(b)) = (a, b) {
        return match op {
            "=" => a == b,
            "<>" => a != b,
            ">" => a > b,
            "<" => a < b,
            ">=" => a >= b,
            "<=" => a <= b,
            _ => false,
        };
    }
    let x = js_text_val(value).to_lowercase();
    let y = expected.to_lowercase();
    if op == "<>" {
        return x != y;
    }
    if y.contains('*') {
        return wildcard_match(&x, &y);
    }
    x == y
}

pub fn unary_eval(
    node: &Ast,
    ctx: Option<&EvalCtx>,
    steps: &mut Vec<Step>,
    visiting: &mut HashSet<String>,
    depth: i64,
    state: &mut State,
) -> EvalVal {
    let operand = match node.left.as_ref().or(node.right.as_ref()) {
        Some(child) => eval_child(child, ctx, steps, visiting, depth, state),
        None => EvalVal::Num(0.0),
    };
    if is_err(&operand) {
        return operand;
    }
    let n = numeric(&operand).unwrap_or(0.0);
    if node.op == "-" {
        EvalVal::Num(-n)
    } else {
        EvalVal::Num(n)
    }
}

fn eval_child(
    node: &Ast,
    ctx: Option<&EvalCtx>,
    steps: &mut Vec<Step>,
    visiting: &mut HashSet<String>,
    depth: i64,
    state: &mut State,
) -> EvalVal {
    super::audit_eval_engine::eval_node(node, ctx, steps, visiting, depth, state)
}

pub fn range_values(node: &Ast, ctx: Option<&EvalCtx>, state: &mut State) -> EvalVal {
    let mut out = Vec::new();
    let (from_row, from_col) = match node.left.as_ref() {
        Some(from) => (from.row, from.col),
        None => (node.row, node.col),
    };
    let min_row = from_row.min(node.row);
    let max_row = from_row.max(node.row);
    let min_col = from_col.min(node.col);
    let max_col = from_col.max(node.col);
    for row in min_row..=max_row {
        for col in min_col..=max_col {
            if out.len() >= MAX_RANGE {
                state.truncated = true;
                return EvalVal::Array(out);
            }
            let cell = ctx.and_then(|c| c.resolve(&node.sheet_name, row, col));
            out.push(cell.map(|c| c.value).unwrap_or(EvalVal::Text(String::new())));
        }
    }
    EvalVal::Array(out)
}

pub fn round_half_up(value: f64) -> f64 {
    (value + 0.5).floor()
}
