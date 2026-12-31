//! AST evaluator (#782, #783, #784).
//!
//! Walks the parsed expression tree, resolving references against the
//! worksheet set, applying operators with correct precedence and typed values,
//! and routing function calls to the legacy 170-function dispatcher. This
//! gives nested calls, `&`, `^`, `$`-anchored and cross-sheet (`Sheet2!A1`)
//! references real behaviour without rewriting the large legacy library.

use crate::formulas::{evaluate_function_call, MAX_RANGE_CELLS};
use crate::types::Worksheet;

use super::ast::Expr;
use super::cross_sheet::resolve_sheet_args;
use super::references::Reference;
use super::value::{format_number, CellValue};

/// Evaluates a parsed expression inside the worksheet at `current` index.
///
/// Sheet-qualified references such as `Sheet2!A1` resolve against the given
/// worksheet set by name; unknown sheets yield a typed `#REF!` error (#783).
pub fn eval_expr_in(expr: &Expr, worksheets: &[Worksheet], current: usize) -> CellValue {
    match expr {
        Expr::Literal(v) => v.clone(),
        Expr::Name(name) => CellValue::Text(name.clone()),
        Expr::Reference(r) => resolve_reference(r, worksheets, current),
        Expr::Range(_, _) => CellValue::Error("#VALUE!".to_string()),
        Expr::Unary { op, expr } => {
            let v = eval_expr_in(expr, worksheets, current);
            apply_unary(op, v)
        }
        Expr::Binary { op, left, right } => {
            let l = eval_expr_in(left, worksheets, current);
            let r = eval_expr_in(right, worksheets, current);
            apply_binary(op, l, r)
        }
        Expr::Call { name, args, raw } => {
            // IFERROR/TEXT must evaluate nested arguments through the whole
            // workbook. Passing their raw text to the single-worksheet legacy
            // dispatcher eagerly flattened cross-sheet SUMIFS ranges and turned
            // every IFERROR KPI into the fallback 0 (#4252).
            if name.eq_ignore_ascii_case("IFERROR") && args.len() == 2 {
                let value = eval_expr_in(&args[0], worksheets, current);
                return match value {
                    CellValue::Error(_) => eval_expr_in(&args[1], worksheets, current),
                    other => other,
                };
            }
            if name.eq_ignore_ascii_case("TEXT") && args.len() == 2 {
                let value = eval_expr_in(&args[0], worksheets, current);
                let code = eval_expr_in(&args[1], worksheets, current).display();
                return CellValue::Text(super::formats::apply_format(&value, &code));
            }
            // ROUND/ROUNDUP/ROUNDDOWN accept real expressions such as
            // ROUND(B7*4,0). The legacy dispatcher only understands a bare
            // cell/number or a parenthesised call, so an inline arithmetic
            // argument degraded to #ERROR! (#4245 XLSX-CLOSE-01).
            if let Some(value) = evaluate_round_family(name, args, worksheets, current) {
                return value;
            }
            // VLOOKUP needs its range resolved against the named worksheet;
            // the legacy single-sheet dispatcher flattened `Lookup!A2:B5`
            // into comma-separated cell text and returned #ERROR! (#4245).
            if name.eq_ignore_ascii_case("VLOOKUP") && args.len() >= 3 {
                return evaluate_vlookup(args, worksheets, current);
            }
            // Logical wrappers must evaluate their nested arguments through
            // the typed evaluator. Passing the raw condition to the legacy
            // string condition parser left nested COUNT/ISNUMBER/AND calls
            // undescribed, so IF(COUNT(D7:E7)=2,...) and
            // IF(AND(D7>0,ISNUMBER(E7)),...) both returned the false branch
            // (#4249/#4252).
            if name.eq_ignore_ascii_case("IF") && args.len() >= 2 {
                let condition = eval_expr_in(&args[0], worksheets, current);
                if condition.is_error() {
                    return condition;
                }
                if condition.truthy() {
                    return eval_expr_in(&args[1], worksheets, current);
                }
                return match args.get(2) {
                    Some(otherwise) => eval_expr_in(otherwise, worksheets, current),
                    None => CellValue::Bool(false),
                };
            }
            if name.eq_ignore_ascii_case("AND") || name.eq_ignore_ascii_case("OR") {
                let and = name.eq_ignore_ascii_case("AND");
                if args.is_empty() {
                    return CellValue::Bool(and);
                }
                let mut result = and;
                for arg in args {
                    match eval_expr_in(arg, worksheets, current) {
                        CellValue::Error(code) => return CellValue::Error(code),
                        value => {
                            let truth = value.truthy();
                            if and {
                                result = result && truth;
                            } else {
                                result = result || truth;
                            }
                        }
                    }
                }
                return CellValue::Bool(result);
            }
            if name.eq_ignore_ascii_case("NOT") && !args.is_empty() {
                return match eval_expr_in(&args[0], worksheets, current) {
                    CellValue::Error(code) => CellValue::Error(code),
                    value => CellValue::Bool(!value.truthy()),
                };
            }
            if name.eq_ignore_ascii_case("ISNUMBER") && !args.is_empty() {
                return CellValue::Bool(matches!(
                    eval_expr_in(&args[0], worksheets, current),
                    CellValue::Number(_)
                ));
            }
            if name.eq_ignore_ascii_case("ISBLANK") && !args.is_empty() {
                return CellValue::Bool(matches!(
                    eval_expr_in(&args[0], worksheets, current),
                    CellValue::Empty
                ));
            }
            if name.eq_ignore_ascii_case("ISTEXT") && !args.is_empty() {
                return CellValue::Bool(matches!(
                    eval_expr_in(&args[0], worksheets, current),
                    CellValue::Text(_)
                ));
            }
            if name.eq_ignore_ascii_case("COUNT") {
                return match count_numeric_values(args, worksheets, current) {
                    Ok(count) => CellValue::Number(count),
                    Err(error) => error,
                };
            }
            // Criteria functions take ranges, not single values: resolve each
            // range against the worksheet it names before the legacy
            // single-worksheet dispatcher can flatten them (#2152).
            if let Some(value) = super::multi_criteria::evaluate(name, raw, worksheets, current) {
                return value;
            }
            // The legacy dispatcher expects `NAME(...)` and parses args itself.
            // Use the direct dispatcher (not evaluate_formula) to avoid
            // re-entering the typed engine for the nested call. The legacy
            // library is single-worksheet: cross-sheet arguments are resolved
            // eagerly so `SUM(Sheet2!A1:A3)` still works (#783).
            let resolved_args = resolve_sheet_args(raw, name, worksheets);
            let formula = format!("={name}({resolved_args})");
            let result = evaluate_function_call(&formula, &worksheets[current]);
            // The legacy dispatcher reports errors as a `#…` value (its `error`
            // field is a human message such as "Invalid formula", never a code).
            CellValue::parse(&result.value)
        }
    }
}

/// Evaluates a parsed expression inside a single worksheet (compatibility
/// entry point; delegates to the worksheet-set flavor).
pub fn eval_expr(expr: &Expr, worksheet: &Worksheet) -> CellValue {
    eval_expr_in(expr, std::slice::from_ref(worksheet), 0)
}

fn resolve_reference(r: &Reference, worksheets: &[Worksheet], current: usize) -> CellValue {
    let sheet_name = r.sheet.as_deref();
    let key = format!("{},{}", r.row, r.col);
    if let Some(name) = sheet_name {
        // Find the worksheet by name (case-insensitive) and resolve there.
        if let Some(ws) = worksheets
            .iter()
            .find(|w| w.name.eq_ignore_ascii_case(name))
        {
            return cell_value_at(ws, &key);
        }
        return CellValue::Error("#REF!".to_string());
    }
    let Some(ws) = worksheets.get(current) else {
        return CellValue::Error("#REF!".to_string());
    };
    cell_value_at(ws, &key)
}

fn cell_value_at(worksheet: &Worksheet, key: &str) -> CellValue {
    let Some(cell) = worksheet.data.get(key) else {
        return CellValue::Empty;
    };
    // The typed value is the full-precision result. `value` is the grid
    // display string, rounded to nine decimals, so reparsing it for dependent
    // formulas loses precision on every chain step (#4252). Fall back to the
    // string only when no typed value was recorded.
    if let Some(typed) = cell.typed.as_ref() {
        let fallback_text = cell
            .value
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty());
        if !matches!(typed, CellValue::Empty) || !fallback_text {
            return typed.clone();
        }
    }
    if cell.formula.is_some() {
        // A formula cell resolves to its cached value; the dependency
        // engine recalculates it before consumers read it.
        if let Some(ref v) = cell.value {
            return CellValue::parse(v);
        }
        return CellValue::Empty;
    }
    if let Some(ref v) = cell.value {
        return CellValue::parse(v);
    }
    CellValue::Empty
}

fn cell_is_number(cell: &crate::types::CellData) -> bool {
    if let Some(typed) = cell.typed.as_ref() {
        return matches!(typed, CellValue::Number(_));
    }
    cell.value
        .as_deref()
        .is_some_and(|value| value.trim().parse::<f64>().is_ok())
}

fn count_numeric_values(
    args: &[Expr],
    worksheets: &[Worksheet],
    current: usize,
) -> Result<f64, CellValue> {
    let mut count = 0u64;
    for arg in args {
        if let Expr::Range(first, second) = arg {
            let sheet_name = first.sheet.as_deref().or(second.sheet.as_deref());
            let target = match sheet_name {
                Some(name) => worksheets
                    .iter()
                    .find(|worksheet| worksheet.name.eq_ignore_ascii_case(name)),
                None => worksheets.get(current),
            };
            let Some(target) = target else {
                continue;
            };
            let start_row = first.row.min(second.row);
            let end_row = first.row.max(second.row);
            let start_col = first.col.min(second.col);
            let end_col = first.col.max(second.col);
            let rows = u64::from(end_row.saturating_sub(start_row)).saturating_add(1);
            let cols = u64::from(end_col.saturating_sub(start_col)).saturating_add(1);
            if rows.saturating_mul(cols) > MAX_RANGE_CELLS {
                continue;
            }
            for row in start_row..=end_row {
                for col in start_col..=end_col {
                    let key = format!("{row},{col}");
                    if let Some(cell) = target.data.get(&key) {
                        if cell_is_number(cell) {
                            count += 1;
                        }
                    }
                }
            }
        } else {
            match eval_expr_in(arg, worksheets, current) {
                CellValue::Error(code) => return Err(CellValue::Error(code)),
                CellValue::Number(_) => count += 1,
                _ => {}
            }
        }
    }
    Ok(count as f64)
}

fn apply_unary(op: &str, v: CellValue) -> CellValue {
    // Error propagation: =-A1 where A1 is #DIV/0! must stay #DIV/0!.
    if let CellValue::Error(e) = &v {
        return CellValue::Error(e.clone());
    }
    match op {
        "+" => match v.as_number() {
            Some(n) => CellValue::Number(n),
            None => CellValue::Error("#VALUE!".to_string()),
        },
        "-" => match v.as_number() {
            Some(n) => CellValue::Number(-n),
            None => CellValue::Error("#VALUE!".to_string()),
        },
        "%" => match v.as_number() {
            Some(n) => CellValue::Number(n / 100.0),
            None => CellValue::Error("#VALUE!".to_string()),
        },
        _ => CellValue::Error("#NAME?".to_string()),
    }
}

fn apply_binary(op: &str, l: CellValue, r: CellValue) -> CellValue {
    // Error propagation: =1/0+5 must yield #DIV/0!, not #VALUE!.
    if let CellValue::Error(e) = &l {
        return CellValue::Error(e.clone());
    }
    if let CellValue::Error(e) = &r {
        return CellValue::Error(e.clone());
    }
    if op == "&" {
        return CellValue::Text(format!("{}{}", text_of(&l), text_of(&r)));
    }
    if let Some(cmp) = apply_comparison(op, &l, &r) {
        return cmp;
    }
    let ln = l.as_number();
    let rn = r.as_number();
    match (ln, rn) {
        (Some(a), Some(b)) => match op {
            "+" => CellValue::Number(a + b),
            "-" => CellValue::Number(a - b),
            "*" => CellValue::Number(a * b),
            "/" => {
                if b == 0.0 {
                    CellValue::Error("#DIV/0!".to_string())
                } else {
                    CellValue::Number(a / b)
                }
            }
            "^" => {
                let result = a.powf(b);
                // Negative-base fractional powers and overflow yield #NUM!.
                if result.is_finite() {
                    CellValue::Number(result)
                } else {
                    CellValue::Error("#NUM!".to_string())
                }
            }
            _ => CellValue::Error("#VALUE!".to_string()),
        },
        _ => CellValue::Error("#VALUE!".to_string()),
    }
}

fn apply_comparison(op: &str, l: &CellValue, r: &CellValue) -> Option<CellValue> {
    if !matches!(op, "=" | "<>" | "<" | ">" | "<=" | ">=") {
        return None;
    }
    let result = match (l.as_number(), r.as_number()) {
        (Some(a), Some(b)) => match op {
            "=" => a == b,
            "<>" => a != b,
            "<" => a < b,
            ">" => a > b,
            "<=" => a <= b,
            ">=" => a >= b,
            _ => false,
        },
        _ => match op {
            "=" => text_of(l).eq_ignore_ascii_case(&text_of(r)),
            "<>" => !text_of(l).eq_ignore_ascii_case(&text_of(r)),
            "<" => text_of(l) < text_of(r),
            ">" => text_of(l) > text_of(r),
            "<=" => text_of(l) <= text_of(r),
            ">=" => text_of(l) >= text_of(r),
            _ => false,
        },
    };
    Some(CellValue::Bool(result))
}

fn text_of(v: &CellValue) -> String {
    match v {
        CellValue::Number(n) => format_number(*n),
        CellValue::Text(s) => s.clone(),
        CellValue::Bool(b) => {
            if *b {
                "TRUE".to_string()
            } else {
                "FALSE".to_string()
            }
        }
        CellValue::Empty => String::new(),
        CellValue::Error(e) => e.clone(),
    }
}

fn evaluate_round_family(
    name: &str,
    args: &[Expr],
    worksheets: &[Worksheet],
    current: usize,
) -> Option<CellValue> {
    let mode = if name.eq_ignore_ascii_case("ROUND") {
        0i8
    } else if name.eq_ignore_ascii_case("ROUNDUP") {
        1i8
    } else if name.eq_ignore_ascii_case("ROUNDDOWN") {
        -1i8
    } else {
        return None;
    };
    if args.is_empty() || args.len() > 2 {
        return Some(CellValue::Error("#VALUE!".to_string()));
    }
    let value = eval_expr_in(&args[0], worksheets, current);
    if let CellValue::Error(code) = value {
        return Some(CellValue::Error(code));
    }
    let Some(number) = (match value {
        CellValue::Empty => Some(0.0),
        other => other.as_number(),
    }) else {
        return Some(CellValue::Error("#VALUE!".to_string()));
    };
    let digits = match args.get(1) {
        Some(expr) => match eval_expr_in(expr, worksheets, current) {
            CellValue::Error(code) => return Some(CellValue::Error(code)),
            other => match other.as_number() {
                Some(number) => number.trunc() as i32,
                None => return Some(CellValue::Error("#VALUE!".to_string())),
            },
        },
        None => 0,
    };
    let factor = 10_f64.powi(digits);
    if !factor.is_finite() || factor == 0.0 {
        return Some(CellValue::Error("#NUM!".to_string()));
    }
    let scaled = number * factor;
    let rounded = match mode {
        1 => {
            if scaled >= 0.0 {
                scaled.ceil()
            } else {
                scaled.floor()
            }
        }
        -1 => {
            if scaled >= 0.0 {
                scaled.floor()
            } else {
                scaled.ceil()
            }
        }
        _ => scaled.round(),
    };
    let result = rounded / factor;
    if result.is_finite() {
        Some(CellValue::Number(result))
    } else {
        Some(CellValue::Error("#NUM!".to_string()))
    }
}

fn evaluate_vlookup(args: &[Expr], worksheets: &[Worksheet], current: usize) -> CellValue {
    let needle = eval_expr_in(&args[0], worksheets, current);
    if let CellValue::Error(code) = needle {
        return CellValue::Error(code);
    }
    let column = match eval_expr_in(&args[2], worksheets, current) {
        CellValue::Error(code) => return CellValue::Error(code),
        value => match value.as_number() {
            Some(number) if number >= 1.0 && number.fract() == 0.0 => number as u32 - 1,
            _ => return CellValue::Error("#VALUE!".to_string()),
        },
    };
    let Expr::Range(first, second) = &args[1] else {
        return CellValue::Error("#VALUE!".to_string());
    };
    let sheet_name = first.sheet.as_deref().or(second.sheet.as_deref());
    let target = match sheet_name {
        Some(name) => match worksheets
            .iter()
            .find(|worksheet| worksheet.name.eq_ignore_ascii_case(name))
        {
            Some(worksheet) => worksheet,
            None => return CellValue::Error("#REF!".to_string()),
        },
        None => match worksheets.get(current) {
            Some(worksheet) => worksheet,
            None => return CellValue::Error("#REF!".to_string()),
        },
    };
    let start_row = first.row.min(second.row);
    let end_row = first.row.max(second.row);
    let start_col = first.col.min(second.col);
    let end_col = first.col.max(second.col);
    if start_col.saturating_add(column) > end_col {
        return CellValue::Error("#REF!".to_string());
    }
    for row in start_row..=end_row {
        let key = format!("{row},{start_col}");
        let value = cell_value_at(target, &key);
        let matches = match (&needle, &value) {
            (CellValue::Text(a), CellValue::Text(b)) => a.eq_ignore_ascii_case(b),
            (CellValue::Number(a), CellValue::Number(b)) => a == b,
            (CellValue::Bool(a), CellValue::Bool(b)) => a == b,
            (CellValue::Empty, CellValue::Empty) => true,
            _ => false,
        };
        if matches {
            let result_key = format!("{row},{}", start_col + column);
            return cell_value_at(target, &result_key);
        }
    }
    CellValue::Error("#N/A".to_string())
}

/// Top-level typed evaluation of a formula (including the leading `=`).
pub fn evaluate_typed(formula: &str, worksheet: &Worksheet) -> CellValue {
    evaluate_typed_in(formula, std::slice::from_ref(worksheet), 0)
}

/// Top-level typed evaluation of a formula against the worksheet set, so
/// `Sheet2!A1` cross-sheet references resolve by name (#783).
pub fn evaluate_typed_in(formula: &str, worksheets: &[Worksheet], current: usize) -> CellValue {
    let body = match formula.strip_prefix('=') {
        Some(b) => b,
        None => return CellValue::parse(formula),
    };
    match super::ast::parse(body) {
        Ok(expr) => eval_expr_in(&expr, worksheets, current),
        // A formula the typed parser cannot read may still be a legacy-shaped
        // call (localised names, quirky ranges). Fall back to the string
        // dispatcher instead of surfacing #ERROR! (UAT #2258).
        Err(_) => {
            let result = crate::formulas::evaluate_function_call(formula, &worksheets[current]);
            CellValue::parse(&result.value)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::CellData;
    use std::collections::HashMap;

    fn ws_with(values: &[(&str, &str)]) -> Worksheet {
        let mut data = HashMap::new();
        for (key, val) in values {
            data.insert(
                key.to_string(),
                CellData {
                    value: Some(val.to_string()),
                    typed: None,
                    formula: None,
                    style: None,
                    format: None,
                    note: None,
                    locked: None,
                    has_comment: None,
                    array_formula_id: None,
                },
            );
        }
        Worksheet {
            data,
            ..Worksheet::default()
        }
    }

    fn ev(formula: &str, ws: &Worksheet) -> CellValue {
        evaluate_typed(formula, ws)
    }

    #[test]
    fn precedence() {
        assert_eq!(ev("=1+2*3", &Worksheet::default()), CellValue::Number(7.0));
        assert_eq!(ev("=2*3+1", &Worksheet::default()), CellValue::Number(7.0));
    }

    #[test]
    fn exponent_is_left_associative() {
        assert_eq!(ev("=2^3^2", &Worksheet::default()), CellValue::Number(64.0));
    }

    #[test]
    fn unary_minus_binds_tighter_than_exponent() {
        assert_eq!(ev("=-2^2", &Worksheet::default()), CellValue::Number(4.0));
    }

    #[test]
    fn concat_operator() {
        assert_eq!(
            ev("=\"Total: \"&A1", &ws_with(&[("0,0", "7")])),
            CellValue::Text("Total: 7".to_string())
        );
    }

    #[test]
    fn reference_resolution() {
        assert_eq!(
            ev("=A1+B1", &ws_with(&[("0,0", "10"), ("0,1", "5")])),
            CellValue::Number(15.0)
        );
    }

    #[test]
    fn if_with_nested_count_and_isnumber_evaluates_typed_arguments() {
        let ws = ws_with(&[("6,3", "24"), ("6,4", "18")]);
        assert_eq!(
            ev("=IF(COUNT(D7:E7)=2,D7-E7,\"\")", &ws),
            CellValue::Number(6.0)
        );
        assert_eq!(
            ev("=IF(AND(D7>0,ISNUMBER(E7)),E7/D7,\"\")", &ws),
            CellValue::Number(0.75)
        );
    }

    #[test]
    fn nested_call_routes_to_legacy() {
        // SUM + arithmetic is handled by the legacy evaluator through the AST.
        let ws = ws_with(&[("0,0", "1"), ("1,0", "2"), ("2,0", "3")]);
        assert_eq!(ev("=SUM(A1:A3)+1", &ws), CellValue::Number(7.0));
    }

    #[test]
    fn division_by_zero_is_typed_error() {
        assert_eq!(
            ev("=1/0", &Worksheet::default()),
            CellValue::Error("#DIV/0!".to_string())
        );
    }

    #[test]
    fn comparisons() {
        assert_eq!(ev("=1<2", &Worksheet::default()), CellValue::Bool(true));
        assert_eq!(ev("=3>=3", &Worksheet::default()), CellValue::Bool(true));
        assert_eq!(
            ev("=\"a\"=\"a\"", &Worksheet::default()),
            CellValue::Bool(true)
        );
    }

    #[test]
    fn absolute_reference_unchanged_by_value() {
        let ws = ws_with(&[("0,0", "42")]);
        assert_eq!(ev("=$A$1", &ws), CellValue::Number(42.0));
    }

    #[test]
    fn unary_plus_on_text_is_typed_error() {
        let ws = ws_with(&[("0,0", "abc")]);
        assert_eq!(ev("=+A1", &ws), CellValue::Error("#VALUE!".to_string()));
        assert_eq!(ev("=+5", &Worksheet::default()), CellValue::Number(5.0));
    }

    #[test]
    fn error_propagates_through_operators() {
        // =1/0 is #DIV/0!, and it must survive arithmetic and concatenation.
        assert_eq!(
            ev("=1/0+5", &Worksheet::default()),
            CellValue::Error("#DIV/0!".to_string())
        );
        assert_eq!(
            ev("=1/0*2", &Worksheet::default()),
            CellValue::Error("#DIV/0!".to_string())
        );
    }

    #[test]
    fn round_accepts_inline_arithmetic_and_reference_arguments() {
        let ws = ws_with(&[("6,1", "120")]);
        assert_eq!(
            ev("=ROUND(B7*4,0)", &ws),
            CellValue::Number(480.0),
            "XLSX-CLOSE-01 C7 must evaluate ROUND(B7*4,0)"
        );
        assert_eq!(ev("=ROUND(2.5,0)", &Worksheet::default()), CellValue::Number(3.0));
        assert_eq!(ev("=ROUNDUP(-2.1,0)", &Worksheet::default()), CellValue::Number(-3.0));
        assert_eq!(ev("=ROUNDDOWN(-2.9,0)", &Worksheet::default()), CellValue::Number(-2.0));
    }

    #[test]
    fn negative_base_fractional_power_is_num_error() {
        // =(-8)^(1/3) has no real result; must be #NUM!, not NaN.
        let ws = ws_with(&[("0,0", "-8")]);
        assert_eq!(ev("=A1^(1/3)", &ws), CellValue::Error("#NUM!".to_string()));
    }

    #[test]
    fn accented_function_names_evaluate_through_the_typed_engine() {
        let ws = ws_with(&[("0,0", "1"), ("1,0", "2"), ("2,0", "3")]);
        // UAT SHEET-04 (#2258): multibyte function names must tokenise.
        assert_eq!(
            evaluate_typed_in("=MÉDIA(A1:A3)", std::slice::from_ref(&ws), 0),
            CellValue::Number(2.0)
        );
        assert_eq!(
            evaluate_typed_in("=MÁXIMO(A1:A3)", std::slice::from_ref(&ws), 0),
            CellValue::Number(3.0)
        );
        assert_eq!(
            evaluate_typed_in("=SOMA(A1:A3)", std::slice::from_ref(&ws), 0),
            CellValue::Number(6.0)
        );
    }
}
