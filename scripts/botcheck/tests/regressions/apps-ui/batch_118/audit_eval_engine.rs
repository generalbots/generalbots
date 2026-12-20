use super::audit_eval_ops::{
    binary, criterion_match, flatten, push_step, range_values, round_half_up, unary_eval,
};
use super::audit_eval_parse::{parse, Ast};
use super::audit_eval_value::{
    display, is_err, js_text_val, numeric, truthy, EvalVal, MAX_NODES,
};
use super::audit_graph_core::{arr_of, as_obj, text_at};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Debug, PartialEq)]
pub struct CellData {
    pub value: EvalVal,
    pub formula: String,
}

struct Sheet {
    name: String,
    data: BTreeMap<(i64, i64), CellData>,
}

pub struct EvalCtx {
    sheets: Vec<Sheet>,
    index: usize,
}

impl EvalCtx {
    pub fn resolve(&self, sheet_name: &str, row: i64, col: i64) -> Option<CellData> {
        let mut target = self.index;
        if !sheet_name.is_empty() {
            let wanted = sheet_name.to_lowercase();
            let found = self
                .sheets
                .iter()
                .position(|sheet| sheet.name.to_lowercase() == wanted);
            target = match found {
                Some(index) => index,
                None => return None,
            };
        }
        let sheet = self.sheets.get(target)?;
        sheet.data.get(&(row, col)).cloned()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub start: usize,
    pub end: usize,
    pub expr: String,
    pub value: String,
    pub depth: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EvalResult {
    pub steps: Vec<Step>,
    pub value: String,
    pub error: String,
    pub parse_error: Option<String>,
    pub truncated: bool,
}

pub struct State {
    pub source: String,
    pub truncated: bool,
}

fn json_to_eval(value: Option<&Value>) -> EvalVal {
    match value {
        Some(Value::Number(number)) => EvalVal::Num(number.as_f64().unwrap_or(0.0)),
        Some(Value::Bool(flag)) => EvalVal::Bool(*flag),
        Some(Value::String(text)) => EvalVal::Text(text.clone()),
        _ => EvalVal::Text(String::new()),
    }
}

pub fn make_eval_context(snapshot: &Value, index: i64) -> EvalCtx {
    let empty = Map::new();
    let snap = as_obj(snapshot).unwrap_or(&empty);
    let sheet_values = arr_of(snap.get("worksheets"));
    let mut sheets = Vec::new();
    for ws in sheet_values {
        let ws_map = as_obj(ws).unwrap_or(&empty);
        let mut data = BTreeMap::new();
        if let Some(data_map) = ws_map.get("data").and_then(as_obj) {
            for (key, cell_value) in data_map {
                let mut parts = key.split(',');
                let row = match parts.next().and_then(|p| p.parse::<i64>().ok()) {
                    Some(row) => row,
                    None => continue,
                };
                let col = match parts.next().and_then(|p| p.parse::<i64>().ok()) {
                    Some(col) => col,
                    None => continue,
                };
                let cell = as_obj(cell_value).unwrap_or(&empty);
                data.insert(
                    (row, col),
                    CellData {
                        value: json_to_eval(cell.get("value")),
                        formula: text_at(cell, "formula"),
                    },
                );
            }
        }
        sheets.push(Sheet {
            name: text_at(ws_map, "name"),
            data,
        });
    }
    let idx = if index >= 0 && (index as usize) < sheets.len() && sheets.get(index as usize).is_some() {
        index as usize
    } else {
        0
    };
    EvalCtx { sheets, index: idx }
}

fn call_node(
    node: &Ast,
    ctx: Option<&EvalCtx>,
    steps: &mut Vec<Step>,
    visiting: &mut HashSet<String>,
    depth: i64,
    state: &mut State,
) -> EvalVal {
    if node.name == "IF" || node.name == "IFERROR" {
        let cond = match node.args.first() {
            Some(arg) => eval_node(arg, ctx, steps, visiting, depth + 1, state),
            None => EvalVal::Text(String::new()),
        };
        if node.name == "IF" {
            let chosen = if truthy(&cond) {
                node.args.get(1)
            } else {
                node.args.get(2)
            };
            return match chosen {
                Some(arg) => eval_node(arg, ctx, steps, visiting, depth + 1, state),
                None => EvalVal::Bool(false),
            };
        }
        if is_err(&cond) {
            return match node.args.get(1) {
                Some(arg) => eval_node(arg, ctx, steps, visiting, depth + 1, state),
                None => EvalVal::Bool(false),
            };
        }
        let mut literal = Ast {
            kind: "literal".to_string(),
            value: Some(cond),
            ..Ast::default()
        };
        if let Some(arg) = node.args.first() {
            literal.start = arg.start;
            literal.end = arg.end;
        }
        return eval_node(&literal, ctx, steps, visiting, depth + 1, state);
    }
    let mut values = Vec::new();
    for arg in &node.args {
        values.push(eval_node(arg, ctx, steps, visiting, depth + 1, state));
    }
    let first = values
        .first()
        .cloned()
        .unwrap_or(EvalVal::Text(String::new()));
    for value in &values {
        if is_err(value) {
            return value.clone();
        }
    }
    let flat = flatten(values.clone());
    let nums: Vec<f64> = flat.iter().filter_map(numeric).collect();
    match node.name.as_str() {
        "SUM" => EvalVal::Num(nums.iter().sum()),
        "AVERAGE" => {
            if nums.is_empty() {
                EvalVal::Err("#DIV/0!".to_string())
            } else {
                EvalVal::Num(nums.iter().sum::<f64>() / nums.len() as f64)
            }
        }
        "MIN" => match nums.first() {
            Some(first_num) => EvalVal::Num(
                nums.iter()
                    .skip(1)
                    .fold(*first_num, |acc, value| acc.min(*value)),
            ),
            None => EvalVal::Num(0.0),
        },
        "MAX" => match nums.first() {
            Some(first_num) => EvalVal::Num(
                nums.iter()
                    .skip(1)
                    .fold(*first_num, |acc, value| acc.max(*value)),
            ),
            None => EvalVal::Num(0.0),
        },
        "COUNT" => EvalVal::Num(nums.len() as f64),
        "COUNTA" => EvalVal::Num(
            flat.iter()
                .filter(|value| !js_text_val(value).trim().is_empty())
                .count() as f64,
        ),
        "ABS" => EvalVal::Num(numeric(&first).unwrap_or(0.0).abs()),
        "ROUND" => {
            let digits = values.get(1).and_then(numeric).unwrap_or(0.0);
            let factor = 10f64.powf(digits);
            let base = numeric(&first).unwrap_or(0.0);
            EvalVal::Num(round_half_up(base * factor) / factor)
        }
        "LEN" => EvalVal::Num(js_text_val(&first).chars().count() as f64),
        "UPPER" => EvalVal::Text(js_text_val(&first).to_uppercase()),
        "LOWER" => EvalVal::Text(js_text_val(&first).to_lowercase()),
        "CONCAT" | "CONCATENATE" => {
            EvalVal::Text(flat.iter().map(js_text_val).collect::<String>())
        }
        "AND" => EvalVal::Bool(flat.iter().all(truthy)),
        "OR" => EvalVal::Bool(flat.iter().any(truthy)),
        "NOT" => EvalVal::Bool(!truthy(&first)),
        "ISERROR" => EvalVal::Bool(is_err(&first)),
        "SUMIF" | "COUNTIF" => {
            let range: Vec<EvalVal> = match &first {
                EvalVal::Array(items) => items.clone(),
                other => vec![other.clone()],
            };
            let criterion = values
                .get(1)
                .cloned()
                .unwrap_or(EvalVal::Text(String::new()));
            let sum_range: Vec<EvalVal> = if node.name == "SUMIF" && values.get(2).is_some() {
                match values.get(2) {
                    Some(value) => flatten(vec![value.clone()]),
                    None => range.clone(),
                }
            } else {
                range.clone()
            };
            let mut total = 0.0;
            let mut count = 0.0;
            for (index, value) in range.iter().enumerate() {
                if criterion_match(value, &criterion) {
                    count += 1.0;
                    if node.name == "SUMIF" {
                        if let Some(item) = sum_range.get(
                            index.min(sum_range.len().saturating_sub(1)),
                        ) {
                            total += numeric(item).unwrap_or(0.0);
                        }
                    }
                }
            }
            if node.name == "SUMIF" {
                EvalVal::Num(total)
            } else {
                EvalVal::Num(count)
            }
        }
        _ => EvalVal::Err("#NAME?".to_string()),
    }
}

pub fn eval_node(
    node: &Ast,
    ctx: Option<&EvalCtx>,
    steps: &mut Vec<Step>,
    visiting: &mut HashSet<String>,
    depth: i64,
    state: &mut State,
) -> EvalVal {
    let value = match node.kind.as_str() {
        "literal" => node
            .value
            .clone()
            .unwrap_or(EvalVal::Text(String::new())),
        "name" => EvalVal::Err("#NAME?".to_string()),
        "group" => match node.inner.as_ref() {
            Some(inner) => eval_node(inner, ctx, steps, visiting, depth + 1, state),
            None => EvalVal::Text(String::new()),
        },
        "unary" => unary_eval(node, ctx, steps, visiting, depth + 1, state),
        "ref" => {
            let key = format!("{}!{},{}", node.sheet_name, node.row, node.col);
            let cell = ctx.and_then(|c| c.resolve(&node.sheet_name, node.row, node.col));
            let mut value = cell
                .as_ref()
                .map(|c| c.value.clone())
                .unwrap_or(EvalVal::Text(String::new()));
            if matches!(&value, EvalVal::Text(text) if text.is_empty()) {
                if let Some(cell_data) = cell.as_ref() {
                    if !cell_data.formula.is_empty() && !visiting.contains(&key) {
                        let nested = parse(&cell_data.formula);
                        if nested.error.is_none() {
                            if let Some(ast) = nested.ast {
                                visiting.insert(key.clone());
                                let mut nested_state = State {
                                    source: cell_data.formula.clone(),
                                    truncated: false,
                                };
                                value = eval_node(
                                    &ast,
                                    ctx,
                                    steps,
                                    visiting,
                                    depth + 1,
                                    &mut nested_state,
                                );
                                visiting.remove(&key);
                            }
                        }
                    }
                }
            }
            if matches!(&value, EvalVal::Text(text) if text.is_empty()) {
                EvalVal::Num(0.0)
            } else {
                value
            }
        }
        "range" => range_values(node, ctx, state),
        "binary" => {
            let left = match node.left.as_ref() {
                Some(left) => eval_node(left, ctx, steps, visiting, depth + 1, state),
                None => EvalVal::Text(String::new()),
            };
            let right = match node.right.as_ref() {
                Some(right) => eval_node(right, ctx, steps, visiting, depth + 1, state),
                None => EvalVal::Text(String::new()),
            };
            binary(&node.op, &left, &right)
        }
        "call" => call_node(node, ctx, steps, visiting, depth, state),
        _ => EvalVal::Err("#VALUE!".to_string()),
    };
    push_step(steps, node, &value, depth, &state.source);
    value
}

pub fn evaluate(formula: &str, ctx: Option<&EvalCtx>) -> EvalResult {
    let source = formula.strip_prefix('=').unwrap_or(formula).to_string();
    let parsed = parse(&source);
    if let Some(error) = parsed.error {
        return EvalResult {
            steps: Vec::new(),
            value: String::new(),
            error: "#NAME?".to_string(),
            parse_error: Some(error),
            truncated: false,
        };
    }
    let ast = match parsed.ast {
        Some(ast) => ast,
        None => {
            return EvalResult {
                steps: Vec::new(),
                value: String::new(),
                error: "#NAME?".to_string(),
                parse_error: Some("syntax".to_string()),
                truncated: false,
            }
        }
    };
    let mut steps = Vec::new();
    let mut state = State {
        source: source.clone(),
        truncated: false,
    };
    let mut visiting = HashSet::new();
    let value = eval_node(&ast, ctx, &mut steps, &mut visiting, 0, &mut state);
    let error = match &value {
        EvalVal::Err(code) => code.clone(),
        _ => String::new(),
    };
    let truncated = state.truncated || steps.len() >= MAX_NODES;
    EvalResult {
        steps,
        value: display(&value),
        error,
        parse_error: None,
        truncated,
    }
}
