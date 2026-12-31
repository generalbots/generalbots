//! Workbook-wide formula recalculation for imported workbooks.
//!
//! Producers that write formulas without a cached result (openpyxl, most
//! generated packages, and our own scripts) leave `value` empty. The grid then
//! renders a workbook with labels and no numbers, so every imported workbook
//! must be recalculated once after loading (#2152 follow-up).
//!
//! Evaluation is done in passes: a formula that references a cell another
//! formula fills in only settles on the next pass. Chains across worksheets
//! (`Dashboard!B6 = Indicators!B4`, `Indicators!B4 = SUM(Monthly!...)`) need a
//! handful of passes, and evaluation stops as soon as a pass changes nothing.

use std::time::Instant;

use crate::engine::evaluate_typed_in;
use crate::types::Worksheet;

/// Upper bound on recalculation passes. Deeper dependency chains are rare and
/// a workbook must never make the loader spin: the loop also stops as soon as
/// a pass produces no change.
pub const MAX_PASSES: usize = 12;

/// True when at least one formula cell never had its result computed.
///
/// Used to keep the loader cheap: workbooks that already carry cached values
/// (Excel-saved files) are returned untouched.
pub fn needs_recalculation(worksheets: &[Worksheet]) -> bool {
    worksheets.iter().any(|worksheet| {
        worksheet.data.values().any(|cell| {
            cell.formula.is_some()
                && cell
                    .value
                    .as_deref()
                    .map(str::trim)
                    .unwrap_or("")
                    .is_empty()
        })
    })
}

/// Evaluates every formula cell against the whole workbook and writes the
/// result into `value`/`typed`. Returns the number of cells updated.
pub fn recalculate_workbook(worksheets: &mut [Worksheet]) -> usize {
    let started = Instant::now();
    let mut updated = 0;
    for _ in 0..MAX_PASSES {
        // Evaluation reads the whole workbook while cells are being written,
        // so each pass works from a snapshot of the previous pass.
        let snapshot: Vec<Worksheet> = worksheets.to_vec();
        let mut pass_updates = 0;
        for (index, worksheet) in worksheets.iter_mut().enumerate() {
            for cell in worksheet.data.values_mut() {
                let Some(formula) = cell.formula.clone() else {
                    continue;
                };
                let result = evaluate_typed_in(&formula, &snapshot, index);
                // If the local engine cannot evaluate an authored formula
                // (unsupported function, defined name, ...) keep the cached
                // result the workbook shipped with instead of replacing a
                // valid value with #ERROR!/#NAME? and dirtying a no-edit save.
                if result.is_error()
                    && unsupported_evaluation(&formula, &result)
                    && cell
                        .value
                        .as_deref()
                        .is_some_and(|value| !value.trim().is_empty())
                    && !cell
                        .typed
                        .as_ref()
                        .is_some_and(|typed| typed.is_error())
                {
                    continue;
                }
                let display = result.display();
                let unchanged = cell.value.as_deref().unwrap_or("") == display
                    && cell.typed.as_ref() == Some(&result);
                if unchanged {
                    continue;
                }
                cell.value = Some(display);
                cell.typed = Some(result);
                pass_updates += 1;
            }
        }
        updated += pass_updates;
        if pass_updates == 0 {
            break;
        }
    }
    // #2459 — one recalculation measurement per invocation. The bridge uses
    // the collector published at boot by state_builder, with an opaque scope.
    crate::state::record_recalc_duration(started.elapsed().as_secs_f64() * 1000.0);
    updated
}

/// True when an evaluation error signals an unsupported formula construct
/// rather than a genuine spreadsheet error (like #DIV/0! or #VALUE!).
fn unsupported_evaluation(formula: &str, result: &crate::engine::value::CellValue) -> bool {
    let crate::engine::value::CellValue::Error(code) = result else {
        return false;
    };
    if code == "#ERROR!" || code == "#NAME?" {
        return true;
    }
    if code != "#VALUE!" {
        return false;
    }
    let body = formula.strip_prefix('=').unwrap_or(formula);
    match crate::engine::parse(body) {
        Ok(expr) => expr_contains_name(&expr),
        Err(_) => true,
    }
}

fn expr_contains_name(expr: &crate::engine::Expr) -> bool {
    use crate::engine::Expr;
    match expr {
        Expr::Name(_) => true,
        Expr::Unary { expr, .. } => expr_contains_name(expr),
        Expr::Binary { left, right, .. } => {
            expr_contains_name(left) || expr_contains_name(right)
        }
        Expr::Call { args, .. } => args.iter().any(expr_contains_name),
        Expr::Range(_, _) => false,
        Expr::Literal(_) | Expr::Reference(_) => false,
    }
}

/// Recalculates only when the workbook still has unresolved formulas.
pub fn recalculate_if_needed(worksheets: &mut [Worksheet]) -> usize {
    if needs_recalculation(worksheets) {
        recalculate_workbook(worksheets)
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::value::CellValue;
    use crate::types::CellData;
    use std::collections::HashMap;

    fn formula_cell(formula: &str) -> CellData {
        CellData {
            value: None,
            typed: Some(CellValue::Empty),
            formula: Some(formula.to_string()),
            style: None,
            format: None,
            note: None,
            locked: None,
            has_comment: None,
            array_formula_id: None,
        }
    }

    fn number_cell(value: f64) -> CellData {
        CellData {
            value: Some(value.to_string()),
            typed: Some(CellValue::Number(value)),
            formula: None,
            style: None,
            format: None,
            note: None,
            locked: None,
            has_comment: None,
            array_formula_id: None,
        }
    }

    fn worksheet(name: &str, cells: Vec<(&str, CellData)>) -> Worksheet {
        Worksheet {
            name: name.to_string(),
            data: cells
                .into_iter()
                .map(|(key, cell)| (key.to_string(), cell))
                .collect::<HashMap<_, _>>(),
            ..Worksheet::default()
        }
    }

    #[test]
    fn recalculates_same_sheet_sum() {
        let mut sheets = vec![worksheet(
            "Sheet1",
            vec![
                ("0,0", number_cell(1.0)),
                ("1,0", number_cell(2.0)),
                ("2,0", formula_cell("=SUM(A1:A2)")),
            ],
        )];
        assert!(needs_recalculation(&sheets));
        assert!(recalculate_workbook(&mut sheets) > 0);
        assert_eq!(
            sheets[0].data.get("2,0").and_then(|c| c.value.clone()),
            Some("3".to_string())
        );
        assert!(!needs_recalculation(&sheets));
    }

    #[test]
    fn recalculates_cross_sheet_chain() {
        let mut sheets = vec![
            worksheet("Dashboard", vec![("0,0", formula_cell("=Indicators!A1"))]),
            worksheet(
                "Indicators",
                vec![("0,0", formula_cell("=SUM(Data!A1:A2)"))],
            ),
            worksheet(
                "Data",
                vec![("0,0", number_cell(10.0)), ("1,0", number_cell(5.0))],
            ),
        ];
        recalculate_workbook(&mut sheets);
        assert_eq!(
            sheets[0].data.get("0,0").and_then(|c| c.value.clone()),
            Some("15".to_string())
        );
    }

    #[test]
    fn dependent_formula_keeps_full_precision_from_typed_result() {
        // #4252: a formula reading another formula cell must use the exact
        // typed value, not the nine-decimal display string. F22 in the
        // financial control subtracts two ratios and lost 5.67e-10 this way.
        let mut sheets = vec![worksheet(
            "Sheet1",
            vec![
                ("0,0", formula_cell("=1/3")),
                ("0,1", formula_cell("=A1*3")),
            ],
        )];
        recalculate_workbook(&mut sheets);
        let b1 = sheets[0].data.get("0,1").and_then(|cell| cell.typed.clone());
        match b1 {
            Some(CellValue::Number(value)) => assert!(
                (value - 1.0).abs() <= 1e-12,
                "dependent formula lost precision: {value:.17}"
            ),
            other => panic!("expected numeric result, got {other:?}"),
        }
    }

    #[test]
    fn leaves_cached_workbook_untouched() {
        let mut cell = formula_cell("=SUM(A1:A2)");
        cell.value = Some("3".to_string());
        cell.typed = Some(CellValue::Number(3.0));
        let mut sheets = vec![worksheet(
            "Sheet1",
            vec![
                ("0,0", number_cell(1.0)),
                ("1,0", number_cell(2.0)),
                ("2,0", cell),
            ],
        )];
        assert!(!needs_recalculation(&sheets));
        assert_eq!(recalculate_if_needed(&mut sheets), 0);
    }

    /// #2459 — proves the recalc metric hook actually records a sample.
    ///
    /// `recalculate_workbook` ends with `record_recalc_duration`, which emits one
    /// `office_recalc_duration_ms_{count,sum,max}` observation into the shared
    /// collector. We read that same collector back through `metrics_collector()`
    /// (a clone that shares the underlying storage) and assert the sample exists
    /// with a sane value.
    ///
    /// This is a plain `#[test]` on purpose: with no current tokio runtime the
    /// hook takes its synchronous `block_on` path, so the sample is visible as
    /// soon as `recalculate_workbook` returns — no detached task, no sleep.
    #[test]
    fn recalc_hook_records_duration_sample() {
        let collector = crate::state::metrics_collector();

        let mut sheets = vec![worksheet(
            "Sheet1",
            vec![
                ("0,0", number_cell(1.0)),
                ("1,0", number_cell(2.0)),
                ("2,0", formula_cell("=SUM(A1:A2)")),
            ],
        )];
        assert!(needs_recalculation(&sheets));
        assert!(recalculate_workbook(&mut sheets) > 0);

        // `get_metrics` is async; drive it on a tiny current-thread runtime. It
        // only touches the tokio RwLock, so no `enable_all` is required.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("build current-thread runtime");
        let metrics = runtime.block_on(collector.get_metrics());

        // `increment` always records 1.0, so count is the strongest proof that a
        // sample landed. The shared collector may also hold samples from sibling
        // tests (which call recalculate_workbook in parallel) — that only raises
        // these totals, never lowers them.
        let count: f64 = metrics
            .iter()
            .filter(|m| m.name == "office_recalc_duration_ms_count")
            .map(|m| m.value)
            .sum();
        let sum: f64 = metrics
            .iter()
            .filter(|m| m.name == "office_recalc_duration_ms_sum")
            .map(|m| m.value)
            .sum();

        assert!(
            count >= 1.0,
            "expected at least one recalc sample, got {count}"
        );
        assert!(
            sum > 0.0 && sum.is_finite(),
            "expected a finite, positive recalc duration sum, got {sum}"
        );
    }
}

#[cfg(test)]
mod oracle_tests;
