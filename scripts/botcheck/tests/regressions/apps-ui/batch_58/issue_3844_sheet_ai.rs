use super::sheet_ai_model::{SheetEnv, WriteOutcome, SOURCE};
use super::support::{require_match, require_text, suite};

#[test]
fn sheet_ai_proposal_previews_applies_undoes_and_ignores_second_apply() {
    let mut env = SheetEnv::new(WriteOutcome::Ok);
    env.deliver(r#"{"response":"Review","action":"sheet.cell.set","data":{"cell":"A1","value":42}}"#);
    let proposal = env.proposal.as_ref().unwrap_or_else(|| { assert!(false, "typed proposal renders preview"); unreachable!() });
    assert!(env.writes.is_empty(), "receiving the answer writes nothing");
    assert!(env.reloads.is_empty(), "receiving the answer never reloads the workbook");
    assert!(proposal.diff.contains("A1"), "preview names the bound cell");
    assert!(
        proposal.diff.contains('1') && proposal.diff.contains("42"),
        "preview shows current and proposed values: {}",
        proposal.diff
    );
    assert!(
        env.button("apply") && env.button("discard") && env.button("undo"),
        "preview offers Apply, Discard and Undo"
    );
    assert!(env.disabled("undo"), "Undo is disabled until the change is applied");

    env.apply();
    assert_eq!(env.writes, vec![("A1".to_string(), "42".to_string())]);
    assert_eq!(env.cell(0, 0), "42", "Apply updates bound cell locally");
    assert_eq!(env.undo_entries.len(), 1, "Apply records one undo entry");
    assert_eq!(
        env.proposal.as_ref().map(|item| item.status.as_str()),
        Some("Change applied."),
        "Apply announces completion"
    );

    env.undo();
    assert_eq!(env.cell(0, 0), "1", "Undo restores original cell value");
    assert_eq!(
        env.proposal.as_ref().map(|item| item.status.as_str()),
        Some("Change undone."),
        "Undo announces restore"
    );

    env.apply();
    assert_eq!(env.writes.len(), 1, "a second Apply after success does not write twice");
}

#[test]
fn sheet_ai_text_only_and_malformed_answers_stay_inert() {
    let mut env = SheetEnv::new(WriteOutcome::Ok);
    env.deliver(r#"{"response":"A1 already holds the total."}"#);
    assert_eq!(env.response_text, "A1 already holds the total.");
    assert!(env.proposal.is_none(), "text-only answer renders no proposal");
    assert!(env.writes.is_empty() && env.reloads.is_empty());

    let mut malformed = SheetEnv::new(WriteOutcome::Ok);
    malformed.deliver("not json");
    assert_eq!(malformed.response_text, "not json", "malformed envelope keeps raw answer");
    assert!(malformed.proposal.is_none() && malformed.writes.is_empty());
}

#[test]
fn sheet_ai_unsupported_action_is_explained_not_executed() {
    let mut env = SheetEnv::new(WriteOutcome::Ok);
    env.deliver(r#"{"response":"Delete it","action":"sheet.delete","data":{"file_id":"s1"}}"#);
    assert_eq!(env.note.as_deref(), Some("unsupported"));
    assert!(!env.button("apply") && env.writes.is_empty());
}

#[test]
fn sheet_ai_range_proposal_applies_every_cell() {
    let mut env = SheetEnv::new(WriteOutcome::Ok);
    env.deliver(
        r#"{"response":"Fill","action":"sheet.range.set","data":{"range":"A1:B2","values":[[10,20],[30,40]]}}"#,
    );
    let diff = env.proposal.as_ref().unwrap_or_else(|| { assert!(false, "range proposal"); unreachable!() }).diff.clone();
    assert!(diff.contains("A1") && diff.contains("B2"), "range preview lists bound cells: {diff}");
    env.apply();
    assert_eq!(env.writes.len(), 4, "range Apply writes each cell once");
    assert_eq!(env.cell(1, 1), "40", "range Apply updates last cell locally");
}

#[test]
fn sheet_ai_changed_source_requires_refresh_before_apply() {
    let mut env = SheetEnv::new(WriteOutcome::Ok);
    env.deliver(r#"{"response":"Review","action":"sheet.cell.set","data":{"cell":"A1","value":42}}"#);
    env.cells.insert("0,0".to_string(), "9".to_string());
    env.apply();
    assert!(env.writes.is_empty(), "changed source cell is not overwritten");
    let proposal = env.proposal.as_ref().unwrap_or_else(|| { assert!(false, "proposal"); unreachable!() });
    assert!(proposal.status.contains("Refresh"), "stale preview asks for refresh");
    assert!(env.button("refresh") && env.disabled("apply"), "stale preview disables Apply and offers Refresh");
    env.refresh();
    let diff = env.proposal.as_ref().unwrap_or_else(|| { assert!(false, "refreshed"); unreachable!() }).diff.clone();
    assert!(diff.contains('9'), "refresh re-reads current value");
    env.apply();
    assert_eq!(env.writes, vec![("A1".to_string(), "42".to_string())]);
}

#[test]
fn sheet_ai_failed_queued_unacknowledged_and_stale_writes_keep_contract() {
    let mut failed = SheetEnv::new(WriteOutcome::Fail);
    failed.deliver(r#"{"response":"Review","action":"sheet.cell.set","data":{"cell":"A1","value":42}}"#);
    failed.apply();
    assert_eq!(failed.writes, vec![("A1".to_string(), "42".to_string())]);
    assert_eq!(failed.cell(0, 0), "1", "failed save restores original value");
    assert!(!failed.disabled("apply"), "failed save offers Apply again");
    assert!(failed.proposal.as_ref().map(|p| p.status.contains("not saved")).unwrap_or(false));

    let mut queued = SheetEnv::new(WriteOutcome::Queued);
    queued.deliver(r#"{"response":"Review","action":"sheet.cell.set","data":{"cell":"A1","value":42}}"#);
    queued.apply();
    assert_eq!(queued.writes.len(), 1, "queued save sends one write");
    assert_eq!(queued.cell(0, 0), "42", "queued save keeps edit for retry queue");
    assert!(queued.undo_entries.is_empty(), "queued save records no undo entry");
    let qp = queued.proposal.as_ref().unwrap_or_else(|| { assert!(false, "proposal kept"); unreachable!() });
    assert!(qp.status.contains("not saved"), "queued save is not reported applied");
    assert!(!queued.disabled("apply"), "queued save keeps proposal pending");
    assert!(queued.disabled("undo"), "queued save leaves Undo disabled");
    assert!(queued.reloads.is_empty(), "queued save does not reload workbook");

    let mut unack = SheetEnv::new(WriteOutcome::Unacknowledged);
    unack.deliver(r#"{"response":"Review","action":"sheet.cell.set","data":{"cell":"A1","value":42}}"#);
    unack.apply();
    assert_eq!(unack.cell(0, 0), "1", "unacknowledged save restores original value");
    let up = unack.proposal.as_ref().unwrap_or_else(|| { assert!(false, "proposal kept"); unreachable!() });
    assert!(up.status.contains("not saved"), "unacknowledged save is not reported applied");
    assert!(!unack.disabled("apply"), "unacknowledged save keeps proposal pending");
    assert!(unack.reloads.is_empty(), "unacknowledged save does not reload workbook");

    let mut stale = SheetEnv::new(WriteOutcome::Stale);
    stale.deliver(r#"{"response":"Review","action":"sheet.cell.set","data":{"cell":"A1","value":42}}"#);
    stale.apply();
    assert_eq!(stale.cell(0, 0), "1", "stale save restores original value");
    let sp = stale.proposal.as_ref().unwrap_or_else(|| { assert!(false, "proposal kept"); unreachable!() });
    assert!(sp.status.contains("Refresh"), "stale save asks for refresh");
    assert!(stale.disabled("apply") && stale.button("refresh"), "stale save disables Apply and keeps proposal");
    assert_eq!(stale.writes.len(), 1, "stale save writes cell once");
}

#[test]
fn sheet_ai_source_keeps_typed_proposal_and_no_ai_reload() {
    let source = suite(SOURCE);
    require_text(&source, "gbSheetAiWriteState", "write acknowledgement state");
    require_text(&source, "function gbSheetAiChanges(action, data, ctx)", "typed change parser");
    require_text(&source, "api.updateCell(change.ref", "typed write through SheetAPI");
    require_text(&source, "if (path === \"/api/sheet/ai\") return;", "AI answer never reloads workbook");
    require_text(&source, "data-sheet-ai-proposal", "proposal container marker");
    require_text(&source, "data-sheet-ai-apply", "apply button marker");
    require_text(&source, "sheet-ai-stale-preview", "stale preview copy");
    require_match(&source, r#"path !== \"/api/sheet/ai\" \|\| !detail\.successful"#, "only sheet AI result handled");
}
