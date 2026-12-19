//! Port of webtest-office-fidelity/102_sheet_recalc_report.js (#3309).
//!
//! #3309: the cap is a report, not a refusal — botsheet-core keeps the cell at
//! its previous value and answers success:true with recalc.skipped; the sheet
//! names those cells in a warning strip. The refusal path that restores the old
//! value is the memory-budget preflight (400), a different condition.

use super::support::{forbid_match, locale_catalog, read, require_match, require_text, LOCALES};
use serde_json::{json, Value};

const NOTICE: &str = "botui/ui/suite/sheet/js/constants/05a_recalc_warning.js";
const SHEET_API: &str = "botui/ui/suite/sheet/js/constants/05_sheet_api.js";
const SHEET_HTML: &str = "botui/ui/suite/sheet/sheet.html";
const SHEET_CSS: &str = "botui/ui/suite/sheet/css/18_recalc_warning.css";
const CELLS_RS: &str = "botserver/crates/botsheet-core/src/types/requests/cells.rs";
const KEYS: &[&str] = &[
    "sheet-recalc-warning-title",
    "sheet-recalc-warning-body",
    "sheet-recalc-warning-more",
    "sheet-recalc-warning-cap",
    "sheet-recalc-warning-cycle",
    "sheet-recalc-warning-dismiss",
];
const MAX_NAMED_CELLS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Banner {
    pub id: String,
    pub role: String,
    pub aria_live: String,
    pub text: String,
    pub parent: String,
}

#[derive(Clone, Debug, Default)]
pub struct WarningState {
    pub banner: Option<Banner>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateOutcome {
    pub thenable: bool,
    pub success: bool,
}

fn col_name(index: i64) -> String {
    let mut n = index + 1;
    let mut out = String::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        let ch = match char::from_u32((65 + rem) as u32) {
            Some(ch) => ch,
            None => 'A',
        };
        out = format!("{ch}{out}");
        n = (n - 1) / 26;
    }
    out
}

fn ref_of(cell: &Value) -> String {
    let col = match cell.get("col").and_then(Value::as_i64) {
        Some(value) => value,
        None => 0,
    };
    let row = match cell.get("row").and_then(Value::as_i64) {
        Some(value) => value,
        None => 0,
    };
    let base = format!("{}{}", col_name(col), row + 1);
    match cell.get("sheet").and_then(Value::as_str) {
        Some(sheet) if !sheet.is_empty() => format!("{sheet}!{base}"),
        _ => base,
    }
}

fn cell_list(skipped: &[Value]) -> String {
    let named: Vec<String> = skipped
        .iter()
        .take(MAX_NAMED_CELLS)
        .map(ref_of)
        .collect();
    let joined = named.join(", ");
    if skipped.len() <= MAX_NAMED_CELLS {
        return joined;
    }
    format!("{joined} and {} more", skipped.len() - MAX_NAMED_CELLS)
}

fn count_of(skipped: &[Value], reason: &str) -> usize {
    skipped
        .iter()
        .filter(|cell| cell.get("reason").and_then(Value::as_str) == Some(reason))
        .count()
}

fn render(recalc: &Value, host: &str) -> Banner {
    let skipped = match recalc.get("skipped").and_then(Value::as_array) {
        Some(items) => items.as_slice(),
        None => &[],
    };
    let mut lines = vec![
        "Recalculation stopped early".to_string(),
        format!(
            "{} cell(s) kept their previous value: {}.",
            skipped.len(),
            cell_list(skipped)
        ),
    ];
    if count_of(skipped, "cap") > 0 {
        lines.push(
            "The recalculation cap was reached; raise BOTSHEET_MAX_RECALC_CELLS to recalculate them."
                .to_string(),
        );
    }
    let cycle = count_of(skipped, "cycle");
    if cycle > 0 {
        lines.push(format!(
            "{cycle} of them sit in a reference cycle and cannot be calculated."
        ));
    }
    lines.push("Dismiss".to_string());
    Banner {
        id: "sheet-recalc-warning".to_string(),
        role: "status".to_string(),
        aria_live: "polite".to_string(),
        text: lines.join(" "),
        parent: host.to_string(),
    }
}

impl WarningState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn report(&mut self, response: &Value) -> Option<Banner> {
        let recalc = match response.get("recalc") {
            Some(value) if !value.is_null() => value,
            _ => return None,
        };
        let skipped = match recalc.get("skipped").and_then(Value::as_array) {
            Some(items) => items,
            None => return None,
        };
        if skipped.is_empty() {
            self.banner = None;
            return None;
        }
        let banner = render(recalc, "sheet-content");
        self.banner = Some(banner.clone());
        Some(banner)
    }
}

pub fn update_cell(state: &mut WarningState, response: &Value) -> UpdateOutcome {
    state.report(response);
    let success = match response.get("success").and_then(Value::as_bool) {
        Some(value) => value,
        None => false,
    };
    UpdateOutcome {
        thenable: true,
        success,
    }
}

fn cap_reply() -> Value {
    json!({
        "id": "sheet-1", "success": true, "seq": 4,
        "recalc": {
            "evaluated": 1000, "hit_cap": true,
            "skipped": [
                { "key": "1,1", "row": 1, "col": 1, "reason": "cap" },
                { "key": "2,2", "row": 2, "col": 2, "reason": "cap" },
                { "key": "0,3", "row": 0, "col": 3, "sheet": "Sheet2", "reason": "cycle" }
            ]
        }
    })
}

#[test]
fn capped_recalculation_renders_skipped_cells_not_refusal() {
    let mut state = WarningState::new();
    let reply = cap_reply();
    let out = update_cell(&mut state, &reply);
    assert!(out.thenable, "updateCell returns a promise-like reply");
    assert!(out.success, "capped edit is accepted, not refused");

    let banner = match state.report(&reply) {
        Some(banner) => banner,
        None => {
            assert!(false, "skipped report must reach page as warning");
            return;
        }
    };
    assert_eq!(banner.id, "sheet-recalc-warning");
    assert_eq!(banner.role, "status", "warning is a status region");
    assert_eq!(banner.aria_live, "polite", "warning announced politely");
    for needle in [
        "3",
        "B2",
        "C3",
        "Sheet2!D1",
        "BOTSHEET_MAX_RECALC_CELLS",
        "reference cycle",
    ] {
        assert!(
            banner.text.contains(needle),
            "warning missing {needle:?}: {}",
            banner.text
        );
    }
    assert_eq!(banner.parent, "sheet-content", "warning sits above grid");
}

#[test]
fn warning_clears_on_complete_pass_and_survives_refusal() {
    let mut state = WarningState::new();
    update_cell(&mut state, &cap_reply());
    assert!(state.report(&cap_reply()).is_some(), "cap warning shown");

    let refused = json!({ "ok": false, "error": "Recalculation refused: too many dependent formulas" });
    update_cell(&mut state, &refused);
    assert!(
        state.banner.is_some(),
        "refused edit must not erase previous pass warning"
    );

    let complete = json!({
        "id": "sheet-1", "success": true, "seq": 5,
        "recalc": { "evaluated": 12, "hit_cap": false, "skipped": [] }
    });
    update_cell(&mut state, &complete);
    assert!(state.banner.is_none(), "complete pass removes warning");
}

#[test]
fn shipped_page_loads_renderer_and_api_reads_wire_field() {
    let html = read(SHEET_HTML);
    require_text(&html, "js/constants/05a_recalc_warning.js", "loads report module");
    require_text(&html, "css/18_recalc_warning.css", "loads stylesheet");
    require_text(
        &read(SHEET_API),
        "window.SheetRecalcWarning.report(out)",
        "cell write path surfaces report",
    );
    require_text(&read(NOTICE), "recalc.skipped", "renderer documents wire field");
    let cells = read(CELLS_RS);
    require_text(&cells, "pub recalc: RecalcReport,", "wire field serialised");
    require_text(&cells, "pub skipped: Vec<SkippedCell>,", "reply names skipped cells");
    require_text(&cells, "success: true,", "capped edit is accepted");
    let css = read(SHEET_CSS);
    forbid_match(
        &css,
        r":\s*#[0-9a-fA-F]{3,8}",
        "warning stylesheet uses --id-* tokens",
    );
    require_text(&css, "var(--id-warn)", "warning uses warn token");
}

#[test]
fn every_locale_carries_recalculation_warning_strings() {
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "ui-apps-runtime.ftl");
        for key in KEYS {
            require_match(
                &catalog,
                &format!("(?m)^{key}\\s*=\\s*\\S"),
                &format!("{locale} defines {key}"),
            );
        }
    }
}
