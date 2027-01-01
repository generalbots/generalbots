//! Offline Rust botcheck regression for #4403.
//!
//! Bulk stage moves must resolve each selected deal's pipeline, target stage,
//! required fields and probability with the same rules as preview/single move,
//! apply the shared transition once per distinct authorized row, and report
//! partial results in the existing result area. Source-only checks plus a
//! small pure model of the acceptance scenarios: no server, browser, Node or
//! Python.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn missing(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: unexpected `{needle}`");
}

#[test]
fn bulk_stage_uses_shared_pipeline_rules_and_only_commits_eligible_rows() {
    let bulk = read("botserver/crates/botxrm/src/handlers/bulk_csv.rs");
    for needle in [
        "load_stage_catalog(&mut conn, branch_id)",
        "catalog.pipeline_for(row.custom_fields.as_ref(), row.category_slug.as_deref())",
        "catalog.target_for(&stage, pipeline_id)",
        "target.required_fields.iter().any(",
        "probability: target.probability",
        "terminal: target.terminal_kind",
        "crate::authz::caller_visibility(&mut conn, &headers)",
        "visibility.can_modify(row.owner_id)",
        "apply_stage_transition(",
        "if outcome.changed {",
        "\"Stage not found\"",
        "unique_ids",
        "failed.push(row.id)",
        "skipped.push(row.id)",
        "trigger_deal_stage_change",
    ] {
        contains(&bulk, needle, "bulk stage rule");
    }
    missing(&bulk, "stage_probability(&stage)", "global stage probability");
    contains(
        &bulk,
        "LeadBulkActionResult { updated, deleted: 0, failed, skipped }",
        "bulk stage reports validated failures and skips",
    );

    let preview = read("botserver/crates/botxrm/src/handlers/stage_preview.rs");
    for rule in [
        "validate_stage_target(stage, self, pipeline_id)?",
        "catalog.has_definition(stage, pipeline_id) || is_default_stage(stage)",
        "self.required_fields_for(stage, pipeline_id)",
        "self.probability_for(stage, pipeline_id)",
        "self.terminal_kind_for(stage, pipeline_id)",
    ] {
        contains(&preview, rule, "shared stage target");
    }
    contains(&preview, "required_fields: Vec<String>", "catalogue required fields");
    contains(&preview, "xrm_pipeline_stages::required_fields", "batch-load required fields");
    contains(
        &preview,
        "pub(crate) fn required_fields_for(\n        &self,",
        "shared catalogue required-fields lookup",
    );
    contains(&preview, "pub(crate) fn is_default_stage", "shared default-stage rule");

    let authz = read("botserver/crates/botxrm/src/authz.rs");
    contains(&authz, "pub fn can_modify(&self, record_owner: Option<Uuid>) -> bool", "batch visibility rule");

    let transition = read("botserver/crates/botxrm/src/handlers/stage_transition.rs");
    contains(&transition, "Some(TerminalKind::Won)", "shared won terminal");
    contains(&transition, "Some(TerminalKind::Lost)", "shared lost terminal");
}

#[test]
fn bulk_stage_ui_announces_partial_results_and_keeps_failed_rows() {
    let bulk = read("botui/ui/suite/xrm/xrm-bulk.js");
    contains(
        &bulk,
        "if ((result.skipped || 0) > 0) escalateNotice(grid);",
        "partial skipped result escalates alert",
    );
    contains(&bulk, "function escalateNotice(grid)", "accessible escalation helper");
    contains(
        &bulk,
        "notice(grid, selections[grid].summary(result), (result.failed || 0) > 0);",
        "existing summary contract",
    );
    contains(
        &bulk,
        "if (result.succeeded || result.skipped) refreshXrmAfterChange(grid);",
        "refresh changes once",
    );
    contains(&bulk, "xrm:stage-changed", "board and totals refresh event");
    contains(&bulk, "t('bulk-select-first', 'Select rows first')", "localized selection message");
    contains(
        &bulk,
        "t('bulk-action-failed', 'Bulk action failed — refresh to review the rows.')",
        "localized partial-failure message",
    );
    missing(&bulk, "Bulk action failed — no rows changed", "stale no-change claim");
    contains(&bulk, "cancelBtn.addEventListener('click', close);", "cancel closes lost dialog");
    contains(&bulk, "if (!pick || !pick.value) return;", "confirm requires a lost reason");
    contains(&bulk, "if (won === false && !lostReason) {", "lost close waits for a reason");

    let selection = read("botui/ui/suite/js/bulk-selection.js");
    contains(&selection, "result.succeeded += (Number(res.updated) || 0) + (Number(res.deleted) || 0)", "counts updated rows");
    contains(&selection, "skipped.forEach(function (id) { result.skippedIds.push(id); });", "keeps skipped rows");
    contains(&selection, "if (!resolved.has(id)) selected.delete(id);", "successful rows leave selection");
    contains(&selection, "retryIds = finalResult.failedIds.slice();", "failed rows retry");

    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/ui-xrm.ftl"));
        contains(&catalog, "bulk-select-first =", "bulk select locale key");
        contains(&catalog, "bulk-action-failed =", "bulk failure locale key");
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Deal {
    id: &'static str,
    workspace: &'static str,
    pipeline: &'static str,
    stage: &'static str,
    probability: i32,
    has_required_field: bool,
    updated_at: i64,
    won: Option<bool>,
    actual_close: Option<i64>,
    closed_at: Option<i64>,
    lost_reason: Option<&'static str>,
    owner: Option<&'static str>,
}

impl Deal {
    fn open(id: &'static str, workspace: &'static str, pipeline: &'static str) -> Self {
        Self {
            id,
            workspace,
            pipeline,
            stage: "new",
            probability: 10,
            has_required_field: false,
            updated_at: 1,
            won: None,
            actual_close: None,
            closed_at: None,
            lost_reason: None,
            owner: Some("rep"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Terminal {
    Won,
    Lost,
}

#[derive(Clone, Copy, Debug)]
struct StageDef {
    pipeline: &'static str,
    name: &'static str,
    probability: i32,
    requires_field: bool,
    terminal: Option<Terminal>,
}

#[derive(Debug, PartialEq)]
struct BulkResult {
    updated: usize,
    failed: Vec<&'static str>,
    skipped: Vec<&'static str>,
}

fn is_default_stage(stage: &str) -> bool {
    ["new", "qualified", "proposal", "negotiation", "won", "lost"]
        .iter()
        .any(|name| name.eq_ignore_ascii_case(stage))
}

fn stage_def<'a>(stages: &'a [StageDef], pipeline: &str, stage: &str) -> Option<&'a StageDef> {
    stages
        .iter()
        .find(|def| def.pipeline == pipeline && def.name.eq_ignore_ascii_case(stage))
}

fn builtin_probability(stage: &str) -> i32 {
    match stage {
        "new" => 10,
        "qualified" | "qualification" => 25,
        "proposal" => 50,
        "negotiation" => 75,
        "won" | "converted" => 100,
        "lost" => 0,
        _ => 25,
    }
}

fn probability_for(stages: &[StageDef], pipeline: &str, stage: &str) -> i32 {
    stage_def(stages, pipeline, stage)
        .map(|def| def.probability)
        .unwrap_or_else(|| builtin_probability(stage))
}

fn requires_field(stages: &[StageDef], pipeline: &str, stage: &str) -> bool {
    stage_def(stages, pipeline, stage)
        .map(|def| def.requires_field)
        .unwrap_or(false)
}

fn transition(deal: &mut Deal, target: &'static str, now: i64, stages: &[StageDef]) {
    let def = stage_def(stages, deal.pipeline, target).copied();
    let terminal = def
        .and_then(|def| def.terminal)
        .or_else(|| if target == "won" { Some(Terminal::Won) } else if target == "lost" { Some(Terminal::Lost) } else { None });
    let (stage, probability, won, actual_close, closed_at, lost_reason) = match terminal {
        Some(Terminal::Won) => {
            let already_won = deal.stage == target && deal.won == Some(true) && deal.closed_at.is_some();
            (
                target,
                100,
                Some(true),
                if already_won { deal.actual_close.or(Some(now)) } else { Some(now) },
                if already_won { deal.closed_at.or(Some(now)) } else { Some(now) },
                None,
            )
        },
        Some(Terminal::Lost) => {
            let already_lost = deal.stage == target && deal.won == Some(false) && deal.closed_at.is_some();
            (
                target,
                0,
                Some(false),
                if already_lost { deal.actual_close.or(Some(now)) } else { Some(now) },
                if already_lost { deal.closed_at.or(Some(now)) } else { Some(now) },
                if already_lost { deal.lost_reason } else { None },
            )
        },
        None => (
            target,
            probability_for(stages, deal.pipeline, target),
            None,
            None,
            None,
            None,
        ),
    };
    let changed = deal.stage != stage
        || deal.probability != probability
        || deal.won != won
        || deal.actual_close != actual_close
        || deal.closed_at != closed_at
        || deal.lost_reason != lost_reason;
    if !changed {
        return;
    }
    deal.stage = stage;
    deal.probability = probability;
    deal.won = won;
    deal.actual_close = actual_close;
    deal.closed_at = closed_at;
    deal.lost_reason = lost_reason;
    deal.updated_at = now;
}

fn bulk_stage(
    deals: &mut [Deal],
    workspace: &str,
    ids: &[&'static str],
    target: &'static str,
    now: i64,
    stages: &[StageDef],
    actor: Option<&str>,
    is_admin: bool,
) -> Result<BulkResult, &'static str> {
    let mut unique = Vec::new();
    for id in ids {
        if !unique.contains(id) {
            unique.push(*id);
        }
    }
    let known = |deal: &Deal| {
        stage_def(stages, deal.pipeline, target).is_some() || is_default_stage(target)
    };
    let any_known = deals
        .iter()
        .any(|deal| deal.workspace == workspace && unique.contains(&deal.id) && known(deal));
    if !any_known {
        return Err("Stage not found");
    }
    let mut result = BulkResult { updated: 0, failed: Vec::new(), skipped: Vec::new() };
    for deal in deals.iter_mut() {
        if deal.workspace != workspace || !unique.contains(&deal.id) {
            continue;
        }
        let authorized = is_admin
            || actor.is_none()
            || deal.owner.is_none()
            || deal.owner == actor;
        if !authorized {
            result.skipped.push(deal.id);
            continue;
        }
        if !known(deal) || (requires_field(stages, deal.pipeline, target) && !deal.has_required_field) {
            result.failed.push(deal.id);
            continue;
        }
        let before = deal.clone();
        transition(deal, target, now, stages);
        if *deal != before {
            result.updated += 1;
        }
    }
    Ok(result)
}

fn close_individual(deal: &mut Deal, won: bool, now: i64) {
    let target = if won { "won" } else { "lost" };
    transition(deal, target, now, &[]);
}

#[test]
fn bulk_acceptance_separates_eligible_blocked_retry_and_workspace_rows() {
    let stages = [
        StageDef {
            pipeline: "p1",
            name: "proposal",
            probability: 60,
            requires_field: true,
            terminal: None,
        },
        StageDef {
            pipeline: "p1",
            name: "won",
            probability: 100,
            requires_field: false,
            terminal: Some(Terminal::Won),
        },
        StageDef {
            pipeline: "p1",
            name: "lost",
            probability: 0,
            requires_field: false,
            terminal: Some(Terminal::Lost),
        },
    ];
    let mut a = Deal::open("A", "w1", "p1");
    a.has_required_field = true;
    let mut b = Deal::open("B", "w1", "p1");
    b.updated_at = 2;
    let c = Deal::open("C", "w1", "p1");
    let d = Deal::open("D", "w2", "p1");
    let mut deals = vec![a, b, c.clone(), d.clone()];

    let first = bulk_stage(&mut deals, "w1", &["A", "B"], "proposal", 50, &stages, Some("rep"), false)
        .expect("known target");
    assert_eq!(first, BulkResult { updated: 1, failed: vec!["B"], skipped: vec![] });
    let moved_a = deals.iter().find(|deal| deal.id == "A").expect("A");
    assert_eq!((moved_a.stage, moved_a.probability, moved_a.updated_at), ("proposal", 60, 50));
    let blocked_b = deals.iter().find(|deal| deal.id == "B").expect("B");
    assert_eq!(
        (blocked_b.stage, blocked_b.probability, blocked_b.updated_at),
        ("new", 10, 2)
    );

    let blocked = deals.iter_mut().find(|deal| deal.id == "B").expect("B");
    blocked.has_required_field = true;
    let retry = bulk_stage(&mut deals, "w1", &["A", "B", "B"], "proposal", 70, &stages, Some("rep"), false)
        .expect("known target");
    assert_eq!(retry, BulkResult { updated: 1, failed: vec![], skipped: vec![] });
    let a_after_retry = deals.iter().find(|deal| deal.id == "A").expect("A");
    assert_eq!(a_after_retry.updated_at, 50, "A is not counted a second time");
    let moved_b = deals.iter().find(|deal| deal.id == "B").expect("B");
    assert_eq!((moved_b.stage, moved_b.probability, moved_b.updated_at), ("proposal", 60, 70));
    assert_eq!(deals.iter().find(|deal| deal.id == "C"), Some(&c), "unselected row untouched");
    assert_eq!(deals.iter().find(|deal| deal.id == "D"), Some(&d), "other workspace untouched");

    let mut owned_by_other = Deal::open("E", "w1", "p1");
    owned_by_other.has_required_field = true;
    owned_by_other.owner = Some("other");
    deals.push(owned_by_other);
    let before = deals.clone();
    let unknown = bulk_stage(&mut deals, "w1", &["A"], "freeform", 80, &stages, Some("rep"), false);
    assert_eq!(unknown, Err("Stage not found"));
    assert_eq!(deals, before, "unknown target never becomes a free-text stage");
    let denied = bulk_stage(&mut deals, "w1", &["E"], "proposal", 90, &stages, Some("rep"), false)
        .expect("known target");
    assert_eq!(denied, BulkResult { updated: 0, failed: vec![], skipped: vec!["E"] });
}

#[test]
fn bulk_won_and_lost_match_individual_terminal_fields_and_retries() {
    let won_stage = [StageDef {
        pipeline: "p1",
        name: "proposal",
        probability: 60,
        requires_field: true,
        terminal: None,
    }];
    let mut bulk_won = Deal::open("W1", "w1", "p1");
    bulk_won.has_required_field = true;
    let individual_won = bulk_won.clone();
    let mut won_deals = vec![bulk_won];
    let won = bulk_stage(&mut won_deals, "w1", &["W1"], "won", 100, &won_stage, Some("rep"), false)
        .expect("known target");
    assert_eq!(won.updated, 1);
    let mut individual_closed = individual_won;
    close_individual(&mut individual_closed, true, 100);
    assert_eq!(won_deals[0], individual_closed);
    let repeat = bulk_stage(&mut won_deals, "w1", &["W1"], "won", 200, &won_stage, Some("rep"), false)
        .expect("repeat won is allowed");
    assert_eq!(repeat.updated, 0, "identical terminal retry is not counted");
    assert_eq!(won_deals[0], individual_closed);
    assert_eq!((won_deals[0].won, won_deals[0].probability, won_deals[0].closed_at), (Some(true), 100, Some(100)));

    let mut bulk_lost = Deal::open("L1", "w1", "p1");
    bulk_lost.has_required_field = true;
    let mut individual_lost = bulk_lost.clone();
    let mut lost_deals = vec![bulk_lost];
    let lost = bulk_stage(&mut lost_deals, "w1", &["L1"], "lost", 300, &won_stage, Some("rep"), false)
        .expect("lost is a default terminal target");
    assert_eq!(lost.updated, 1);
    close_individual(&mut individual_lost, false, 300);
    assert_eq!(lost_deals[0], individual_lost);
    assert_eq!((lost_deals[0].won, lost_deals[0].probability, lost_deals[0].closed_at), (Some(false), 0, Some(300)));

    let retry_lost = bulk_stage(&mut lost_deals, "w1", &["L1"], "lost", 400, &won_stage, Some("rep"), false)
        .expect("retry remains a no-op");
    assert_eq!(retry_lost.updated, 0);
}
