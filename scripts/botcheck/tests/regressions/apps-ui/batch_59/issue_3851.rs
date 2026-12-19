use crate::apps_ui::batch_59::folder_root::sheet_model::{plan, Mode, PlanResult, SheetEnv};
use crate::apps_ui::batch_59::folder_root::support::{between, require_absent, require_match, require_text, suite};

#[test]
fn source_exposes_awaitable_cell_commit_and_honest_failures() {
    let api = suite("sheet/js/constants/05_sheet_api.js");
    require_match(&api, r"updateCell:\s*function \(ref, value, ctx\)", "cell API");
    require_text(&api, "post(\"/api/sheet/cell\", body)", "cell endpoint");
    require_text(&api, "return { ok: false, queued: true };", "transport rejection queues");
    require_text(
        &api,
        "const writes = D.pendingWrites || (D.pendingWrites = new Map());",
        "pending writes map",
    );
    require_text(
        &api,
        "const request = track(sheetId, start.then(performWrite));",
        "writes tracked per workbook",
    );
    require_text(&api, "writes.has(id)", "flush waits on pending writes");

    let boot = suite("sheet/js/constants/06_boot.js");
    require_match(&boot, r"function commitCellEdit\(ref, value, options\)", "awaitable commit");
    require_text(&boot, "D.commitCell = commitCellEdit;", "commit exposed on SheetDefaults");
    require_text(
        &boot,
        "window.GBSheetCellCommit = { commit: commitCellEdit };",
        "commit exposed for automation",
    );
    require_text(
        &boot,
        "return Promise.resolve(request).then(function (result) {",
        "commit awaits result",
    );
    require_text(&boot, "outcome.status = \"committed\";", "only ack commits");
    require_text(&boot, "outcome.status = \"queued\";", "queued outcome tracked");
    require_text(&boot, "restoreBar();", "failed write restores bar");
    require_text(&boot, "function reportFailure() {", "failure reporter");
    require_text(
        &boot,
        "Could not update {cell}. The previous value was kept.",
        "honest failure copy",
    );
    require_text(
        &boot,
        "{cell} was not saved yet — the change is queued for the next connection.",
        "queued copy",
    );
    let failure = between(&boot, "function reportFailure() {", "return message;");
    require_absent(&failure, r"result\.error|outcome\.error", "raw server text is not leaked");
    require_match(
        &boot,
        r#"formulaInput\.addEventListener\("keydown", function \(e\) \{[\s\S]*?if \(e\.key === "Enter"\) \{[\s\S]*?commitFormula\(\);"#,
        "Enter uses the shared commit",
    );
    require_text(
        &boot,
        "formulaInput.addEventListener(\"change\", commitFormula);",
        "change uses the shared commit",
    );

    let steps_b = suite("js/ui-orchestrator/02_steps_b.js");
    require_text(&steps_b, "var commit = window.GBSheetCellCommit;", "automation uses shared commit");
    require_text(
        &steps_b,
        "reportStep(\"Updating cell '\" + parsed.ref + \"'…\", \"info\");",
        "progress report",
    );
    require_text(
        &steps_b,
        "if (!outcome || outcome.status !== \"committed\") {",
        "only committed succeeds",
    );
    require_text(
        &steps_b,
        "reportStep(\"Cell '\" + parsed.ref + \"' = \" + (step.value || \"\"), \"done\");",
        "done only after ack",
    );
    require_text(&steps_b, "is queued and has not been saved yet", "queued step copy");
    require_text(
        &steps_b,
        "Could not update \" + parsed.ref + \". The previous value was kept.",
        "failed step copy",
    );
    require_text(&steps_b, "cell: stepCell,", "cell executor registered");

    let steps_a = suite("js/ui-orchestrator/02_steps_a.js");
    require_text(
        &steps_a,
        "s.op === \"fill\" || s.op === \"cell\"",
        "cell step classified",
    );

    let execute = suite("js/ui-orchestrator/99_execute.js");
    require_match(
        &execute,
        r"if \(prevOk === false\) \{\s*return false;\s*\}",
        "failure stops later steps",
    );
    require_text(
        &execute,
        "reportStep(\"Automation complete: \" + plan.steps.length + \"/\" + plan.steps.length + \" steps\", \"done\");",
        "complete only without failures",
    );
    require_text(&execute, "\"Automation FAILED — \"", "failed plan reported");
}

#[test]
fn issue_3851_immediate_409_is_awaited_and_restores_without_done() {
    let mut env = SheetEnv::new(Mode::Reject);
    let result = match env.run_plan(&plan("99", None)) {
        PlanResult::Done(value) => value,
        PlanResult::Pending(_) => { assert!(false, "reject mode must settle immediately"); unreachable!() },
    };
    assert!(!result, "an immediate 409 returns false");
    assert_eq!(env.formula_input, "12", "bar value restored");
    assert_eq!(env.fetch_calls.len(), 1, "one cell write posted");
    assert!(env.cell_updated.is_empty(), "no committed cell notification");
    assert_eq!(env.done_count("B2"), 0, "no done cell step");
    assert_eq!(env.done_count("Automation complete"), 0, "never automation complete");
    let texts = env.report_texts();
    assert!(texts.contains("Could not update B2"), "failure reported honestly: {texts}");
    assert!(!texts.contains("QA edit rejected"), "raw server text not leaked: {texts}");
    assert!(
        env.announcements
            .iter()
            .any(|message| message.contains("previous value was kept")),
        "grid announces kept value"
    );
    assert_eq!(env.notifications.len(), 1, "failure notified once");
}

#[test]
fn issue_3851_delayed_409_pending_state_then_failure() {
    let mut env = SheetEnv::new(Mode::Deferred);
    let pending = match env.run_plan(&plan("99", None)) {
        PlanResult::Pending(pending) => pending,
        PlanResult::Done(_) => { assert!(false, "deferred mode must stay pending"); unreachable!() },
    };
    assert_eq!(env.formula_input, "99", "pending write leaves proposed value visible");
    assert_eq!(env.done_count("B2"), 0, "pending reports no done cell step");
    assert_eq!(env.done_count("Automation complete"), 0, "pending never reports complete");
    assert!(
        env.report_texts().contains("Updating cell 'B2'"),
        "pending write announces progress"
    );
    assert!(env.pending_writes.contains("wb1"), "pending write tracked by workbook");

    let result = env.resolve_pending_plan(pending, "rejected");
    assert!(!result, "delayed 409 returns false after resolving");
    assert_eq!(env.formula_input, "12", "delayed 409 restores bar");
    assert!(env.cell_updated.is_empty(), "delayed 409 no committed notification");
    assert!(!env.pending_writes.contains("wb1"), "settled write removed from pending set");
}

#[test]
fn issue_3851_offline_is_queued_not_saved() {
    let mut env = SheetEnv::new(Mode::Offline);
    let result = match env.run_plan(&plan("99", None)) {
        PlanResult::Done(value) => value,
        PlanResult::Pending(_) => { assert!(false, "offline settles immediately"); unreachable!() },
    };
    assert!(!result, "offline write returns false");
    assert_eq!(env.formula_input, "12", "offline restores previous value");
    assert!(env.report_texts().contains("queued"), "offline reported as queued");
    assert_eq!(env.done_count("B2"), 0, "offline reports no done cell step");
}

#[test]
fn issue_3851_acknowledgement_is_the_only_success() {
    let mut env = SheetEnv::new(Mode::Ok);
    let result = match env.run_plan(&plan("99", None)) {
        PlanResult::Done(value) => value,
        PlanResult::Pending(_) => { assert!(false, "ok settles immediately"); unreachable!() },
    };
    assert!(result, "acknowledged write returns true");
    assert_eq!(env.formula_input, "99", "acknowledged value kept");
    assert_eq!(env.fetch_calls.len(), 1, "exactly one write posted");
    assert_eq!(env.cell_updated, vec![(1, 1, "99".to_string())], "grid notified once");
    assert_eq!(env.done_count("Cell 'B2' = 99"), 1, "cell step done once");
    assert_eq!(env.done_count("Automation complete: 1/1 steps"), 1, "automation complete");
    assert_eq!(env.range_requests, 1, "range refreshed once");
}

#[test]
fn issue_3851_failed_first_step_stops_dependent_step() {
    let mut env = SheetEnv::new(Mode::Reject);
    let result = match env.run_plan(&plan("99", Some(("B3", "7")))) {
        PlanResult::Done(value) => value,
        PlanResult::Pending(_) => { assert!(false, "reject settles immediately"); unreachable!() },
    };
    assert!(!result, "failed first step returns false");
    assert_eq!(env.fetch_calls.len(), 1, "dependent cell write does not run");
    assert!(!env.report_texts().contains("B3"), "no later step reported");
}

#[test]
fn issue_3851_keyboard_path_shares_the_awaitable_commit() {
    let mut env = SheetEnv::new(Mode::Reject);
    assert_eq!(env.formula_input, "12");
    env.formula_input = "99".to_string();
    let rejected = env.keyboard_enter("99");
    assert_eq!(rejected.status, "rejected", "keyboard rejection status");
    assert_eq!(env.formula_input, "12", "keyboard rejection restores bar");
    assert_eq!(env.fetch_calls.len(), 1, "keyboard rejection posts once");
    assert!(env.cell_updated.is_empty(), "keyboard rejection does not notify grid");

    env.mode = Mode::Ok;
    env.formula_input = "99".to_string();
    let accepted = env.keyboard_enter("99");
    assert_eq!(accepted.status, "committed", "keyboard ack commits");
    assert_eq!(env.formula_input, "99", "keyboard ack keeps value");
    assert_eq!(env.fetch_calls.len(), 2, "new attempt writes once more");
    assert_eq!(env.cell_updated, vec![(1, 1, "99".to_string())], "grid notified once");
}

#[test]
fn issue_3851_retry_after_rejection_commits_once() {
    let mut env = SheetEnv::new(Mode::Reject);
    let first = env.commit_cell("B2", "99");
    assert!(!first.ok, "rejected outcome is not ok");
    assert_eq!(first.before, "12", "rejected outcome keeps pre-image");
    assert_eq!(first.status, "rejected", "first attempt rejected");
    assert!(first
        .error
        .as_deref()
        .map(|message| message.contains("Could not update B2"))
        .unwrap_or(false), "rejected outcome reports failure");
    assert_eq!(env.formula_input, "12", "rejected attempt keeps bar at old value");

    env.mode = Mode::Ok;
    env.formula_input = "99".to_string();
    let second = env.commit_cell("B2", "99");
    assert!(second.ok, "retry outcome is ok");
    assert_eq!(second.status, "committed", "retry commits");
    assert_eq!(env.fetch_calls.len(), 2, "retry adds one write");
    assert_eq!(env.cell_updated.len(), 1, "retry commits exactly once");
}
