//! Offline Rust botcheck regression for #4402.
//!
//! One terminal stage transition owns the closure fields (stage, won,
//! probability, business date, closure timestamp, reason and update time).
//! Source-only checks: no server, browser, Node or Python.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn missing(haystack: &str, needle: &str, label: &str) {
    assert!(!haystack.contains(needle), "unexpected {label}: {needle}");
}

#[test]
fn every_stage_write_path_uses_one_terminal_transition() {
    let transition = read("botserver/crates/botxrm/src/handlers/stage_transition.rs");
    for field in [
        "xrm_deals::stage.eq",
        "xrm_deals::won.eq",
        "xrm_deals::probability.eq",
        "xrm_deals::actual_close_date.eq",
        "xrm_deals::closed_at.eq",
        "xrm_deals::lost_reason.eq",
        "xrm_deals::updated_at.eq",
    ] {
        contains(&transition, field, "central transition field");
    }
    assert_eq!(
        transition.matches("xrm_deals::closed_at.eq").count(),
        1,
        "closure timestamp written once in the central UPDATE"
    );
    contains(&transition, "pub fn apply_stage_transition", "shared transition");
    contains(&transition, "StageTransitionOutcome", "saved row result");
    contains(&transition, "pub after: XrmDeal", "saved row returned");

    let opportunities = read("botserver/crates/botxrm/src/handlers/opportunities.rs");
    contains(&opportunities, "apply_stage_transition(", "Close uses transition");
    contains(&opportunities, "Ok(Json(outcome.after))", "Close returns saved row");
    missing(&opportunities, "xrm_deals::closed_at.eq", "Close separate closed_at");
    missing(&opportunities, "xrm_deals::won.eq(Some(req.won))", "Close separate won");

    let deals = read("botserver/crates/botxrm/src/handlers/deals.rs");
    contains(&deals, "apply_stage_transition(", "board move uses transition");
    contains(&deals, "Ok(Json(outcome.after))", "board move returns saved row");
    missing(&deals, "xrm_deals::closed_at.eq", "board separate closed_at");

    let mutate = read("botserver/crates/botxrm/src/handlers/deals_mutate.rs");
    contains(&mutate, "apply_stage_transition(", "deal edit uses transition");
    missing(&mutate, "xrm_deals::closed_at.eq", "deal edit separate closed_at");
    missing(&mutate, "xrm_deals::won.eq(won)", "deal edit separate won");

    let lifecycle = read("botserver/crates/botxrm/src/handlers/lifecycle.rs");
    contains(&lifecycle, "apply_stage_transition(", "lead edit uses transition");
    missing(&lifecycle, "xrm_deals::closed_at.eq", "lead edit separate closed_at");

    let bulk = read("botserver/crates/botxrm/src/handlers/bulk_csv.rs");
    contains(&bulk, "apply_stage_transition(", "bulk stage uses transition");
    contains(&bulk, "if outcome.changed {", "bulk audits changed rows only");
}

#[test]
fn terminal_semantics_preserve_dates_reasons_and_retries() {
    let transition = read("botserver/crates/botxrm/src/handlers/stage_transition.rs");
    contains(&transition, "Some(TerminalKind::Won)", "won terminal");
    contains(&transition, "Some(TerminalKind::Lost)", "lost terminal");
    contains(&transition, "Some(TerminalKind::Converted)", "converted terminal");
    contains(&transition, "won: Some(true)", "won flag");
    contains(&transition, "won: Some(false)", "lost flag");
    contains(&transition, "probability: 100", "won probability");
    contains(&transition, "probability: 0", "lost probability");
    contains(&transition, "closed_at: Some(transition.now)", "action timestamp");
    contains(&transition, "close_date", "business close date");
    contains(&transition, "clean_lost_reason(transition.lost_reason)", "lost reason");
    contains(&transition, "before.closed_at.is_some()", "already terminal detection");
    contains(&transition, "next.closed_at = before.closed_at;", "retry keeps timestamp");
    contains(&transition, "if same_values(&before, &next)", "identical retry no-op");
    contains(&transition, "changed: false", "retry unchanged");

    // Reopening a closed row clears every incompatible closure field.
    let open_arm = transition
        .split("None => NextState {")
        .nth(1)
        .and_then(|rest| rest.split("},").next())
        .unwrap_or("");
    assert!(open_arm.contains("won: None"), "reopen clears won");
    assert!(open_arm.contains("actual_close_date: None"), "reopen clears business date");
    assert!(open_arm.contains("closed_at: None"), "reopen clears timestamp");
    assert!(open_arm.contains("lost_reason: None"), "reopen clears lost reason");

    // Converted stays distinct from Won: never won=true, no lost reason.
    let converted_arm = transition
        .split("Some(TerminalKind::Converted) => NextState {")
        .nth(1)
        .and_then(|rest| rest.split("},").next())
        .unwrap_or("");
    assert!(converted_arm.contains("won: None"), "converted is not won/lost");
    assert!(converted_arm.contains("lost_reason: None"), "converted has no loss reason");

    let opportunities = read("botserver/crates/botxrm/src/handlers/opportunities.rs");
    contains(&opportunities, "if outcome.changed {", "Close audits changed only");
    contains(&opportunities, "if req.won {\n        None\n    } else {\n        req.lost_reason.as_deref()\n    }", "Close keeps reason only on Lost");
    contains(&opportunities, "action: if req.won { \"close_won\" } else { \"close_lost\" }", "Close audit action");

    let deals = read("botserver/crates/botxrm/src/handlers/deals.rs");
    contains(&deals, "if outcome.changed {", "board skips duplicate events");
    contains(&deals, "if old != stage {", "board only triggers on change");
}

#[test]
fn close_refreshes_existing_views_once_and_announces_failure() {
    let bulk = read("botui/ui/suite/xrm/xrm-bulk.js");
    contains(&bulk, "function refreshXrmAfterChange(grid)", "shared refresh");
    contains(&bulk, "window.reloadXrmGrid(grid)", "grid refresh");
    contains(&bulk, "document.body.dispatchEvent(new CustomEvent('xrm:stage-changed'))", "board and summary refresh");
    contains(&bulk, "if (result.succeeded || result.skipped) refreshXrmAfterChange(grid);", "refresh once after success");
    contains(&bulk, "notice(grid, selections[grid].summary(result), (result.failed || 0) > 0);", "failure summary alert");
    contains(&bulk, "el.setAttribute('role', isAlert ? 'alert' : 'status')", "accessible error role");
    contains(&bulk, "xrm-close-failed", "localized close failure");
    contains(&bulk, "xrm-close-select-first", "localized selection message");
    contains(&bulk, "xrm-close-lost-unavailable", "localized lost dialog fallback");
    missing(&bulk, "notice('opportunities', 'Close failed", "hardcoded close error");
    missing(&bulk, "return { updated: 1, failed: [] }", "unparsed close response");

    let pipeline = read("botui/ui/suite/xrm/xrm-pipeline.js");
    contains(&pipeline, "xrm:stage-changed", "stage change event");
    contains(&pipeline, "document.querySelectorAll('.summary-value[data-summary]')", "summary refresh");
    contains(&pipeline, "document.querySelectorAll('.pipeline-cards')", "board refresh");

    let panel = read("botui/ui/suite/xrm/xrm-pipeline-move-panel.js");
    contains(&panel, "card.setAttribute('data-deal-stage', fromStage);", "failed board move keeps old stage");
    contains(&panel, "setStatus(t('xrm-move-failed'", "board failure status");
}

#[test]
fn close_strings_exist_in_all_ten_locales() {
    let keys = [
        "xrm-close-select-first =",
        "xrm-close-failed =",
        "xrm-close-lost-unavailable =",
    ];
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/ui-xrm.ftl"));
        for key in keys {
            contains(&catalog, key, "locale key");
        }
    }
}
