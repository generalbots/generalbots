//! Rust port of botui/ui/suite/tests/webtest-sheet-ocr/40_bug_proofs.js.
//!
//! The JS suite executes 59_ingest_core.js, 59a_ingest_sim.js,
//! 59b_ingest_cells.js and 62_ingest_review.js in a vm sandbox. This port
//! mirrors the pure helpers and fixed statement fixture in Rust and pins the
//! shipped implementation contracts with static checks.

use super::support::{require_all, require_text, suite};

const THRESHOLD: f64 = 0.85;

#[derive(Clone, Debug)]
struct CellData {
    value: &'static str,
    confidence: Option<f64>,
    unreadable: bool,
}

#[derive(Clone, Debug)]
struct Parse {
    rows: Vec<Vec<CellData>>,
    structures: Vec<i64>,
}

#[derive(Clone, Debug)]
struct Override {
    key: &'static str,
    corrected: &'static str,
}

#[derive(Clone, Debug)]
struct State {
    parse: Parse,
    overrides: Vec<Override>,
}

#[derive(Clone, Debug, PartialEq)]
struct PreviewCell {
    label: String,
    value: String,
    formula: String,
    status: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
struct PreviewRow {
    row: usize,
    cells: Vec<PreviewCell>,
}

fn cell(value: &'static str) -> CellData {
    CellData { value, confidence: Some(0.95), unreadable: false }
}

fn basic_row(values: [&'static str; 5]) -> Vec<CellData> {
    values.iter().map(|value| cell(value)).collect()
}

fn statement_parse() -> Parse {
    let headers = ["Date", "Description", "Debit", "Credit", "Balance"];
    let mut rows = vec![basic_row(headers)];
    rows.push(basic_row(["01/03/2026", "Opening balance", "", "", "1000.00"]));
    rows.push(basic_row(["03/03/2026", "Office supplies", "120.50", "", ""]));
    rows.push(basic_row(["05/03/2026", "Client payment", "", "500.00", ""]));
    let mut unreadable = basic_row(["07/03/2026", "Unreadable charge", "", "", ""]);
    unreadable[2].confidence = Some(0.30);
    unreadable[2].unreadable = true;
    rows.push(unreadable);
    rows.push(basic_row(["09/03/2026", "Subscription", "45.00", "", ""]));
    rows.push(basic_row(["SUBTOTAL", "", "165.50", "500.00", ""]));
    rows.push(basic_row(headers));
    let mut final_fee = basic_row(["11/03/2026", "Final fee", "12.00", "", "1300.00"]);
    final_fee[4].confidence = Some(0.78);
    rows.push(final_fee);
    rows.push(basic_row(["12/03/2026", "Closing balance", "", "", "1322.50"]));
    Parse { rows, structures: vec![6, 7] }
}

fn seeded_state() -> State {
    State { parse: statement_parse(), overrides: Vec::new() }
}

fn col_name(index: usize) -> String {
    let mut value = index + 1;
    let mut out = String::new();
    while value > 0 {
        let rem = (value - 1) % 26;
        let letter = char::from(b'A' + rem as u8);
        out.insert(0, letter);
        value = (value - 1) / 26;
    }
    out
}

fn cell_label(parse: &Parse, row: usize, col: usize) -> String {
    if row >= parse.rows.len() || col >= 5 {
        return "?".to_string();
    }
    format!("{}{}", col_name(col), row + 1)
}

fn is_low(data: Option<&CellData>) -> bool {
    let found = match data {
        Some(item) => item,
        None => return false,
    };
    match found.confidence {
        Some(value) => !value.is_finite() || value < THRESHOLD,
        None => true,
    }
}

fn is_unreadable(data: Option<&CellData>) -> bool {
    match data {
        Some(item) => item.unreadable,
        None => false,
    }
}

fn cell_at<'a>(state: &'a State, row: usize, col: usize) -> Option<&'a CellData> {
    let line = match state.parse.rows.get(row) {
        Some(line) => line,
        None => return None,
    };
    line.get(col)
}

fn cell_key(file_id: &str, row: usize, col: usize) -> String {
    format!("{file_id}:{row}:{col}")
}

fn override_for<'a>(state: &'a State, file_id: &str, row: usize, col: usize) -> Option<&'a Override> {
    let key = cell_key(file_id, row, col);
    let mut found = None;
    for item in &state.overrides {
        if item.key == key {
            found = Some(item);
            break;
        }
    }
    found
}

fn is_resolved(state: &State, file_id: &str, row: usize, col: usize) -> bool {
    override_for(state, file_id, row, col).is_some()
}

fn effective_value(state: &State, file_id: &str, row: usize, col: usize) -> String {
    if let Some(corrected) = override_for(state, file_id, row, col) {
        return corrected.corrected.to_string();
    }
    match cell_at(state, row, col) {
        None => String::new(),
        Some(item) if is_unreadable(Some(item)) => String::new(),
        Some(item) => item.value.to_string(),
    }
}

fn formula_blocked(state: &State, file_id: &str, row: usize, col: usize) -> bool {
    is_low(cell_at(state, row, col)) && !is_resolved(state, file_id, row, col)
}

fn build_preview(state: &State, file_id: &str) -> Vec<PreviewRow> {
    let parse = &state.parse;
    let inputs: [usize; 3] = [4, 2, 3];
    let mut rows = Vec::new();
    for row in 1..parse.rows.len() {
        if parse.structures.iter().any(|value| *value as usize == row) {
            continue;
        }
        let mut cells = Vec::new();
        for col in 0..5 {
            let raw = cell_at(state, row, col);
            let unconfirmed = is_low(raw) && !is_resolved(state, file_id, row, col);
            let blocked = unconfirmed
                || (inputs.contains(&col) && formula_blocked(state, file_id, row, col));
            let is_balance = col == 4;
            let formula = if !blocked && is_balance {
                if row == 1 {
                    format!("={}{}", col_name(col), row + 1)
                } else {
                    format!("={}{}+{}{}-{}{}", col_name(col), row, col_name(3), row + 1, col_name(2), row + 1)
                }
            } else {
                String::new()
            };
            let status = if blocked {
                "blocked"
            } else {
                "ok"
            };
            let value = if blocked {
                String::new()
            } else {
                effective_value(state, file_id, row, col)
            };
            cells.push(PreviewCell {
                label: cell_label(parse, row, col),
                value,
                formula,
                status,
            });
        }
        rows.push(PreviewRow { row, cells });
    }
    rows
}

#[test]
fn ocr_is_low_fails_closed_on_non_numeric_confidence() {
    let parse = statement_parse();
    let low = CellData { value: "120.50", confidence: Some(0.62), unreadable: false };
    let unknown = CellData { value: "120.50", confidence: None, unreadable: false };
    let missing = CellData { value: "120.50", confidence: None, unreadable: false };
    let high = CellData { value: "120.50", confidence: Some(0.86), unreadable: false };
    assert!(is_low(Some(&low)), "0.62 is below the threshold");
    assert!(is_low(Some(&unknown)), "\"unknown\" confidence fails closed");
    assert!(is_low(Some(&missing)), "undefined confidence fails closed");
    assert!(!is_low(Some(&high)), "0.86 is not low");
    assert!(!is_low(None), "null cell is not low");
    assert_eq!(parse.rows.len(), 10, "statement fixture keeps header and subtotal rows");

    let core = suite("sheet/js/modules-sheet-advanced/59_ingest_core.js");
    let cells = suite("sheet/js/modules-sheet-advanced/59b_ingest_cells.js");
    require_text(&core, "var THRESHOLD = 0.85;", "ingest confidence threshold");
    require_all(
        &cells,
        &[
            "function isLow(cellValue) {",
            "return Boolean(cellValue) && (!Number.isFinite(Number(cellValue.confidence)) || Number(cellValue.confidence) < C.THRESHOLD);",
        ],
        "isLow fail-closed contract",
    );
}

#[test]
fn ocr_effective_value_is_null_safe_for_missing_cell() {
    let state = seeded_state();
    let missing = effective_value(&state, "stmt", 99, 0);
    assert_eq!(missing, "", "missing cell resolves to an empty string without throwing");
    assert_eq!(effective_value(&state, "stmt", 1, 4), "1000.00", "seeded balance reads");
    let cells = suite("sheet/js/modules-sheet-advanced/59b_ingest_cells.js");
    require_all(
        &cells,
        &[
            "function cellAt(parse, row, col) {",
            "if (!parse || !Array.isArray(parse.rows) || !parse.rows[row]) return null;",
            "function effectiveValue(current, fileId, row, col) {",
            "var corrected = overrideFor(current, fileId, row, col);",
            "if (corrected) return String(corrected.corrected);",
            "var cellValue = cellAt(current.parses[fileId], row, col);",
            "return !cellValue || isUnreadable(cellValue) ? \"\" : String(cellValue.value);",
        ],
        "effectiveValue null-safe contract",
    );
}

#[test]
fn ocr_blocked_balance_cell_carries_no_derived_formula() {
    let state = seeded_state();
    let preview = build_preview(&state, "stmt");
    let blocked = &preview[5].cells[4];
    assert_eq!(blocked.label, "E9", "blocked balance cell address");
    assert_eq!(blocked.status, "blocked", "low-confidence balance is blocked");
    assert_eq!(blocked.value, "", "blocked cell carries no effective value");
    assert_eq!(blocked.formula, "", "blocked cell carries no derived formula");

    let review = suite("sheet/js/modules-sheet-advanced/62_ingest_review.js");
    require_all(
        &review,
        &[
            "var formula = !blocked && isBalance",
            "var status = blocked ? \"blocked\" : (isBalance && flag && !flag.blocked ? \"mismatch\" : \"ok\");",
            "value: blocked ? \"\" : C.effectiveValue(current, fileId, row, col),",
            "formula: formula,",
            "status: status,",
        ],
        "buildPreview blocked-cell contract",
    );
}

#[test]
fn ocr_correction_for_unreadable_cell_is_shown_in_preview() {
    let mut state = seeded_state();
    state.overrides.push(Override { key: "stmt:4:2", corrected: "77.70" });
    let preview = build_preview(&state, "stmt");
    let corrected = &preview[3].cells[2];
    assert_eq!(corrected.label, "C5", "correction targets C5");
    assert_eq!(corrected.status, "ok", "override resolves the low-confidence cell");
    assert_eq!(corrected.value, "77.70", "preview shows corrected value");
    assert_eq!(effective_value(&state, "stmt", 4, 2), "77.70", "effective value reflects override");

    let review = suite("sheet/js/modules-sheet-advanced/62_ingest_review.js");
    let cells = suite("sheet/js/modules-sheet-advanced/59b_ingest_cells.js");
    require_text(&review, "var unconfirmed = C.isLow(raw) && !C.isResolved(current, fileId, row, col);", "unconfirmed gate");
    require_all(
        &cells,
        &[
            "function isConfirmed(current, fileId, row, col) {",
            "function isResolved(current, fileId, row, col) {",
            "return isConfirmed(current, fileId, row, col) || Boolean(overrideFor(current, fileId, row, col));",
            "function formulaBlocked(current, fileId, row, col) {",
        ],
        "override resolution contract",
    );
}
