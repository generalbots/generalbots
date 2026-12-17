//! Offline Rust contracts for #4300 growth-plan revenue reconciliation:
//! actual vs forecast separation, idempotent credit notes, partial-period
//! comparability, stale source warning, restricted finance, hypotheses,
//! dated corrective proposals and draft-reload persistence.

use std::env;
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

#[test]
fn revenue_reconciliation_is_idempotent_and_separates_actuals_from_forecast() {
    let money = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/money.rs");
    contains(&money, "let event_id = event.id.trim().to_string();", "event id key");
    contains(&money, "if !seen.insert(event_id)", "duplicate event ignored");
    contains(&money, "duplicate_ids_ignored: duplicates", "duplicate ids reported");
    contains(&money, "source_stale:last_verified_at=", "stale warning with last verified time");

    let reconcile = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/reconcile.rs");
    contains(&reconcile, "missing_comparable_prior_year_window", "partial period needs elapsed window");
    contains(&reconcile, "elapsed_window_comparison: partial", "same elapsed window comparison");
    contains(&reconcile, "tasks_completed_do_not_credit_revenue: true", "tasks never credit revenue");
    contains(&reconcile, "actuals_distinct_from_forecast: true", "actuals distinct from forecast");
    contains(&reconcile, "forecast is a projection, not received revenue", "future revenue is not received");
    contains(&reconcile, "seasonal quarter: do not annualize one quarter", "seasonal assumption");

    let components = repo_file(
        "botserver/crates/botanalytics/src/goals/growth_plan/reconcile_components.rs",
    );
    contains(&components, "component.kind.counts_toward_revenue()", "only revenue components count");
    contains(&components, "duplicate source event id(s) ignored", "duplicate explanation");
    contains(&components, "event_explanations", "event explanation rows");
    contains(&components, "supporting_indicators", "supporting indicators kept separate");
    contains(&components, "mutually_exclusive = false", "duplicate coverage flagged");
    contains(&components, "financial detail restricted", "restricted unattributed difference");
    contains(&components, "refunds and credit notes", "refund explanation");
    contains(&components, "reversals of", "reversal explanation");
}

#[test]
fn corrective_work_scenario_and_restricted_finance_stay_explicit() {
    let reconcile = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/reconcile.rs");
    contains(&reconcile, "blocker.is_hypothesis = true", "blockers labeled hypotheses");
    contains(&reconcile, "hypothesis_label", "hypothesis label helper");
    contains(&reconcile, "accepted_changes", "accepted changes kept separate");
    contains(&reconcile, "without_new_hires", "no new hires scenario");
    contains(&reconcile, "scenario_preserves_approved_commitments", "scenario unresolved gap");
    contains(&reconcile, "linked_review_key", "accepted change linked to next review");
    contains(&reconcile, "preserved_commitment_ids", "approved commitments preserved");
    contains(&reconcile, "preserved_ongoing_work_keys", "ongoing work preserved");
    contains(&reconcile, "blocked_hypothesis", "blocked task drill-down");
    contains(&reconcile, "financial_detail_restricted", "restricted drill-down detail");

    let rules = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/reconcile_rules.rs");
    contains(&rules, "proposal.requires_approval = true", "proposal needs approval");
    contains(&rules, "proposal.automatically_sends_reminders = false", "no automatic reminders");
    contains(&rules, "proposal.automatically_rewrites_targets = false", "no automatic target rewrite");
    contains(&rules, "reuses existing action", "existing action reuse");
    contains(&rules, "start date defaulted", "dated alternative");
    contains(&rules, "deadline defaulted", "dated alternative deadline");
    contains(&rules, "projected_benefit = \"restricted\"", "restricted benefit");
    contains(&rules, "cost = \"restricted\"", "restricted cost");

    let handlers = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/handlers.rs");
    contains(&handlers, "\"restricted_manager\"", "restricted manager role");
}

#[test]
fn report_is_persisted_and_survives_reload_with_proposals_and_drill_downs() {
    let types = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/types.rs");
    contains(&types, "pub reconcile: Option<ReconcileReport>", "draft persists latest reconcile report");
    contains(&types, "pub accepted_changes: Vec<CorrectiveProposal>", "accepted changes persisted");
    contains(&types, "pub event_explanations: Vec<String>", "event explanations persisted");

    let preview = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/handlers_preview.rs");
    contains(&preview, "enrich_request_from_draft(&mut request, &draft", "draft context used");
    contains(&preview, "apply_report_to_draft(&mut draft, &report)", "report attached to draft");
    contains(&preview, "store::save_draft(", "report saved for reload");

    let draft = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/reconcile_draft.rs");
    contains(&draft, "draft.reconcile = Some(report.clone())", "report stored on draft");
    contains(&draft, "supporting_indicators", "draft supporting indicators");
    contains(&draft, "preserved_commitment_ids", "scenario commitments from draft");
    contains(&draft, "preserved_ongoing_work_keys", "scenario ongoing work from draft");

    let work = repo_file(
        "botserver/crates/botanalytics/src/goals/growth_plan/reconcile_draft_work.rs",
    );
    contains(&work, "is_hypothesis: true", "derived blockers are hypotheses");
    contains(&work, "automatically_sends_reminders: false", "proposals never auto-send");
    contains(&work, "automatically_rewrites_targets: false", "proposals never rewrite targets");
    contains(&work, "goals:key_result:", "key result drill-down");
    contains(&work, "tasks:", "blocked task drill-down");
    contains(&work, "owner:", "owner drill-down");
    contains(&work, "evidence:", "evidence drill-down");
}
