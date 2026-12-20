//! Port of webtest-office-fidelity/29_sheet_scale_guard.js.
//!
//! The recalculation budget guard and preflight helpers moved from
//! handlers/cell_ops.rs into handlers/cascade.rs and paste now calls the
//! cached-graph variant; assertions are mapped to those current seams.

use super::support::{between, ordered, read, require_text};

const CELL_OPS: &str = "botserver/crates/botsheet/src/handlers/cell_ops.rs";
const GRID_OPS: &str = "botserver/crates/botsheet/src/handlers/grid_ops.rs";
const CASCADE: &str = "botserver/crates/botsheet/src/handlers/cascade.rs";
const BUDGET: &str = "botserver/crates/botsheet/src/scale/budget.rs";
const SCALE_TESTS: &str = "botserver/crates/botsheet/src/scale/tests.rs";
const COLLECT: &str = "botserver/crates/botcore/src/shared/analytics/collect.rs";

#[test]
fn sheet_edit_and_paste_preflight_cascade_before_mutating_refusal_is_400() {
    let cell_ops = read(CELL_OPS);
    let grid_ops = read(GRID_OPS);
    let cascade = read(CASCADE);

    let edit = between(
        &cell_ops,
        "pub async fn handle_update_cell(",
        "sheet.updated_at = Utc::now();",
        "handle_update_cell span",
    );
    ordered(
        edit,
        "preflight_recalc_workbook(",
        "cell.value = value;",
        "single-cell edit must price workbook cascade before value write",
    );
    ordered(
        edit,
        "preflight_recalc_with_graph(\n            &sheet.worksheets[index],",
        "cell.value = value;",
        "single-cell edit must price cached-graph cascade before value write",
    );
    require_text(
        edit,
        "let recalc_started = std::time::Instant::now();",
        "edit starts the measured clock before the cascade",
    );

    let paste = between(
        &grid_ops,
        "pub async fn handle_paste(",
        "sheet.updated_at = Utc::now();",
        "handle_paste span",
    );
    ordered(
        paste,
        "preflight_recalc_with_graph(&sheet.worksheets[index], &graphs[index], &paste_roots)?;",
        "entry.value = payload.display;",
        "paste must be priced before any pasted cell is written",
    );
    require_text(
        paste,
        "let recalc_started = std::time::Instant::now();",
        "paste starts the measured clock before the cascade",
    );

    let guard = between(
        &cascade,
        "pub(crate) fn guard_recalc_budget(",
        "/// Count formulas reachable",
        "guard_recalc_budget span",
    );
    require_text(
        guard,
        "StatusCode::BAD_REQUEST",
        "budget refusal is a 400, not a 500 or silent success",
    );
    require_text(
        guard,
        "let message = format!(\"Recalculation refused: {reason}; undo or split the edit\");",
        "refusal carries the fixed actionable message",
    );
    require_text(
        guard,
        "Json(serde_json::json!({ \"error\": message }))",
        "refusal returns the message as a JSON error body",
    );
    require_text(
        guard,
        "\"recalculation memory budget exceeded\"",
        "over-budget error class gets a specific reason",
    );
    require_text(
        guard,
        "\"too many dependent formulas\"",
        "formula-ceiling error class gets a specific reason",
    );
    require_text(
        &cascade,
        "pub(crate) fn preflight_recalc(",
        "edit-side preflight helper present",
    );
    require_text(
        &grid_ops,
        "use crate::handlers::cascade::{batch_response, preflight_recalc_with_graph};",
        "paste reuses the shared preflight helper, not a private copy",
    );
}

#[test]
fn recalc_estimate_is_priced_from_workbook_tier_budget_and_refuses_over_budget() {
    let cascade = read(CASCADE);
    let budget = read(BUDGET);

    let guard = between(
        &cascade,
        "pub(crate) fn guard_recalc_budget(",
        "/// Count formulas reachable",
        "guard_recalc_budget span",
    );
    require_text(
        guard,
        "let budget = MemoryBudget::for_tier(WorkbookTier::classify(cells, total_formulas));",
        "tier is classified from the workbook, then budgeted",
    );
    require_text(
        guard,
        "estimate_recalc(&request, &budget).map_err(|error| {",
        "estimate failure is the refusal path",
    );
    require_text(
        guard,
        "bytes_per_cell: RECALC_BYTES_PER_CELL,",
        "estimate uses the declared per-cell cost",
    );

    require_text(
        &cascade,
        "const RECALC_BYTES_PER_CELL: u64 = 1_024;",
        "per-cell cost is a fixed constant",
    );
    require_text(
        &budget,
        "pub fn classify(cells: u64, formulas: u64) -> Self {",
        "tier classifier is a pure function of size",
    );
    require_text(
        &budget,
        "pub const fn for_tier(tier: WorkbookTier) -> Self {",
        "immutable canonical budget per tier",
    );
    require_text(
        &budget,
        "pub enum BudgetError {",
        "every refusal is a typed BudgetError",
    );
    require_text(
        &budget,
        "RecalcOverBudget {",
        "over-budget refusal variant exists",
    );
    require_text(
        &budget,
        "TooManyFormulas {",
        "formula-ceiling refusal variant exists",
    );

    let preflight = between(
        &cascade,
        "pub(crate) fn preflight_recalc(",
        "/// Prices a batch",
        "preflight_recalc span",
    );
    require_text(
        preflight,
        "let dependents = reachable.len().saturating_sub(roots.len()) as u64;",
        "dependents are actually counted, so the estimate is non-vacuous",
    );
    require_text(
        preflight,
        "guard_recalc_budget(",
        "preflight delegates to the budget guard",
    );
}

#[test]
fn successful_recalcs_record_measured_pii_safe_duration_with_refusal_and_budget_tests() {
    let cell_ops = read(CELL_OPS);
    let grid_ops = read(GRID_OPS);
    let collect = read(COLLECT);
    let scale_tests = read(SCALE_TESTS);

    let edit = between(
        &cell_ops,
        "pub async fn handle_update_cell(",
        "sheet.updated_at = Utc::now();",
        "handle_update_cell span",
    );
    require_text(
        edit,
        "let recalc_ms = recalc_started.elapsed().as_secs_f64() * 1000.0;",
        "edit duration is measured with Instant::elapsed, not a hardcoded constant",
    );
    require_text(
        edit,
        "record_office_recalc_optional(Some(state.metrics_collector.as_ref()), recalc_ms, \"sheet\").await;",
        "edit measured duration is recorded with app=\"sheet\"",
    );

    let paste = between(
        &grid_ops,
        "pub async fn handle_paste(",
        "sheet.updated_at = Utc::now();",
        "handle_paste span",
    );
    require_text(
        paste,
        "let recalc_started = std::time::Instant::now();",
        "paste clock remains measured",
    );
    require_text(
        paste,
        "let recalc_ms = recalc_started.elapsed().as_secs_f64() * 1000.0;",
        "paste duration is measured from the real cascade clock",
    );
    require_text(
        paste,
        "record_office_recalc_optional(Some(metrics.as_ref()), recalc_ms, \"sheet\").await;",
        "paste emits the same measured Sheet recalc metric",
    );

    require_text(
        &collect,
        "pub const OFFICE_RECALC_DURATION_MS: &str = \"office_recalc_duration_ms\";",
        "stable canonical metric name",
    );
    require_text(
        &collect,
        "pub async fn record_office_recalc_optional(",
        "optional recorder entry point",
    );
    require_text(
        &collect,
        "record_duration_distribution(collector, OFFICE_RECALC_DURATION_MS, scope, duration_ms).await;",
        "duration distribution is actually emitted",
    );
    require_text(
        &collect,
        "scope.insert(\"app\".to_string(), sanitize_label(app));",
        "app label is sanitized before it reaches the exporter",
    );
    require_text(
        &collect,
        "fn sanitize_label(raw: &str) -> String {",
        "label sanitizer is present",
    );
    require_text(
        &collect,
        "no file name, user id or tenant id is accepted.",
        "documented PII boundary for the metric label",
    );

    require_text(
        &scale_tests,
        "fn budget_refuses_over_budget_recalculation() {",
        "refusal test exists",
    );
    require_text(
        &scale_tests,
        "fn incremental_estimate_prices_only_the_affected_cells() {",
        "within-budget test exists",
    );
    require_text(
        &scale_tests,
        "fn large_workbook_plan_stays_under_cap_and_is_deterministic() {",
        "saturated/capped workbook test exists",
    );
    require_text(
        &scale_tests,
        "assert!(estimate.estimated_bytes <= budget.max_recalc_bytes);",
        "within-budget test asserts estimate stays under tier cap",
    );
    require_text(
        &scale_tests,
        "Err(BudgetError::RecalcOverBudget {",
        "saturation test asserts the concrete over-budget error",
    );
}
