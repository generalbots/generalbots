//! Edit-time recalculations: budget pricing and the cascade itself.
//!
//! Every edit used to recalculate only the edited worksheet (#784). Since
//! #3203 the cascade also walks the workbook graph, so a formula on another
//! worksheet that reads the edited cell is refreshed in the same pass. The
//! per-worksheet graphs stay cached and current for the callers that still use
//! them (paste, block write, collaboration) and remain the fast path for
//! single-worksheet workbooks.

use axum::{http::StatusCode, Json};
use botsheet_core::dependency_graph::{
    build_dependency_graph, collect_dependents, DepGraph, RecalcOutcome, WorkbookDepGraph,
    WorkbookRecalcOutcome,
};
use botsheet_core::types::{CellUpdateResponse, Worksheet};

use crate::scale::{
    estimate_recalc, BudgetError, MemoryBudget, RecalcEstimate, RecalcRequest, WorkbookTier,
};

/// Peak bytes held per evaluated cell; prices a cascade before it starts (#2435).
const RECALC_BYTES_PER_CELL: u64 = 1_024;

/// Price an edit's cascade against the tier budget; refuse with a fixed message.
pub(crate) fn guard_recalc_budget(
    cells: u64,
    total_formulas: u64,
    dirty_cells: u64,
    dependent_formulas: u64,
) -> Result<RecalcEstimate, (StatusCode, Json<serde_json::Value>)> {
    let budget = MemoryBudget::for_tier(WorkbookTier::classify(cells, total_formulas));
    let request = RecalcRequest {
        dirty_cells,
        dependent_formulas,
        total_formulas,
        bytes_per_cell: RECALC_BYTES_PER_CELL,
    };
    estimate_recalc(&request, &budget).map_err(|error| {
        let sanitized = botsecurity_core::error_sanitizer::log_and_sanitize(
            &error,
            "botsheet::handlers::cascade::recalc_budget",
            None,
        );
        log::debug!("recalc budget refusal: {}", sanitized.message);
        let reason = match error {
            BudgetError::TooManyFormulas { .. } => "too many dependent formulas",
            BudgetError::RecalcOverBudget { .. } => "recalculation memory budget exceeded",
            _ => "recalculation budget exceeded",
        };
        let message = format!("Recalculation refused: {reason}; undo or split the edit");
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": message })),
        )
    })
}

/// Count formulas reachable from the roots when no cached graph exists.
///
/// Production callers price with [`preflight_recalc_with_graph`] or
/// [`preflight_recalc_workbook`]; this one-shot form stays for tests and keeps
/// the no-cache behaviour explicit.
#[cfg(test)]
pub(crate) fn preflight_recalc(
    worksheet: &Worksheet,
    roots: &[(u32, u32)],
) -> Result<RecalcEstimate, (StatusCode, Json<serde_json::Value>)> {
    let total_formulas = worksheet
        .data
        .values()
        .filter(|cell| cell.formula.is_some())
        .count() as u64;
    let graph = build_dependency_graph(worksheet);
    let reachable = collect_dependents(roots, &graph);
    let dependents = reachable.len().saturating_sub(roots.len()) as u64;
    guard_recalc_budget(
        worksheet.data.len() as u64,
        total_formulas,
        roots.len() as u64,
        dependents,
    )
}

/// Prices a batch (paste, block write) with the session's cached per-sheet
/// graph. The topology and formula count are already maintained, so a paste
/// does not rebuild or rescan the worksheet before mutating it (#3704).
pub(crate) fn preflight_recalc_with_graph(
    worksheet: &Worksheet,
    graph: &DepGraph,
    roots: &[(u32, u32)],
) -> Result<RecalcEstimate, (StatusCode, Json<serde_json::Value>)> {
    guard_recalc_budget(
        worksheet.data.len() as u64,
        graph.formula_count() as u64,
        roots.len() as u64,
        graph.reachable_dependent_count(roots) as u64,
    )
}

/// Prices the cascade of an edit before the cell is written (#2435).
///
/// With a workbook graph the estimate covers dependents on every worksheet
/// (#3203); without one it falls back to the edited worksheet's graph.
pub(crate) fn preflight_recalc_workbook(
    worksheets: &[Worksheet],
    graph: Option<&WorkbookDepGraph>,
    index: usize,
    roots: &[(u32, u32)],
) -> Result<RecalcEstimate, (StatusCode, Json<serde_json::Value>)> {
    let cells: u64 = worksheets
        .iter()
        .map(|worksheet| worksheet.data.len() as u64)
        .sum();
    // A cached graph already tracks one entry per formula cell, so the edit
    // path must not walk every cell again just to count them (#3704).
    let total_formulas: u64 = match graph {
        Some(graph) => graph.formula_count() as u64,
        None => worksheets
            .iter()
            .map(|worksheet| {
                worksheet
                    .data
                    .values()
                    .filter(|cell| cell.formula.is_some())
                    .count() as u64
            })
            .sum(),
    };
    let dependents = match graph {
        Some(graph) => graph.reachable_dependent_count(worksheets, index, roots),
        None => match worksheets.get(index) {
            Some(worksheet) => {
                let local = build_dependency_graph(worksheet);
                collect_dependents(roots, &local)
                    .len()
                    .saturating_sub(roots.len())
            }
            None => 0,
        },
    };
    guard_recalc_budget(cells, total_formulas, roots.len() as u64, dependents as u64)
}

/// What the cascade covered: one worksheet (historical shape) or the whole
/// workbook (#3203).
pub(crate) enum CascadeOutcome {
    Sheet(RecalcOutcome),
    Workbook(WorkbookRecalcOutcome),
}

/// Answer of a batch write (paste, block set): the save envelope plus the cells
/// the cascade left stale, the same shape a single cell update returns (#3231).
/// A batch that exceeds the cap therefore names the stale cells instead of
/// silently answering `success`.
pub(crate) fn batch_response(
    id: String,
    message: String,
    outcome: &RecalcOutcome,
) -> CellUpdateResponse {
    CellUpdateResponse::new(id, Some(message), outcome)
}

/// Recalculates every dependent of `edited` (cells of worksheet `index`),
/// including dependents on other worksheets, and reports what it skipped.
///
/// The per-worksheet graph of `index` is refreshed first so the cached
/// topology the other handlers read stays accurate. When `workbook` is `None`
/// the call keeps the pre-#3203 behaviour and recalculates only this
/// worksheet; otherwise the walk itself runs over the workbook graph so
/// cross-sheet dependents are refreshed in the same pass.
pub(crate) fn recalc_after_edit(
    worksheets: &mut [Worksheet],
    graphs: &mut Vec<DepGraph>,
    index: usize,
    edited: &[(u32, u32)],
    max_iterations: usize,
    workbook: Option<&mut WorkbookDepGraph>,
) -> CascadeOutcome {
    if graphs.len() != worksheets.len() {
        *graphs = worksheets.iter().map(DepGraph::build).collect();
    }
    if let (Some(graph), Some(worksheet)) = (graphs.get_mut(index), worksheets.get(index)) {
        graph.on_edit(worksheet, edited);
    }
    match workbook {
        Some(graph) => {
            graph.on_edit(worksheets, index, edited);
            let outcome = CascadeOutcome::Workbook(graph.recalc_cascade_typed(
                worksheets,
                index,
                edited,
                max_iterations,
            ));
            refresh_charts(worksheets);
            outcome
        }
        None => {
            let outcome = match (graphs.get_mut(index), worksheets.get_mut(index)) {
                (Some(graph), Some(worksheet)) => CascadeOutcome::Sheet(
                    graph.recalc_cascade_typed_many(worksheet, edited, max_iterations),
                ),
                // Callers validate the worksheet index before editing; an
                // unexpected miss must not panic and reports an empty pass.
                _ => CascadeOutcome::Sheet(RecalcOutcome::default()),
            };
            refresh_charts(worksheets);
            outcome
        }
    }
}

/// Re-resolves chart series against the recalculated worksheet model (#4252).
/// Cached series in the model would otherwise keep the pre-edit totals even
/// though every formula cell already shows the new value; a chart may also
/// point directly at the edited literal cell with no formula in between.
fn refresh_charts(worksheets: &mut [Worksheet]) {
    let refreshed = botsheet_core::chart_data::refresh_chart_data(worksheets);
    if refreshed > 0 {
        log::debug!("sheet edit refreshed {refreshed} chart series from recalculated cells");
    }
}

#[cfg(test)]
#[path = "cascade_tests.rs"]
mod cascade_tests;
