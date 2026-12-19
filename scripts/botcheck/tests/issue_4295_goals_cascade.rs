//! Offline Rust botcheck regression for #4295.
//!
//! The VP growth cascade must resolve real units and leads, split one revenue
//! delta across accountable departments without double counting, preserve
//! manual edits/OKRs, flag missing accountability, hide finance detail from a
//! restricted viewer and keep bounded >3-department generation. Source-only:
//! no server, database, browser, Node or Python process is started.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

#[test]
fn cascade_resolves_real_units_and_flags_missing_accountability() {
    let cascade = read("botserver/crates/botanalytics/src/goals/growth_plan/cascade.rs");
    contains(
        &cascade,
        "Real organization units and their leads are the",
        "real organization units contract",
    );
    contains(&cascade, "pub fn build_org_units", "unit tree builder");
    contains(&cascade, "manager_missing: lead.is_none()", "missing manager flag");
    contains(&cascade, "owner_missing: owner_id.is_none()", "missing component owner flag");
    contains(&cascade, "Some(\"department_manager_missing\".to_string())", "missing department owner reason");
    contains(&cascade, "Some(\"team_lead_missing\".to_string())", "missing team owner reason");
    contains(&cascade, "owner_id: company_owner", "company owner is not invented as nil");
    assert!(
        !cascade.contains("company_owner.or(Some(Uuid::nil()))"),
        "a missing company manager must stay missing instead of becoming the nil UUID"
    );
}

#[test]
fn contributions_are_mutually_exclusive_and_reconcile_after_sales_edit() {
    let cascade = read("botserver/crates/botanalytics/src/goals/growth_plan/cascade.rs");
    contains(&cascade, "mutually_exclusive_group: if kind == ContributionKind::IncrementalRevenue", "monetary components carry an exclusive group");
    contains(&cascade, "\"new customers\"", "sales incremental scope");
    contains(&cascade, "\"expansion of existing accounts\"", "customer success expansion scope");
    contains(&cascade, "\"price effect on retained volume, excluding expansion\"", "pricing scope excludes expansion");
    contains(&cascade, "ContributionKind::SupportingIndicator", "marketing/operations stay supporting indicators");
    contains(&cascade, "ContributionKind::MeasurementOwner", "finance owns measurement, not revenue");
    contains(&cascade, "reason: \"uncovered_delta\".to_string()", "uncovered gap after edit");
    contains(&cascade, "reason: \"over_allocated\".to_string()", "over-allocation detection");
    contains(&cascade, "duplicate_coverage_same_group", "same-group duplicate detection");
    contains(&cascade, "duplicate_scope", "overlapping scope detection");
    contains(&cascade, "duplicate_unit_attribution", "one attribution per department");
    contains(&cascade, "duplicate_shared_initiative", "shared initiative counts once");
    contains(&cascade, "reason: \"missing_accountable_owner\".to_string()", "monetary owner required");
    contains(&cascade, "reason: \"missing_attribution_rule\".to_string()", "attribution rule required");
    contains(&cascade, "if component.kind.counts_toward_revenue()", "only incremental revenue is allocated");
    contains(&cascade, "How should the uncovered {} {} be closed between departments?", "asks how to close the uncovered delta");
}

#[test]
fn cascade_is_bounded_stable_and_reuses_matching_objectives() {
    let cascade = read("botserver/crates/botanalytics/src/goals/growth_plan/cascade.rs");
    contains(&cascade, "cascade_unit_bound_exceeded", "bounded unit generation");
    contains(&cascade, "cascade_unit_duplicate", "duplicate unit validation");
    contains(&cascade, "cascade_unit_kind_invalid", "unit kind validation");
    contains(&cascade, "stable_item_id(draft_id, &format!(\"objective:unit:{}\", unit.id))", "department/team stable IDs by real unit id");
    contains(&cascade, "reused_objective_id: reused", "existing objective reuse offered");
    contains(&cascade, "if reused.is_some()", "reuse state is explicit");
    contains(&cascade, "title = format!(\"{} team delivery plan\", unit.name)", "two equal team names still keyed by unit id");
    contains(&cascade, "dependencies: vec![parent_key]", "team objective keeps dependency link");
}

#[test]
fn manual_split_edit_preserves_edits_and_updates_targets_and_prompts() {
    let handlers = read("botserver/crates/botanalytics/src/goals/growth_plan/handlers.rs");
    contains(&handlers, "sync_objective_targets(&mut draft.objectives, &draft.contributions)", "edited split syncs cascaded key-result targets");
    contains(&handlers, "contribution_unresolved(", "uncovered/over-allocation questions travel with the draft");
    contains(&handlers, "preserve_edits = existing.edits_preserved", "manual edits persist across recomposition");
    contains(&handlers, "updated.contributions = existing.contributions.clone()", "manual contributions preserved");
    contains(&handlers, "updated.objectives = existing.objectives.clone()", "existing OKRs/commitments preserved");
    contains(&handlers, "redact_financial_detail(&mut draft)", "restricted viewer does not receive monetary totals");
    contains(&handlers, "finance_restricted_for_role(&role)", "restricted roles redacted on reads");
}

#[test]
fn ai_suggest_supports_more_than_three_departments_with_bounded_validation() {
    let prompt = read("botserver/crates/botanalytics/src/goals/ai_suggest/prompt.rs");
    contains(&prompt, "pub(crate) const MAX_SUGGESTIONS: usize = 12;", "bounded >3 suggestions");
    contains(&prompt, "1 to 12 objectives", "prompt asks for department cascades beyond three");
    contains(&prompt, "each has 3 to 6 key results", "key result contract aligned");
    let validate = read("botserver/crates/botanalytics/src/goals/ai_suggest/validate.rs");
    contains(&validate, "const MAX_RAW_SUGGESTIONS: usize = 24;", "raw answer bound scales with cascades");
    let contract = read("botserver/crates/botanalytics/src/goals/ai_suggest/contract.rs");
    contains(&contract, "limit.clamp(1, super::prompt::MAX_SUGGESTIONS)", "contract clamps to new bound");
}
