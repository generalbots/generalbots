use super::audit_graph_core::{
    arr_of, as_obj, cell_id, extract_refs, iterative_flag, ref_of, sheet_index, text_at, Cell,
    Graph, SheetInfo, TraceNode, TraceResult, MAX_GRAPH_CELLS, MAX_RANGE_CELLS,
};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{HashSet, VecDeque};

pub fn normalize_snapshot(raw: &Value, current_index: i64, grid_cells: Option<&Value>) -> Value {
    let empty = Map::new();
    let book = as_obj(raw).unwrap_or(&empty);
    let mut sheets: Vec<Value> = Vec::new();
    for (index, ws) in arr_of(book.get("worksheets")).iter().enumerate() {
        let ws_map = as_obj(ws).unwrap_or(&empty);
        let source = ws_map.get("data").and_then(as_obj).unwrap_or(&empty);
        let mut data = Map::new();
        for (key, cell_value) in source {
            let cell = as_obj(cell_value).unwrap_or(&empty);
            data.insert(
                key.clone(),
                json!({
                    "value": cell.get("value").cloned().unwrap_or(Value::Null),
                    "formula": cell.get("formula").cloned().unwrap_or(Value::Null),
                    "comment": cell.get("comment").cloned().unwrap_or(Value::Null)
                }),
            );
        }
        sheets.push(json!({
            "index": index,
            "name": text_at(ws_map, "name"),
            "data": Value::Object(data)
        }));
    }
    if sheets.is_empty() {
        sheets.push(json!({ "index": 0, "name": "", "data": {} }));
    }
    let mut idx = current_index;
    let max_index = (sheets.len() - 1) as i64;
    if idx < 0 {
        idx = 0;
    }
    if idx > max_index {
        idx = max_index;
    }
    let idx = idx as usize;
    if let Some(grid) = grid_cells.and_then(as_obj) {
        let key_rx = match Regex::new(r"^-?\d+,-?\d+$") {
            Ok(rx) => rx,
            Err(error) => {
                assert!(false, "bad key regex: {error}");
                return Value::Null;
            }
        };
        if let Some(Value::Object(sheet)) = sheets.get_mut(idx) {
            if let Some(Value::Object(data)) = sheet.get_mut("data") {
                for (key, cell_value) in grid {
                    if !key_rx.is_match(key) {
                        continue;
                    }
                    let copy = as_obj(cell_value).unwrap_or(&empty);
                    data.insert(
                        key.clone(),
                        json!({
                            "value": copy.get("value").cloned().unwrap_or(Value::Null),
                            "formula": copy.get("formula").cloned().unwrap_or(Value::Null),
                            "comment": copy.get("comment").cloned().unwrap_or(Value::Null)
                        }),
                    );
                }
            }
        }
    }
    json!({
        "worksheets": sheets,
        "sheetIndex": idx,
        "iterative": iterative_flag(raw)
    })
}

impl Graph {
    fn link(&mut self, from: String, to: String) {
        let is_new = match self.precedents.get(&to) {
            Some(list) => !list.contains(&from),
            None => true,
        };
        if is_new {
            self.precedents
                .entry(to.clone())
                .or_insert_with(Vec::new)
                .push(from.clone());
            self.dependents
                .entry(from)
                .or_insert_with(Vec::new)
                .push(to);
            self.links += 1;
        }
    }
}

pub fn build_graph(snapshot: &Value) -> Graph {
    let empty = Map::new();
    let snap = as_obj(snapshot).unwrap_or(&empty);
    let sheet_values: Vec<Value> = arr_of(snap.get("worksheets")).to_vec();
    let mut graph = Graph::default();
    for (index, ws) in sheet_values.iter().enumerate() {
        let name = as_obj(ws).map(|m| text_at(m, "name")).unwrap_or_default();
        graph.sheets.push(SheetInfo { index, name });
    }
    let mut count: usize = 0;
    let mut truncated = false;
    let xy_rx = match Regex::new(r"^(-?\d+),(-?\d+)$") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad xy regex: {error}");
            return graph;
        }
    };
    'outer: for (s, ws) in sheet_values.iter().enumerate() {
        let ws_map = as_obj(ws).unwrap_or(&empty);
        let data = ws_map.get("data").and_then(as_obj).unwrap_or(&empty);
        for (key, cell_value) in data {
            let caps = match xy_rx.captures(key) {
                Some(caps) => caps,
                None => continue,
            };
            let row = caps
                .get(1)
                .and_then(|m| m.as_str().parse::<i64>().ok())
                .unwrap_or(-1);
            let col = caps
                .get(2)
                .and_then(|m| m.as_str().parse::<i64>().ok())
                .unwrap_or(-1);
            if row < 0 || col < 0 {
                continue;
            }
            let id = cell_id(s as i64, row, col);
            let source = as_obj(cell_value).unwrap_or(&empty);
            let sheet_name = text_at(ws_map, "name");
            graph.cells.insert(
                id.clone(),
                Cell {
                    id,
                    sheet_idx: s as i64,
                    sheet_name,
                    row,
                    col,
                    ref_str: ref_of(s as i64, row, col, &sheet_values),
                    value: source.get("value").cloned().unwrap_or(Value::Null),
                    formula: text_at(source, "formula"),
                    comment: text_at(source, "comment"),
                    missing: false,
                },
            );
            count += 1;
            if count >= MAX_GRAPH_CELLS {
                truncated = true;
                break 'outer;
            }
        }
    }
    let ids: Vec<String> = graph.cells.keys().cloned().collect();
    for id in ids {
        let (formula, sheet_idx) = match graph.cells.get(&id) {
            Some(cell) => (cell.formula.clone(), cell.sheet_idx),
            None => continue,
        };
        if formula.is_empty() {
            continue;
        }
        for item in extract_refs(&formula) {
            let target_sheet = if item.sheet_name.is_empty() {
                sheet_idx
            } else {
                sheet_index(&sheet_values, &item.sheet_name)
            };
            if target_sheet < 0 {
                continue;
            }
            let max_row = if item.end_row >= 0 { item.end_row } else { item.row };
            let max_col = if item.end_col >= 0 { item.end_col } else { item.col };
            let mut span = (max_row - item.row + 1) * (max_col - item.col + 1);
            if span > MAX_RANGE_CELLS {
                truncated = true;
                span = MAX_RANGE_CELLS;
            }
            let mut emitted = 0;
            let mut rr = item.row;
            while rr <= max_row && emitted < span {
                let mut cc = item.col;
                while cc <= max_col && emitted < span {
                    let target_id = cell_id(target_sheet, rr, cc);
                    if !graph.cells.contains_key(&target_id) {
                        let target_name = graph
                            .sheets
                            .get(target_sheet as usize)
                            .map(|s| s.name.clone())
                            .unwrap_or_default();
                        graph.cells.insert(
                            target_id.clone(),
                            Cell {
                                id: target_id.clone(),
                                sheet_idx: target_sheet,
                                sheet_name: target_name,
                                row: rr,
                                col: cc,
                                ref_str: ref_of(target_sheet, rr, cc, &sheet_values),
                                value: Value::Null,
                                formula: String::new(),
                                comment: String::new(),
                                missing: true,
                            },
                        );
                    }
                    graph.link(target_id, id.clone());
                    emitted += 1;
                    cc += 1;
                }
                rr += 1;
            }
        }
    }
    graph.formula_count = graph
        .cells
        .values()
        .filter(|cell| !cell.formula.is_empty())
        .count();
    graph.iterative = snap.get("iterative") == Some(&Value::Bool(true));
    graph.truncated = truncated;
    graph
}

pub fn trace(graph: &Graph, id: &str, direction: &str, max_levels: i64) -> TraceResult {
    let edges = if direction == "dependents" {
        &graph.dependents
    } else {
        &graph.precedents
    };
    let parsed = if max_levels == 0 { 5 } else { max_levels };
    let limit = parsed.max(1).min(12);
    let mut queue: VecDeque<(String, i64)> = VecDeque::new();
    queue.push_back((id.to_string(), 0));
    let mut seen: HashSet<String> = HashSet::new();
    seen.insert(id.to_string());
    let mut nodes = Vec::new();
    let mut truncated = false;
    let mut levels = 0;
    while let Some((current, level)) = queue.pop_front() {
        let cell = graph.cells.get(&current);
        if level > levels {
            levels = level;
        }
        nodes.push(TraceNode {
            id: current.clone(),
            level,
            ref_str: cell.map(|c| c.ref_str.clone()).unwrap_or(current.clone()),
            sheet_idx: cell.map(|c| c.sheet_idx).unwrap_or(-1),
            sheet_name: cell.map(|c| c.sheet_name.clone()).unwrap_or_default(),
            formula: cell.map(|c| c.formula.clone()).unwrap_or_default(),
            value: cell.map(|c| c.value.clone()).unwrap_or(Value::Null),
            missing: cell.map(|c| c.missing).unwrap_or(false),
        });
        if level >= limit {
            continue;
        }
        if let Some(next) = edges.get(&current) {
            for neighbor in next {
                if !seen.insert(neighbor.clone()) {
                    continue;
                }
                queue.push_back((neighbor.clone(), level + 1));
                if nodes.len() + queue.len() > MAX_GRAPH_CELLS {
                    truncated = true;
                    break;
                }
            }
        }
        if truncated {
            break;
        }
    }
    TraceResult {
        nodes,
        levels,
        truncated,
    }
}
