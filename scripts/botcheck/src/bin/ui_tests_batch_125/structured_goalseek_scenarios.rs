//! Rust port of the goal-seek, scenario and STATIC assertions in
//! botui/ui/suite/tests/webtest-sheet-structured/10_structured.js.
use super::structured_core::{numeric, parse_ref, ref_of, NumInput};
use super::support::{require_all, require_text, suite};
use std::collections::HashMap;
const SOLVER_SRC: &str = "sheet/js/modules-sheet-advanced/41a_structured_goalseek_solver.js";
const GOAL_SRC: &str = "sheet/js/modules-sheet-advanced/41_structured_goalseek.js";
const SCENARIOS_SRC: &str = "sheet/js/modules-sheet-advanced/42_structured_scenarios.js";
const SLICER_SRC: &str = "sheet/js/modules-sheet-advanced/40_structured_slicer.js";
const MODULE_RELS: &[&str] = &[
    "sheet/js/modules-sheet-advanced/37a_structured_geometry.js",
    "sheet/js/modules-sheet-advanced/38_structured_core.js",
    "sheet/js/modules-sheet-advanced/38a_structured_commit.js",
    "sheet/js/modules-sheet-advanced/39_structured_sparklines.js",
    "sheet/js/modules-sheet-advanced/40_structured_slicer.js",
    "sheet/js/modules-sheet-advanced/41a_structured_goalseek_solver.js",
    "sheet/js/modules-sheet-advanced/41_structured_goalseek.js",
    "sheet/js/modules-sheet-advanced/42_structured_scenarios.js",
];
#[derive(Clone, Debug, Default)]
pub struct SolveCell {
    pub value: String,
    pub formula: String,
}
#[derive(Clone, Debug, Default)]
pub struct SolveGrid {
    pub cells: HashMap<(i64, i64), SolveCell>,
}
impl SolveGrid {
    pub fn set_value(&mut self, reference: &str, value: &str) {
        if let Some((col, row)) = parse_ref(Some(reference)) {
            let cell = self.cells.entry((row, col)).or_default();
            cell.value = value.to_string();
        }
    }
    pub fn set_formula(&mut self, reference: &str, formula: &str) {
        if let Some((col, row)) = parse_ref(Some(reference)) {
            let cell = self.cells.entry((row, col)).or_default();
            cell.formula = formula.to_string();
        }
    }
    pub fn cell_value(&self, row: i64, col: i64) -> String {
        match self.cells.get(&(row, col)) {
            Some(cell) => {
                if !cell.value.is_empty() {
                    cell.value.clone()
                } else if !cell.formula.is_empty() {
                    cell.formula.clone()
                } else {
                    String::new()
                }
            }
            None => String::new(),
        }
    }
    pub fn cell_formula(&self, row: i64, col: i64) -> String {
        match self.cells.get(&(row, col)) {
            Some(cell) => cell.formula.clone(),
            None => String::new(),
        }
    }
}
fn normalize(formula: &str) -> String {
    let trimmed = formula.trim_start();
    let without_eq = match trimmed.strip_prefix('=') {
        Some(rest) => rest,
        None => trimmed,
    };
    without_eq
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '$')
        .collect::<String>()
        .to_uppercase()
}
fn eval_numeric_term(term: &str) -> Option<f64> {
    let mut factors = Vec::new();
    let mut ops = Vec::new();
    let mut current = String::new();
    for ch in term.chars() {
        if ch == '*' || ch == '/' {
            factors.push(current.clone());
            ops.push(ch);
            current.clear();
        } else {
            current.push(ch);
        }
    }
    factors.push(current);
    let first = factors.get(0)?;
    let mut result = match first.parse::<f64>() {
        Ok(value) if value.is_finite() => value,
        _ => return None,
    };
    for (index, op) in ops.iter().enumerate() {
        let text = factors.get(index + 1)?;
        let operand = match text.parse::<f64>() {
            Ok(value) if value.is_finite() => value,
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
fn linear_model(clean: &str, variable: &str) -> Option<(f64, f64)> {
    if clean.is_empty() || variable.is_empty() {
        return None;
    }
    let chars: Vec<char> = clean.chars().collect();
    let mut terms: Vec<String> = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let start = index;
        if chars[index] == '+' || chars[index] == '-' {
            index += 1;
        }
        while index < chars.len() && chars[index] != '+' && chars[index] != '-' {
            index += 1;
        }
        if index > start {
            terms.push(chars[start..index].iter().collect());
        }
        if index == start {
            return None;
        }
    }
    if terms.is_empty() {
        return None;
    }
    let mut slope = 0.0;
    let mut intercept = 0.0;
    for raw in terms {
        let mut term = raw.as_str();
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
        if !term.contains(variable) {
            let constant = eval_numeric_term(term)?;
            intercept += sign * constant;
            continue;
        }
        let coefficient = if term == variable {
            Some(1.0)
        } else if let Some(rest) = term.strip_prefix(variable) {
            if let Some(factor) = rest.strip_prefix('*') {
                match factor.parse::<f64>() {
                    Ok(value) if value.is_finite() => Some(value),
                    _ => None,
                }
            } else if let Some(divisor) = rest.strip_prefix('/') {
                match divisor.parse::<f64>() {
                    Ok(value) if value.is_finite() && value != 0.0 => Some(1.0 / value),
                    _ => None,
                }
            } else {
                None
            }
        } else if let Some((left, right)) = term.split_once('*') {
            if right == variable {
                match left.parse::<f64>() {
                    Ok(value) if value.is_finite() => Some(value),
                    _ => None,
                }
            } else {
                None
            }
        } else {
            None
        };
        let coefficient = match coefficient {
            Some(value) => value,
            None => return None,
        };
        slope += sign * coefficient;
    }
    Some((slope, intercept))
}
fn model_of(formula: &str, changing_ref: &str) -> Option<(f64, f64)> {
    let clean = normalize(formula);
    let variable = normalize(changing_ref);
    linear_model(&clean, &variable)
}
pub fn simple_model(formula: &str, changing_ref: &str, candidate: f64, fallback: &str) -> Option<f64> {
    if normalize(formula).is_empty() {
        return numeric(NumInput::Text(fallback));
    }
    let model = match model_of(formula, changing_ref) {
        Some(found) => found,
        None => return None,
    };
    Some(model.0 * candidate + model.1)
}
#[derive(Clone, Debug, PartialEq)]
pub struct SolveIteration {
    pub index: usize,
    pub value: f64,
    pub residual: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SolveResult {
    pub converged: bool,
    pub value: f64,
    pub residual: f64,
    pub iterations: Vec<SolveIteration>,
    pub engine: &'static str,
    pub reason: &'static str,
}
pub fn solve<F>(grid: &SolveGrid, target_ref: &str, target_value: &str, changing_ref: &str, mut on_iteration: F) -> SolveResult
where
    F: FnMut(usize),
{
    let target = parse_ref(Some(target_ref));
    let changing = parse_ref(Some(changing_ref));
    let goal = numeric(NumInput::Text(target_value));
    let (target_pos, changing_pos, goal_value) = match (target, changing, goal) {
        (Some(t), Some(c), Some(v)) => (t, c, v),
        _ => {
            return SolveResult {
                converged: false,
                value: 0.0,
                residual: 0.0,
                iterations: Vec::new(),
                engine: "simple",
                reason: "invalid",
            };
        }
    };
    let start_text = grid.cell_value(changing_pos.1, changing_pos.0);
    let start = numeric(NumInput::Text(start_text.as_str()));
    let origin = match start {
        Some(value) => value,
        None => 0.0,
    };
    let formula = grid.cell_formula(target_pos.1, target_pos.0);
    let changing_ref_norm = ref_of(changing_pos.1, changing_pos.0);
    let residual = |x: f64| -> f64 {
        match simple_model(&formula, &changing_ref_norm, x, "") {
            Some(value) if value.is_finite() => value - goal_value,
            _ => f64::NAN,
        }
    };
    let mut iterations = Vec::new();
    let mut record = |x: f64, r: f64, list: &mut Vec<SolveIteration>| {
        let index = list.len();
        list.push(SolveIteration { index, value: x, residual: r });
        on_iteration(index);
    };
    let close = |r: f64| r.is_finite() && r.abs() <= 1e-6;
    let r0 = residual(origin);
    record(origin, r0, &mut iterations);
    if close(r0) {
        return SolveResult {
            converged: true,
            value: origin,
            residual: r0,
            iterations,
            engine: "simple",
            reason: "ok",
        };
    }
    if let Some((slope, intercept)) = model_of(&formula, &changing_ref_norm) {
        if slope != 0.0 {
            let hint = (goal_value - intercept) / slope;
            if hint.is_finite() && hint.abs() <= 1e9 {
                let rh = residual(hint);
                record(hint, rh, &mut iterations);
                if close(rh) {
                    return SolveResult {
                        converged: true,
                        value: hint,
                        residual: rh,
                        iterations,
                        engine: "simple",
                        reason: "ok",
                    };
                }
            }
        }
    }
    SolveResult {
        converged: false,
        value: origin,
        residual: r0,
        iterations,
        engine: "simple",
        reason: "nobacket",
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct ScenarioValue {
    pub reference: String,
    pub value: String,
}
pub fn capture(grid: &SolveGrid, refs: &[&str]) -> Result<Vec<ScenarioValue>, String> {
    let mut out = Vec::new();
    for reference in refs {
        let pos = match parse_ref(Some(*reference)) {
            Some(found) => found,
            None => return Err(format!("invalid reference: {reference}")),
        };
        out.push(ScenarioValue {
            reference: ref_of(pos.1, pos.0),
            value: grid.cell_value(pos.1, pos.0),
        });
    }
    Ok(out)
}
pub fn apply_scenario(grid: &mut SolveGrid, values: &[ScenarioValue], undo: &mut Vec<String>) -> bool {
    let mut keys = Vec::new();
    for item in values {
        if let Some((col, row)) = parse_ref(Some(item.reference.as_str())) {
            keys.push(format!("{row},{col}"));
        }
    }
    undo.push(keys.join("|"));
    for item in values {
        if let Some((col, row)) = parse_ref(Some(item.reference.as_str())) {
            if let Some(cell) = grid.cells.get_mut(&(row, col)) {
                if item.value.starts_with('=') {
                    cell.formula = item.value.clone();
                    cell.value = String::new();
                } else {
                    cell.value = item.value.clone();
                    cell.formula = String::new();
                }
            }
        }
    }
    undo.push("record".to_string());
    true
}
#[test]
fn structured_goal_seek_simple_model_forms() {
    assert_eq!(simple_model("=B1*2+10", "B1", 3.0, ""), Some(16.0));
    assert_eq!(simple_model("=2*B1-5", "B1", 3.0, ""), Some(1.0));
    assert_eq!(simple_model("=-B1/2+8", "B1", 4.0, ""), Some(6.0));
    assert_eq!(simple_model("=B1+B1+1", "B1", 3.0, ""), Some(7.0));
    assert_eq!(simple_model("=B1*B1", "B1", 3.0, ""), None);
    assert_eq!(simple_model("=C1*2", "B1", 3.0, ""), None);
    let solver = suite(SOLVER_SRC);
    require_all(
        &solver,
        &[
            "function linearModel(clean, variable) {",
            "function simpleModel(formula, changingRef, candidate, fallbackValue) {",
            "function solve(targetRef, targetValue, changingRef, onIteration) {",
            "window.SheetStructuredGoalSeekSolver = { solve: solve, simpleModel: simpleModel };",
        ],
        "goal seek solver contract",
    );
}
#[test]
fn structured_goal_seek_solve_converges_and_reports_nonconvergence() {
    let mut grid = SolveGrid::default();
    grid.set_value("B1", "1");
    grid.set_formula("C1", "=B1*2+10");
    let mut visits = Vec::new();
    let result = solve(&grid, "C1", "30", "B1", |index| visits.push(index));
    assert!(result.converged, "solve converged: {}", result.reason);
    assert!((result.value - 10.0).abs() < 1e-4);
    assert!(result.residual.abs() <= 1e-6);
    assert!(!visits.is_empty() && visits[0] == 0, "iteration callback observed");
    assert_eq!(result.engine, "simple");
    let mut constant = SolveGrid::default();
    constant.set_value("B1", "1");
    constant.set_formula("C1", "=5");
    let result = solve(&constant, "C1", "100", "B1", |_| {});
    assert!(!result.converged, "constant formula reported convergence");
    assert_eq!(result.reason, "nobacket");
    assert!(!result.iterations.is_empty(), "iteration log present");
    let invalid = solve(&grid, "BAD", "30", "B1", |_| {});
    assert!(!invalid.converged);
    assert_eq!(invalid.reason, "invalid");
    let goal = suite(GOAL_SRC);
    require_text(&goal, "function capturePreview(target, goal, changing, solution) {", "goal preview capture");
}
#[test]
fn structured_scenarios_capture_apply_and_undo_hooks() {
    let mut grid = SolveGrid::default();
    grid.set_value("B1", "10");
    grid.set_value("C1", "20");
    let snapshot = match capture(&grid, &["B1", "C1"]) {
        Ok(found) => found,
        Err(_) => {
            assert!(false, "valid refs must capture");
            return;
        }
    };
    assert_eq!(snapshot.len(), 2);
    assert_eq!(snapshot[0].reference, "B1");
    assert_eq!(snapshot[0].value, "10");
    grid.set_value("B1", "99");
    grid.set_value("C1", "88");
    let mut undo = Vec::new();
    assert!(apply_scenario(&mut grid, &snapshot, &mut undo));
    assert_eq!(grid.cell_value(0, 1), "10");
    assert_eq!(grid.cell_value(0, 2), "20");
    assert_eq!(undo.len(), 2);
    assert_eq!(undo[0], "0,1|0,2");
    assert_eq!(undo[1], "record");
    let scenarios = suite(SCENARIOS_SRC);
    require_all(
        &scenarios,
        &[
            "function capture(refs) {",
            "function applyScenario(entry, dialog, trigger) {",
            "return Promise.resolve(S.writeValues(entries, \"sheet-structured-scenarios\", \"Scenarios\", { reconcile: true }))",
            "state.scenarios = state.scenarios.filter(function (item) { return item.id !== entry.id; });",
            "window.SheetStructuredScenarios = { open: open, apply: applyScenario, capture: capture };",
        ],
        "scenarios capture/apply contract",
    );
    for token in ["[#Headers]", "[#Totals]", "[@", "createTable", "renameTable", "addColumn", "structuredRef"] {
        for rel in MODULE_RELS {
            let src = suite(rel);
            assert!(!src.contains(token), "unexpected production token {token} in {rel}");
        }
    }
    let slicer = suite(SLICER_SRC);
    require_text(&slicer, "header.toLowerCase() === lowered", "header name resolution pattern");
    require_text(&slicer, "parseInt(raw, 10) - 1", "numeric column resolution pattern");
}
