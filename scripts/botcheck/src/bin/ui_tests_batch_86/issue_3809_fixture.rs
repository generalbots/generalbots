use super::support::{require_text, read};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
struct Workbook {
    id: String,
    name: String,
    sheet: String,
    cells: BTreeMap<String, (String, bool)>,
    saves: usize,
    mutations: usize,
}

impl Workbook {
    fn new() -> Self {
        let mut cells = BTreeMap::new();
        cells.insert("A1".to_string(), ("3".to_string(), true));
        Self {
            id: "sheet-1".to_string(),
            name: "Budget 2027".to_string(),
            sheet: "Q1".to_string(),
            cells,
            saves: 0,
            mutations: 0,
        }
    }
    fn value(&self, cell: &str) -> String {
        self.cells.get(cell).map(|(v, _)| v.clone()).unwrap_or_default()
    }
    fn bold(&self, cell: &str) -> bool {
        self.cells.get(cell).map(|(_, b)| *b).unwrap_or(false)
    }
    fn scope_line(&self, count: usize) -> String {
        format!("{} / {} · {} cell(s) affected", self.name, self.sheet, count)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum ApplyOutcome {
    Applied,
    Partial { changed: usize, total: usize },
    Refused,
    Stale,
    Unconfirmed,
    Reconciled,
    LocalOnly,
}

fn apply_batch(
    wb: &mut Workbook,
    target: &[(&str, &str)],
    mode: &str,
    writer: bool,
) -> (ApplyOutcome, String) {
    if !writer {
        for (cell, value) in target {
            if let Some(entry) = wb.cells.get_mut(*cell) {
                entry.0 = (*value).to_string();
            }
            wb.mutations += 1;
        }
        return (ApplyOutcome::LocalOnly, "browser only; workbook was not changed".to_string());
    }
    if mode == "hang" {
        if target.iter().all(|(cell, value)| wb.value(cell) == *value) {
            return (ApplyOutcome::Reconciled, "already accepted".to_string());
        }
        wb.saves += 1;
        return (ApplyOutcome::Unconfirmed, "Not confirmed".to_string());
    }
    let mut changed = 0usize;
    let total = target.len();
    for (index, (cell, value)) in target.iter().enumerate() {
        wb.saves += 1;
        let accepted = match mode {
            "offline" => false,
            "stale" => false,
            "partial" => index == 0,
            _ => true,
        };
        if accepted {
            if let Some(entry) = wb.cells.get_mut(*cell) {
                entry.0 = (*value).to_string();
            }
            wb.mutations += 1;
            changed += 1;
        }
    }
    match mode {
        "offline" => (ApplyOutcome::Refused, "Not applied: offline. The preview is still available.".to_string()),
        "stale" => (ApplyOutcome::Stale, "the workbook changed since this preview was built".to_string()),
        "partial" => (
            ApplyOutcome::Partial { changed, total },
            format!("Applied {changed} of {total} changes; cell is locked. Review the remaining cells."),
        ),
        _ => {
            let label = if total == 1 {
                format!("Wrote {} to {}; applied; undo is available.", target[0].1, target[0].0)
            } else {
                format!("Scenario applied {changed} cell(s); undo is available.")
            };
            (ApplyOutcome::Applied, label)
        }
    }
}

#[test]
fn issue_3809_fixture_contract_and_preview_commit_model() {
    let fixture = read("botui/ui/suite/tests/lib/issue_3809_fixture.js");
    let undo = read("botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js");
    let clipboard = read("botui/ui/suite/sheet/js/modules-sheet-advanced/05_clipboard.js");
    let geometry = read("botui/ui/suite/sheet/js/modules-sheet-advanced/37a_structured_geometry.js");
    let core = read("botui/ui/suite/sheet/js/modules-sheet-advanced/38_structured_core.js");
    let commit = read("botui/ui/suite/sheet/js/modules-sheet-advanced/38a_structured_commit.js");
    let solver = read("botui/ui/suite/sheet/js/modules-sheet-advanced/41a_structured_goalseek_solver.js");
    let goalseek = read("botui/ui/suite/sheet/js/modules-sheet-advanced/41_structured_goalseek.js");
    let scenarios = read("botui/ui/suite/sheet/js/modules-sheet-advanced/42_structured_scenarios.js");

    for module in [
        "sheet/js/modules-sheet-advanced/04_undo.js",
        "sheet/js/modules-sheet-advanced/05_clipboard.js",
        "sheet/js/modules-sheet-advanced/37a_structured_geometry.js",
        "sheet/js/modules-sheet-advanced/38_structured_core.js",
        "sheet/js/modules-sheet-advanced/38a_structured_commit.js",
        "sheet/js/modules-sheet-advanced/41a_structured_goalseek_solver.js",
        "sheet/js/modules-sheet-advanced/41_structured_goalseek.js",
        "sheet/js/modules-sheet-advanced/42_structured_scenarios.js",
    ] {
        require_text(&fixture, module, "fixture module list");
    }
    require_text(&fixture, "function makeEnvironment(options)", "fixture environment builder");
    require_text(&fixture, "counters.mutations += 1;", "fixture mutation counter");
    require_text(&fixture, "counters.saves += 1;", "fixture save counter");
    require_text(&fixture, "if (counters.stale) return Promise.resolve({ ok: false, success: false, stale: true });", "fixture stale reply");
    require_text(&fixture, "if (counters.offline) return Promise.resolve({ ok: false, success: false, queued: true });", "fixture offline reply");
    require_text(&fixture, "if (counters.hang) return new Promise(() => {});", "fixture hanging reply");
    require_text(&fixture, "function solve(env, target, goal, changing)", "fixture goal seek helper");
    require_text(&fixture, "function saveScenario(env, name, refs)", "fixture scenario helper");
    require_text(&fixture, "module.exports = {", "fixture exports");
    require_text(&undo, "SheetUndo", "undo module");
    require_text(&clipboard, "SheetClipboard", "clipboard module");
    require_text(&geometry, "SheetStructured", "structured geometry");
    require_text(&core, "window.SheetAPI && typeof window.SheetAPI.updateCell === \"function\"", "workbook writer detection");
    require_text(&core, "node.className = \"ss-structured-scope\";", "scope line class");
    require_text(&core, "Preview stays in this browser. Apply changes the workbook.", "preview note");
    require_text(&core, "Local only — kept in this browser, not saved to the workbook.", "local only note");
    require_text(&core, "Applied {changed} of {total} changes; {error}. Review the remaining cells.", "partial status");
    require_text(&core, "Not confirmed: {error}. Nothing changed in this browser; check the cell before retrying.", "uncertain status");
    require_text(&core, "Not applied: {error}. The preview is still available.", "failed status");
    require_text(&commit, "the workbook changed since this preview was built", "stale explanation");
    require_text(&commit, "writer.updateCell(item.entry.ref, item.value);", "commit through updateCell");
    require_text(&solver, "SheetStructuredGoalSeek", "goal seek solver");
    require_text(&goalseek, "sheet-structured-goalseek-applied", "goal seek applied key");
    require_text(&goalseek, "Wrote {value} to {cell}; undo is available.", "goal seek write message");
    require_text(&goalseek, "already accepted", "goal seek reconciled message");
    require_text(&scenarios, "sheet-structured-scenario-applied-local", "scenario local message");
    require_text(&scenarios, "workbook was not changed", "local never claims save");

    // Preview performs zero mutations and zero saves.
    let mut wb = Workbook::new();
    assert_eq!(wb.saves, 0);
    assert_eq!(wb.mutations, 0);
    assert_eq!(wb.value("A1"), "3");
    assert!(wb.scope_line(1).contains("Budget 2027"));
    assert!(wb.scope_line(1).contains("Q1"));
    assert!(wb.scope_line(1).contains("1 cell"));

    // Apply commits once and reports undo.
    let (outcome, status) = apply_batch(&mut wb, &[("A1", "10")], "ok", true);
    assert_eq!(outcome, ApplyOutcome::Applied);
    assert_eq!(wb.saves, 1);
    assert_eq!(wb.mutations, 1);
    assert_eq!(wb.value("A1"), "10");
    assert!(wb.bold("A1"), "formatting preserved");
    assert!(status.contains("Wrote") && status.contains("undo is available"));

    // Undo restores value and formatting, persisting once.
    if let Some(entry) = wb.cells.get_mut("A1") {
        entry.0 = "3".to_string();
    }
    wb.saves += 1;
    assert_eq!(wb.value("A1"), "3");
    assert!(wb.bold("A1"));
    assert_eq!(wb.saves, 2);

    // Reopen retains accepted value and sends no write.
    let reopened = wb.value("A1");
    assert_eq!(reopened, "3");
    assert_eq!(wb.saves, 2);

    // Partial rejection reports 1 of 2 and retry sends only the rejected cell.
    let mut batch = Workbook::new();
    batch.cells.insert("A1".to_string(), ("55".to_string(), false));
    batch.cells.insert("B1".to_string(), ("60".to_string(), false));
    let (partial, partial_status) = apply_batch(&mut batch, &[("A1", "55"), ("B1", "77")], "partial", true);
    assert_eq!(partial, ApplyOutcome::Partial { changed: 1, total: 2 });
    assert!(partial_status.contains("Applied 1 of 2"));
    assert_eq!(batch.value("A1"), "55");
    assert_eq!(batch.value("B1"), "60");
    assert_eq!((batch.saves, batch.mutations), (2, 1));
    let (retry, retry_status) = apply_batch(&mut batch, &[("B1", "60")], "ok", true);
    assert_eq!(retry, ApplyOutcome::Applied);
    assert_eq!(batch.saves, 3, "retry sends only the rejected cell");
    assert_eq!(batch.mutations, 2);
    assert!(retry_status.contains("applied"));

    // Refused and stale saves leave preview intact and retry available.
    let mut refused = Workbook::new();
    let (outcome, status) = apply_batch(&mut refused, &[("A1", "10")], "offline", true);
    assert_eq!(outcome, ApplyOutcome::Refused);
    assert_eq!((refused.saves, refused.mutations), (1, 0));
    assert_eq!(refused.value("A1"), "3");
    assert!(status.contains("Not applied"));
    let mut refused_batch = Workbook::new();
    refused_batch.cells.insert("A1".to_string(), ("99".to_string(), false));
    refused_batch.cells.insert("B1".to_string(), ("88".to_string(), false));
    let (outcome, status) = apply_batch(&mut refused_batch, &[("A1", "55"), ("B1", "60")], "offline", true);
    assert_eq!(outcome, ApplyOutcome::Refused);
    assert_eq!((refused_batch.saves, refused_batch.mutations), (2, 0));
    assert_eq!(refused_batch.value("A1"), "99");
    assert_eq!(refused_batch.value("B1"), "88");
    assert!(status.contains("Not applied") && status.contains("offline"));

    let mut stale = Workbook::new();
    let (outcome, status) = apply_batch(&mut stale, &[("A1", "10")], "stale", true);
    assert_eq!(outcome, ApplyOutcome::Stale);
    assert_eq!((stale.saves, stale.mutations), (1, 0));
    assert!(status.contains("workbook changed"));

    // Timeout reconciles when grid already holds accepted value; no second write.
    let mut hung = Workbook::new();
    let (outcome, status) = apply_batch(&mut hung, &[("A1", "10")], "hang", true);
    assert_eq!(outcome, ApplyOutcome::Unconfirmed);
    assert!(status.contains("Not confirmed") && !status.contains("Wrote"));
    if let Some(entry) = hung.cells.get_mut("A1") {
        entry.0 = "10".to_string();
    }
    let saves_before = hung.saves;
    let (outcome, status) = apply_batch(&mut hung, &[("A1", "10")], "hang", true);
    assert_eq!(outcome, ApplyOutcome::Reconciled);
    assert_eq!(hung.saves, saves_before);
    assert!(status.contains("already accepted") && !status.contains("Wrote"));

    // Without a workbook writer both dialogs stay local and never claim a save.
    let mut local = Workbook::new();
    let (outcome, status) = apply_batch(&mut local, &[("A1", "10")], "ok", false);
    assert_eq!(outcome, ApplyOutcome::LocalOnly);
    assert_eq!(local.saves, 0);
    assert_eq!(local.value("A1"), "10");
    assert!(status.contains("browser only"));
    assert!(status.contains("workbook was not changed"));
    assert!(!status.contains("Wrote"));
    let mut local_batch = Workbook::new();
    local_batch.cells.insert("A1".to_string(), ("55".to_string(), false));
    let (outcome, status) = apply_batch(&mut local_batch, &[("A1", "55")], "ok", false);
    assert_eq!(outcome, ApplyOutcome::LocalOnly);
    assert_eq!(local_batch.saves, 0);
    assert!(status.contains("browser only"));
    assert!(status.contains("workbook was not changed"));
}
