use super::sheet_structured_dialogs::{save_scenario, solve};
use super::sheet_structured_model::{Cell, Env};
use super::support::{read, require_text, suite};

#[test]
fn structured_preview_is_local_until_acknowledged_apply() {
    let modules = [
        "botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js",
        "botui/ui/suite/sheet/js/modules-sheet-advanced/05_clipboard.js",
        "botui/ui/suite/sheet/js/modules-sheet-advanced/37a_structured_geometry.js",
        "botui/ui/suite/sheet/js/modules-sheet-advanced/38_structured_core.js",
        "botui/ui/suite/sheet/js/modules-sheet-advanced/38a_structured_commit.js",
        "botui/ui/suite/sheet/js/modules-sheet-advanced/41a_structured_goalseek_solver.js",
        "botui/ui/suite/sheet/js/modules-sheet-advanced/41_structured_goalseek.js",
        "botui/ui/suite/sheet/js/modules-sheet-advanced/42_structured_scenarios.js",
    ];
    for module in modules {
        assert!(!read(module).is_empty(), "missing module {module}");
    }
    let core = suite("sheet/js/modules-sheet-advanced/38_structured_core.js");
    let commit = suite("sheet/js/modules-sheet-advanced/38a_structured_commit.js");
    let goal = suite("sheet/js/modules-sheet-advanced/41_structured_goalseek.js");
    let scenarios = suite("sheet/js/modules-sheet-advanced/42_structured_scenarios.js");
    require_text(&core, "Write scope: workbook {workbook} · sheet {worksheet} · {count} cell(s) will change", "scope line");
    require_text(&core, "Preview stays in this browser. Apply changes the workbook.", "preview note");
    require_text(&core, "Local only — kept in this browser, not saved to the workbook.", "local-only note");
    require_text(&commit, "writer.updateCell(item.entry.ref, item.value)", "writer call");
    require_text(&commit, "if (!S.hasWorkbookWriter())", "local-only branch");
    require_text(&commit, "local: true", "local result flag");
    require_text(&commit, "result.stale", "stale failure");
    require_text(&commit, "result.queued", "offline failure");
    require_text(&commit, "result.timedOut", "timeout failure");
    require_text(&goal, "S.writeValue(changing, proposed", "goal seek apply");
    require_text(&goal, "reconcile: uncertainRetry", "goal seek reconcile");
    require_text(&goal, "\"Wrote {value} to {cell}; undo is available.\"", "goal seek success");
    require_text(&goal, "\"Applied {value} to {cell} in this browser only; the workbook was not changed.\"", "goal seek local");
    require_text(&scenarios, "S.writeValues(entries, \"sheet-structured-scenarios\", \"Scenarios\", { reconcile: true })", "scenario apply");
    require_text(&scenarios, "\"Scenario {name} applied.\"", "scenario success");
    require_text(&scenarios, "\"Scenario {name} applied in this browser only; the workbook was not changed.\"", "scenario local");

    // 1. Goal seek preview has zero writes and apply commits once.
    let mut env = Env::new(true);
    let mut dialog = solve(&mut env, "B1", "20", "A1");
    assert!(dialog.preview_note.contains("Preview stays"));
    assert_eq!(env.saves, 0, "preview sent save requests");
    assert_eq!(env.mutations, 0, "preview mutated cells");
    assert_eq!(env.value_of("A1"), "3", "preview changed A1");
    assert!(dialog.result.contains("10"), "preview did not report solution");
    dialog.click_apply(&mut env);
    assert_eq!(env.saves, 1, "expected one save request");
    assert_eq!(env.mutations, 1, "expected one cell mutation");
    assert_eq!(env.value_of("A1"), "10", "apply wrote wrong value");
    assert!(dialog.status.contains("Wrote"), "apply did not report acknowledged write");
    assert!(!dialog.status_error, "successful apply must not be an error");

    // 2. Scenario preview has zero writes and apply commits once.
    let mut env = Env::new(true);
    env.original_set("A1", Cell { value: Some("55".to_string()), formula: None, bold: true });
    env.mutations = 0;
    env.saves = 0;
    let mut dialog = save_scenario(&mut env, "Base", "A1");
    assert_eq!(env.saves, 0, "scenario preview saved");
    assert_eq!(env.mutations, 0, "scenario preview mutated");
    env.original_set("A1", Cell { value: Some("99".to_string()), formula: None, bold: true });
    env.mutations = 0;
    env.saves = 0;
    assert!(dialog.apply_enabled, "scenario apply not offered");
    dialog.apply(&mut env);
    assert_eq!(env.saves, 1, "expected one save request");
    assert_eq!(env.mutations, 1, "expected one cell mutation");
    assert_eq!(env.value_of("A1"), "55", "apply wrote wrong value");
    assert!(env.bold_of("A1"), "apply dropped cell metadata");
    assert!(dialog.status.contains("applied"), "apply did not report acknowledged write");
    assert!(!dialog.status_error, "applied scenario must not be an error");

    // 3. One-of-two rejection reports partial commit and retries only the rest.
    let mut env = Env::new(true);
    env.set_cell("A1", Cell { value: Some("55".to_string()), formula: None, bold: false });
    env.set_cell("B1", Cell { value: Some("60".to_string()), formula: None, bold: false });
    let mut dialog = save_scenario(&mut env, "Budget", "A1,B1");
    env.original_set("A1", Cell { value: Some("10".to_string()), formula: None, bold: false });
    env.original_set("B1", Cell { value: Some("20".to_string()), formula: None, bold: false });
    env.mutations = 0;
    env.saves = 0;
    env.partial = true;
    dialog.apply(&mut env);
    assert_eq!(env.saves, 2, "expected both saves once");
    assert_eq!(env.mutations, 1, "partial commit mutated wrong count");
    assert_eq!(env.value_of("A1"), "55", "accepted A1 not reconciled");
    assert_eq!(env.value_of("B1"), "20", "rejected B1 was rolled back");
    assert!(dialog.status.contains("Applied 1 of 2"), "partial commit not reported: {}", dialog.status);
    assert!(dialog.status_error, "partial commit must be an error status");
    assert!(dialog.apply_enabled, "partial commit did not keep Retry available");
    env.partial = false;
    dialog.apply(&mut env);
    assert_eq!(env.saves, 3, "retry sent wrong request count");
    assert_eq!(env.refs[2], "B1", "retry re-sent accepted cell");
    assert_eq!(env.mutations, 2, "retry mutated wrong count");
    assert_eq!(env.value_of("B1"), "60", "retry did not write B1");
    assert!(dialog.status.contains("applied"), "retry did not report acknowledged batch");

    // 4. Refused save keeps preview intact and is not reported as success.
    let mut env = Env::new(true);
    let mut dialog = solve(&mut env, "B1", "20", "A1");
    env.offline = true;
    dialog.click_apply(&mut env);
    assert_eq!(env.saves, 1, "expected rejected attempt once");
    assert_eq!(env.mutations, 0, "refused save mutated cells");
    assert_eq!(env.value_of("A1"), "3", "refused save changed A1");
    assert!(dialog.status.contains("Not applied"), "refused save reported as success: {}", dialog.status);
    assert!(dialog.status_error, "refused save must be an error status");
    assert!(!dialog.apply_disabled, "refused save did not keep Retry available");

    // 5. Stale revision keeps preview intact and is not reported as success.
    let mut env = Env::new(true);
    let mut dialog = solve(&mut env, "B1", "20", "A1");
    env.stale = true;
    dialog.click_apply(&mut env);
    assert_eq!(env.saves, 1, "expected stale attempt once");
    assert_eq!(env.mutations, 0, "stale save mutated cells");
    assert_eq!(env.value_of("A1"), "3", "stale save changed A1");
    assert!(dialog.status.contains("workbook changed"), "stale revision not explained: {}", dialog.status);
    assert!(!dialog.apply_disabled, "stale save did not keep Retry available");

    // 6. Refused scenario batch leaves every local cell unchanged.
    let mut env = Env::new(true);
    env.set_cell("A1", Cell { value: Some("55".to_string()), formula: None, bold: false });
    env.set_cell("B1", Cell { value: Some("60".to_string()), formula: None, bold: false });
    let mut dialog = save_scenario(&mut env, "Budget", "A1,B1");
    env.original_set("A1", Cell { value: Some("99".to_string()), formula: None, bold: false });
    env.original_set("B1", Cell { value: Some("88".to_string()), formula: None, bold: false });
    env.mutations = 0;
    env.saves = 0;
    env.offline = true;
    dialog.apply(&mut env);
    assert_eq!(env.saves, 2, "expected both saves attempted once");
    assert_eq!(env.mutations, 0, "refused batch mutated cells");
    assert_eq!(env.value_of("A1"), "99", "refused batch changed A1");
    assert_eq!(env.value_of("B1"), "88", "refused batch changed B1");
    assert!(dialog.status.contains("Not applied"), "refused batch reported as success");
    assert!(dialog.status.contains("offline"), "refused batch did not explain failure: {}", dialog.status);
    assert!(dialog.apply_enabled, "refused batch did not keep Retry available");

    // 7. Timeout after acceptance reconciles without duplicate write.
    let mut env = Env::new(true);
    let mut dialog = solve(&mut env, "B1", "20", "A1");
    env.hang = true;
    dialog.click_apply(&mut env);
    assert_eq!(env.saves, 1, "expected hung attempt once");
    assert_eq!(env.mutations, 0, "timed-out save mutated cells");
    assert_eq!(env.value_of("A1"), "3", "timed-out save changed A1");
    assert!(dialog.status.contains("Not confirmed"), "timeout reported as success: {}", dialog.status);
    assert!(!dialog.status.contains("Wrote"), "timeout still claimed a write");
    assert!(!dialog.apply_disabled, "timeout did not keep Retry available");
    env.hang = false;
    env.original_set("A1", Cell { value: Some("10".to_string()), formula: None, bold: true });
    dialog.click_apply(&mut env);
    assert_eq!(env.saves, 1, "reconciled retry sent edit again");
    assert!(dialog.status.contains("already accepted"), "reconciled retry not explained: {}", dialog.status);
    assert!(!dialog.status.contains("Wrote"), "reconciled retry claimed a second write");

    // 8. Accepted commit survives reopen and undo restores value + formatting.
    let mut env = Env::new(true);
    let mut dialog = solve(&mut env, "B1", "20", "A1");
    dialog.click_apply(&mut env);
    assert_eq!(env.value_of("A1"), "10", "accepted commit did not write A1");
    assert!(env.bold_of("A1"), "accepted commit dropped formatting");
    assert!(dialog.status.contains("undo is available"), "accepted commit did not offer undo");
    assert!(env.can_undo(), "accepted commit produced no undo entry");
    let reopened = env.open_goal_seek();
    assert_eq!(env.value_of("A1"), "10", "reopen lost accepted value");
    assert!(reopened.result.is_empty(), "reopen showed a stale solution");
    assert!(reopened.apply_disabled, "reopened dialog armed Apply without a solve");
    assert_eq!(env.saves, 1, "reopen sent a save request");
    env.undo();
    assert_eq!(env.value_of("A1"), "3", "undo restored wrong value");
    assert!(env.bold_of("A1"), "undo dropped cell formatting");
    assert_eq!(env.saves, 2, "undo did not persist restored value");

    // 9. Scope line names workbook, worksheet and affected count.
    let mut env = Env::new(true);
    env.set_cell("A1", Cell { value: Some("3".to_string()), formula: None, bold: false });
    env.set_cell("B1", Cell { value: Some("6".to_string()), formula: Some("=A1*2".to_string()), bold: false });
    env.mutations = 0;
    env.saves = 0;
    let goal_scope = env.scope_line(1);
    assert!(goal_scope.contains("Budget 2027"), "goal scope lost workbook: {goal_scope}");
    assert!(goal_scope.contains("Q1"), "goal scope lost worksheet: {goal_scope}");
    assert!(goal_scope.contains("1 cell"), "goal scope lost count: {goal_scope}");
    let mut scenario = save_scenario(&mut env, "Base", "A1");
    assert!(env.scope_line(scenario.scope_count()).contains("1 cell"));
    scenario.add_cell("B1");
    let after_add = env.scope_line(scenario.scope_count());
    assert!(after_add.contains("Budget 2027") && after_add.contains("Q1"));
    assert!(after_add.contains("2 cell"), "scenario scope did not follow cells: {after_add}");
    assert_eq!(env.saves, 0, "closing dialogs sent a save request");
    assert_eq!(env.mutations, 0, "closing dialogs mutated cells");

    // 10. Goal seek without a writer stays local and never claims a save.
    let mut env = Env::new(false);
    let mut dialog = solve(&mut env, "B1", "20", "A1");
    assert!(dialog.preview_note.contains("Local only"), "local-only dialog promised save");
    dialog.click_apply(&mut env);
    assert_eq!(env.saves, 0, "local-only apply attempted a save");
    assert_eq!(env.value_of("A1"), "10", "local-only apply did not update grid");
    assert!(dialog.status.contains("browser only"), "local-only apply did not say it stayed local");
    assert!(dialog.status.contains("workbook was not changed"), "local-only apply claimed save");
    assert!(!dialog.status.contains("Wrote"), "local-only apply still claimed write");

    // 11. Scenarios without a writer stay local and never claim a save.
    let mut env = Env::new(false);
    env.set_cell("A1", Cell { value: Some("55".to_string()), formula: None, bold: false });
    let mut dialog = save_scenario(&mut env, "Base", "A1");
    assert!(dialog.preview_note.contains("Local only"), "local-only scenario promised save");
    env.original_set("A1", Cell { value: Some("99".to_string()), formula: None, bold: false });
    env.mutations = 0;
    env.saves = 0;
    dialog.apply(&mut env);
    assert_eq!(env.saves, 0, "local-only scenario attempted a save");
    assert_eq!(env.value_of("A1"), "55", "local-only scenario did not update grid");
    assert!(dialog.status.contains("browser only"), "local-only scenario did not say it stayed local");
    assert!(dialog.status.contains("workbook was not changed"), "local-only scenario claimed save");
}
