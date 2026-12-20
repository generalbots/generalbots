use super::audit_graph_core::{
    arr_of, as_obj, js_text, ref_of, text_at, Graph, MAX_CYCLES, CYCLE_BUDGET,
};
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, PartialEq)]
pub struct Cycle {
    pub ids: Vec<String>,
    pub refs: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CycleReport {
    pub cycles: Vec<Cycle>,
    pub iterative: bool,
    pub truncated: bool,
}

struct Frame {
    id: String,
    next: Vec<String>,
    index: usize,
}

fn canon_cycle(ids: &[String]) -> String {
    let mut best: Option<String> = None;
    for start in 0..ids.len() {
        let mut rotated: Vec<&str> = Vec::new();
        for step in 0..ids.len() {
            if let Some(item) = ids.get((start + step) % ids.len()) {
                rotated.push(item.as_str());
            }
        }
        let joined = rotated.join(">");
        if best
            .as_ref()
            .map(|known| joined.as_str() < known.as_str())
            .unwrap_or(true)
        {
            best = Some(joined);
        }
    }
    best.unwrap_or_default()
}

pub fn find_cycles(graph: &Graph) -> CycleReport {
    let mut color: HashMap<String, u8> = HashMap::new();
    let mut cycles: Vec<Cycle> = Vec::new();
    let mut seen_cycles: HashSet<String> = HashSet::new();
    let mut steps: usize = 0;
    let mut truncated = false;
    let keys: Vec<String> = graph.cells.keys().cloned().collect();
    for root in keys {
        if truncated {
            break;
        }
        if color.contains_key(&root) {
            continue;
        }
        color.insert(root.clone(), 1);
        let mut path = vec![root.clone()];
        let root_next = graph.dependents.get(&root).cloned().unwrap_or_default();
        let mut stack = vec![Frame {
            id: root,
            next: root_next,
            index: 0,
        }];
        while !stack.is_empty() && !truncated {
            let neighbor = {
                let frame = match stack.last_mut() {
                    Some(frame) => frame,
                    None => break,
                };
                if frame.index >= frame.next.len() {
                    let finished = frame.id.clone();
                    stack.pop();
                    path.pop();
                    color.insert(finished, 2);
                    continue;
                }
                let neighbor = frame.next[frame.index].clone();
                frame.index += 1;
                neighbor
            };
            if !graph.cells.contains_key(&neighbor) {
                continue;
            }
            let neighbor_color = color.get(&neighbor).copied().unwrap_or(0);
            if neighbor_color == 1 {
                if let Some(at) = path.iter().position(|id| id == &neighbor) {
                    if cycles.len() < MAX_CYCLES {
                        let loop_ids = path[at..].to_vec();
                        let canonical = canon_cycle(&loop_ids);
                        if seen_cycles.insert(canonical) {
                            let refs = loop_ids
                                .iter()
                                .map(|id| {
                                    graph
                                        .cells
                                        .get(id)
                                        .map(|cell| cell.ref_str.clone())
                                        .unwrap_or_else(|| id.clone())
                                })
                                .collect();
                            cycles.push(Cycle {
                                ids: loop_ids,
                                refs,
                            });
                        }
                    }
                    if cycles.len() >= MAX_CYCLES {
                        truncated = true;
                        break;
                    }
                }
            } else if neighbor_color == 0 {
                color.insert(neighbor.clone(), 1);
                path.push(neighbor.clone());
                let next = graph.dependents.get(&neighbor).cloned().unwrap_or_default();
                stack.push(Frame {
                    id: neighbor,
                    next,
                    index: 0,
                });
            }
            steps += 1;
            if steps > CYCLE_BUDGET {
                truncated = true;
                break;
            }
        }
    }
    CycleReport {
        cycles,
        iterative: graph.iterative,
        truncated,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ErrorEntry {
    pub id: String,
    pub ref_str: String,
    pub sheet_idx: i64,
    pub sheet_name: String,
    pub error_type: String,
    pub cause_key: String,
    pub cause_fallback: String,
    pub fix_key: String,
    pub fix_fallback: String,
}

fn error_info(code: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    match code {
        "#DIV/0!" => (
            "sheet-audit-cause-div0",
            "A divisor evaluates to zero.",
            "sheet-audit-fix-div0",
            "Check the denominator or guard the division with IF.",
        ),
        "#REF!" => (
            "sheet-audit-cause-ref",
            "A referenced cell or range is missing.",
            "sheet-audit-fix-ref",
            "Restore the referenced cell or rewrite the formula.",
        ),
        "#NAME?" => (
            "sheet-audit-cause-name",
            "A function or name is not recognised in local state.",
            "sheet-audit-fix-name",
            "Check spelling; only common functions are supported locally.",
        ),
        "#VALUE!" => (
            "sheet-audit-cause-value",
            "An argument has the wrong type for its operator.",
            "sheet-audit-fix-value",
            "Convert the argument to the expected number or text.",
        ),
        "#N/A" => (
            "sheet-audit-cause-na",
            "A lookup found no matching value.",
            "sheet-audit-fix-na",
            "Check the lookup value and its source range.",
        ),
        "#NUM!" => (
            "sheet-audit-cause-num",
            "A number is outside the supported range.",
            "sheet-audit-fix-num",
            "Review the numeric inputs and their magnitude.",
        ),
        "#NULL!" => (
            "sheet-audit-cause-null",
            "An invalid range operator was used.",
            "sheet-audit-fix-null",
            "Use a single colon between two valid references.",
        ),
        "#CYCLE!" => (
            "sheet-audit-cause-cycle",
            "The cell is part of a circular reference.",
            "sheet-audit-fix-cycle",
            "Break one formula in the reported cycle.",
        ),
        _ => (
            "sheet-audit-cause-other",
            "The cell reports an error from its cached value.",
            "sheet-audit-fix-other",
            "Inspect the formula and its precedents.",
        ),
    }
}

pub fn inspect_errors(graph: &Graph, eval_issues: &Value) -> Vec<ErrorEntry> {
    let empty = Map::new();
    let extra = as_obj(eval_issues).unwrap_or(&empty);
    let cached_rx = match Regex::new(r"^#[A-Z/0-9?]+!$") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad cached error regex: {error}");
            return Vec::new();
        }
    };
    let mut out = Vec::new();
    for (id, cell) in &graph.cells {
        let mut candidates: Vec<String> = Vec::new();
        let value = js_text(&cell.value).trim().to_string();
        if cached_rx.is_match(&value) || value == "#N/A" {
            candidates.push(value);
        }
        if cell.formula.contains("#REF!") {
            candidates.push("#REF!".to_string());
        }
        if let Some(issue) = extra.get(id) {
            candidates.push(js_text(issue));
        }
        let mut unique: HashSet<String> = HashSet::new();
        for error_type in candidates {
            if !unique.insert(error_type.clone()) {
                continue;
            }
            let info = error_info(&error_type);
            out.push(ErrorEntry {
                id: id.clone(),
                ref_str: cell.ref_str.clone(),
                sheet_idx: cell.sheet_idx,
                sheet_name: cell.sheet_name.clone(),
                error_type,
                cause_key: info.0.to_string(),
                cause_fallback: info.1.to_string(),
                fix_key: info.2.to_string(),
                fix_fallback: info.3.to_string(),
            });
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct FormulaRow {
    pub ref_str: String,
    pub formula: String,
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FormulaTextResult {
    pub rows: Vec<FormulaRow>,
    pub truncated: bool,
}

fn int_field(map: &Map<String, Value>, key: &str, default: i64) -> i64 {
    match map.get(key) {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(default),
        _ => default,
    }
}

pub fn formula_as_text(snapshot: &Value, sheet_idx: i64, range: &Value) -> FormulaTextResult {
    let empty = Map::new();
    let snap = as_obj(snapshot).unwrap_or(&empty);
    let sheets = arr_of(snap.get("worksheets"));
    let ws = if sheet_idx >= 0 {
        sheets.get(sheet_idx as usize).and_then(as_obj)
    } else {
        None
    };
    let ws = match ws {
        Some(ws) => ws,
        None => {
            return FormulaTextResult {
                rows: Vec::new(),
                truncated: false,
            }
        }
    };
    let range_map = as_obj(range).unwrap_or(&empty);
    let min_row = int_field(range_map, "startRow", 0);
    let max_row = int_field(range_map, "endRow", min_row);
    let min_col = int_field(range_map, "startCol", 0);
    let max_col = int_field(range_map, "endCol", min_col);
    let mut rows = Vec::new();
    let mut truncated = false;
    let data = ws.get("data").and_then(as_obj).unwrap_or(&empty);
    let mut keys: Vec<String> = data.keys().cloned().collect();
    keys.sort();
    for key in keys {
        let mut parts = key.split(',');
        let row = match parts.next().and_then(|p| p.parse::<i64>().ok()) {
            Some(row) => row,
            None => continue,
        };
        let col = match parts.next().and_then(|p| p.parse::<i64>().ok()) {
            Some(col) => col,
            None => continue,
        };
        if row < min_row || row > max_row || col < min_col || col > max_col {
            continue;
        }
        let cell = match data.get(&key).and_then(as_obj) {
            Some(cell) => cell,
            None => continue,
        };
        let formula = text_at(cell, "formula");
        if formula.is_empty() {
            continue;
        }
        if rows.len() >= 5000 {
            truncated = true;
            continue;
        }
        rows.push(FormulaRow {
            ref_str: ref_of(sheet_idx, row, col, sheets),
            formula,
            value: cell.get("value").cloned().unwrap_or(Value::Null),
        });
    }
    FormulaTextResult { rows, truncated }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DependencyRow {
    pub id: String,
    pub ref_str: String,
    pub precedents: usize,
    pub dependents: usize,
    pub formula: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DependencyMap {
    pub rows: Vec<DependencyRow>,
    pub links: usize,
    pub formulas: usize,
}

pub fn dependency_map(graph: &Graph, sheet_idx: i64) -> DependencyMap {
    let mut rows = Vec::new();
    let mut links = 0usize;
    for (id, cell) in &graph.cells {
        if cell.sheet_idx != sheet_idx || cell.formula.is_empty() {
            continue;
        }
        let precedents = graph.precedents.get(id).map(|list| list.len()).unwrap_or(0);
        let dependents = graph.dependents.get(id).map(|list| list.len()).unwrap_or(0);
        links += precedents;
        rows.push(DependencyRow {
            id: id.clone(),
            ref_str: cell.ref_str.clone(),
            precedents,
            dependents,
            formula: cell.formula.clone(),
        });
    }
    rows.sort_by(|a, b| {
        b.dependents
            .cmp(&a.dependents)
            .then_with(|| b.precedents.cmp(&a.precedents))
            .then_with(|| a.ref_str.cmp(&b.ref_str))
    });
    let formulas = rows.len();
    DependencyMap {
        rows,
        links,
        formulas,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FitHint {
    pub col: i64,
    pub letter: String,
    pub width: i64,
}

pub fn column_fit_hint(snapshot: &Value, sheet_idx: i64, show_formulas: bool) -> Vec<FitHint> {
    let empty = Map::new();
    let snap = as_obj(snapshot).unwrap_or(&empty);
    let sheets = arr_of(snap.get("worksheets"));
    let ws = if sheet_idx >= 0 {
        sheets.get(sheet_idx as usize).and_then(as_obj)
    } else {
        None
    };
    let ws = match ws {
        Some(ws) => ws,
        None => return Vec::new(),
    };
    let data = ws.get("data").and_then(as_obj).unwrap_or(&empty);
    let mut widths: BTreeMap<i64, i64> = BTreeMap::new();
    for (key, cell_value) in data {
        let col = match key.split(',').nth(1).and_then(|p| p.parse::<i64>().ok()) {
            Some(col) => col,
            None => continue,
        };
        let cell = as_obj(cell_value).unwrap_or(&empty);
        let formula = text_at(cell, "formula");
        let content = if show_formulas && !formula.is_empty() {
            formula
        } else {
            text_at(cell, "value")
        };
        let content_len = content.chars().count() as i64;
        let min_len = if show_formulas {
            super::audit_graph_core::col_name(col).chars().count() as i64 + 2
        } else {
            0
        };
        let len = content_len.max(min_len);
        let entry = widths.entry(col).or_insert(0);
        if len > *entry {
            *entry = len;
        }
    }
    widths
        .into_iter()
        .map(|(col, len)| FitHint {
            col,
            letter: super::audit_graph_core::col_name(col),
            width: (len * 7 + 18).max(64).min(260),
        })
        .collect()
}
