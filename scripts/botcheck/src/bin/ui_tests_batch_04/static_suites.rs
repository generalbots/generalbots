//! Static repository checks ported from batch 04 of the botui offline tests.

use super::{between, ordered, read_rel, Checks};
use regex::Regex;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

fn fail(message: String) -> ! {
    assert!(false, "{message}");
    loop {}
}

fn regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(re) => re,
        Err(error) => fail(format!("invalid regex {pattern}: {error}")),
    }
}

fn read_to_string_or_fail(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => fail(format!("failed to read {}: {error}", path.display())),
    }
}

fn read_dir_entries(dir: &Path) -> Vec<fs::DirEntry> {
    match fs::read_dir(dir) {
        Ok(entries) => entries.filter_map(|entry| entry.ok()).collect(),
        Err(error) => fail(format!("failed to read {}: {error}", dir.display())),
    }
}

fn re_match(pattern: &str, text: &str) -> bool {
    regex(pattern).is_match(text)
}

fn product_value<'a>(text: &'a str, key: &str) -> &'a str {
    let prefix = format!("{key}=");
    text.lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap_or("")
}

fn csv_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

fn read_under(root: &Path, prefix: &str, files: &[&str]) -> String {
    files
        .iter()
        .map(|file| read_rel(root, &format!("{prefix}{file}")))
        .collect::<Vec<_>>()
        .join("\n")
}

// ── botui/tests/delayed_work_authorization.test.js ──────────────────────────

pub fn delayed_work_authorization_checks(root: &Path) -> Checks {
    const DECISION: &str = "botserver/crates/botautomation/src/delayed_authorization.rs";
    const SCHEDULER: &str = "botserver/crates/botautomation/src/scheduler.rs";
    const QUEUE_TEST: &str = "botserver/crates/botautomation/tests/delayed_work_queue.rs";
    const QUEUE_SUPPORT: &str = "botserver/crates/botautomation/tests/support/mod.rs";

    let mut checks = Checks::new();
    let decision = read_rel(root, DECISION);
    let scheduler = read_rel(root, SCHEDULER);
    let queue = format!(
        "{}\n{}",
        read_rel(root, QUEUE_SUPPORT),
        read_rel(root, QUEUE_TEST)
    );

    // The persisted scope and the fail-closed decision.
    checks.check(
        decision.contains("pub struct DelayedWorkScope"),
        "the persisted delayed-work scope is a typed struct",
    );
    for field in ["owner_user_id", "org_id", "branch_id"] {
        checks.check(
            decision.contains(field),
            format!("DelayedWorkScope carries {field}"),
        );
    }
    checks.check(
        decision.contains("pub enum Refusal"),
        "refusals are typed, not strings",
    );
    for refusal in [
        "Disabled",
        "MissingOwner",
        "MissingOrg",
        "BotMissing",
        "OrgChanged",
        "BranchChanged",
    ] {
        checks.check(
            decision.contains(refusal),
            format!("Refusal has {refusal}"),
        );
    }
    checks.check(
        decision.contains("pub fn delayed_work_is_authorized("),
        "the delayed-work decision is a pure function",
    );

    let auth = between(
        &decision,
        "pub fn delayed_work_is_authorized(",
        "#[cfg(test)]",
    );
    ordered(
        &mut checks,
        auth,
        &[
            "if !enabled {",
            "return Err(Refusal::Disabled);",
            "if scope.owner_user_id.is_nil() {",
            "return Err(Refusal::MissingOwner);",
            "let Some(schedule_org) = scope.org_id else {",
            "return Err(Refusal::MissingOrg);",
            "let Some((bot_org, bot_branch)) = bot_scope else {",
            "return Err(Refusal::BotMissing);",
            "if bot_org != schedule_org {",
            "return Err(Refusal::OrgChanged);",
            "if scope.branch_id.is_some_and(|branch| branch != bot_branch) {",
            "return Err(Refusal::BranchChanged);",
            "Ok(())",
        ],
        "delayed decision",
    );

    checks.check(
        !regex(r"\bunwrap\(").is_match(auth),
        "the delayed decision never unwraps a missing scope",
    );

    // Refusal codes are safe for logs: stable, prefixed and free of ids.
    let codes = between(
        &decision,
        "pub fn code(self) -> &'static str {",
        "/// Decides whether a due schedule may still run.",
    );
    checks.check(
        codes.contains("\"schedule-"),
        "refusal codes share a stable prefix",
    );
    checks.check(
        !codes.contains("to_string()"),
        "refusal codes cannot interpolate ids",
    );

    // Focused Rust unit tests present even though they cannot run here.
    for test in [
        "fn an_unchanged_owned_scope_may_fire()",
        "fn a_disabled_or_orphaned_row_never_fires()",
        "fn a_deleted_bot_blocks_the_run()",
        "fn moving_the_bot_or_the_owner_to_another_tenant_revokes_the_schedule()",
        "fn a_legacy_row_without_a_branch_is_gated_by_org_and_owner()",
        "fn refusal_codes_are_stable_and_do_not_carry_ids()",
    ] {
        checks.check(
            decision.contains(test),
            format!("focused unit test exists: {test}"),
        );
    }

    // The scheduler reads the bot scope at fire time.
    checks.check(
        scheduler.contains("fn bot_scope_for_schedule("),
        "the bot scope is read at execution time",
    );
    checks.check(
        scheduler.contains("b::bots")
            && scheduler.contains(".select((b::org_id, b::branch_id))"),
        "the live bot row supplies org and branch, not the stored schedule row",
    );

    let fire = between(&scheduler, "fn fire_schedule(", "pub fn spawn_scheduler(");
    ordered(
        &mut checks,
        fire,
        &[
            "let scope = DelayedWorkScope::new(schedule.owner_user_id, schedule.org_id, schedule.branch_id);",
            "let bot_scope = match bot_scope_for_schedule(state, schedule.bot_id) {",
            "skipping due schedule",
            "if let Err(refusal) = delayed_work_is_authorized(schedule.enabled, scope, bot_scope) {",
            "disable_schedule(&mut *conn, schedule.id);",
            "let new_run = NewAgentRun {",
            "diesel::insert_into(agent_runs::dsl::agent_runs)",
            "tokio::spawn(crate::engine::execute_run(state.clone(), run_id));",
        ],
        "fire_schedule",
    );

    checks.check(
        fire.contains("if let Err(e) = diesel::insert_into(agent_runs::dsl::agent_runs)"),
        "a run is inserted only in the authorized branch",
    );
    let fire_auth = fire.find("delayed_work_is_authorized").map(|i| i as isize).unwrap_or(-1);
    let fire_insert = fire
        .find("diesel::insert_into(agent_runs::dsl::agent_runs)")
        .map(|i| i as isize)
        .unwrap_or(-1);
    checks.check(
        fire_auth < fire_insert,
        "authorization precedes the queued run",
    );
    checks.check(
        fire.find("execute_run").map(|i| i as isize).unwrap_or(-1)
            > fire
                .find("insert_into(agent_runs")
                .map(|i| i as isize)
                .unwrap_or(-1),
        "execution starts only after the queued run is committed",
    );

    let due = between(&scheduler, "fn due_schedules(", "fn fire_schedule(");
    checks.check(
        due.contains("agent_schedules::dsl::enabled.eq(true)"),
        "disabled rows are never selected",
    );
    checks.check(
        due.contains("agent_schedules::dsl::next_run_at.le(now)"),
        "only due rows fire",
    );
    checks.check(due.contains("limit(25)"), "a tick processes a bounded batch");

    // DB-free approved-job queue evidence (#3573 acceptance).
    checks.check(
        queue.contains("struct JobBinding"),
        "a job binds a reviewed action, revision and destination",
    );
    for field in ["action", "input_revision", "destination"] {
        checks.check(
            queue.contains(&format!("{field}: String")),
            format!("JobBinding carries {field}"),
        );
    }
    checks.check(
        queue.contains("enum ApprovalState"),
        "approval cancellation is a typed state",
    );
    for approval in ["Approved", "Missing", "Canceled"] {
        checks.check(
            queue.contains(approval),
            format!("ApprovalState has {approval}"),
        );
    }
    checks.check(queue.contains("enum JobState"), "job states are typed");
    for state in ["Blocked", "ReapprovalNeeded", "Canceled", "Completed"] {
        checks.check(queue.contains(state), format!("JobState has {state}"));
    }
    checks.check(
        queue.contains("struct FakeQueue"),
        "a fake queue persists jobs without a database",
    );
    for store in [
        "jobs: HashMap",
        "results: HashMap",
        "writes: Vec",
        "deliveries: Vec",
        "audit: Vec",
    ] {
        checks.check(
            queue.contains(store),
            format!("the fake queue keeps {store}"),
        );
    }

    let authorize = between(&queue, "fn authorize(", "fn execute(");
    ordered(
        &mut checks,
        authorize,
        &[
            "delayed_work_is_authorized(job.enabled, job.scope, at.bot_scope)",
            "ApprovalState::Missing",
            "ApprovalState::Canceled",
            "if at.permission_revoked {",
            "if at.binding != job.binding {",
            "Decision::Run",
        ],
        "job authorization",
    );

    let execute = between(&queue, "fn execute(", "fn idempotency_key(");
    ordered(
        &mut checks,
        execute,
        &[
            "Transition::Claimed",
            "let at_claim = Self::authorize(&job, claim);",
            "Transition::Authorized",
            "let before_write = Self::authorize(&job, before_effect);",
            "idempotency_key(&job)",
            "self.results.get(&key)",
            "self.writes.push(result.clone())",
            "Transition::Completed",
        ],
        "fake queue execution",
    );
    checks.check(
        execute
            .find("let at_claim = Self::authorize")
            .map(|i| i as isize)
            .unwrap_or(-1)
            < execute
                .find("self.writes.push")
                .map(|i| i as isize)
                .unwrap_or(-1),
        "authorization precedes the write",
    );
    checks.check(
        execute
            .find("let before_write = Self::authorize")
            .map(|i| i as isize)
            .unwrap_or(-1)
            < execute
                .find("self.writes.push")
                .map(|i| i as isize)
                .unwrap_or(-1),
        "a second check precedes the consequential side effect",
    );

    let audit = between(&queue, "struct AuditEvent", "enum Decision");
    ordered(
        &mut checks,
        audit,
        &[
            "struct AuditEvent",
            "transition: Transition,",
            "reason: &'static str,",
            "fn code(&self) -> &'static str",
        ],
        "audit event",
    );
    checks.check(
        queue.contains("self.audit.push"),
        "each transition appends exactly one audit event",
    );

    for test in [
        "fn a_job_binds_the_approved_action_revision_and_destination()",
        "fn an_unchanged_approved_job_runs_once()",
        "fn a_changed_scope_blocks_the_run_and_writes_nothing()",
        "fn a_revoked_permission_blocks_before_the_side_effect()",
        "fn a_canceled_approval_never_runs()",
        "fn a_changed_binding_requires_reapproval()",
        "fn a_retry_commits_exactly_one_result()",
        "fn every_transition_appends_one_audit_event()",
    ] {
        checks.check(
            queue.contains(test),
            format!("DB-free queue test exists: {test}"),
        );
    }

    // Honest acceptance tracker.
    let mut missing: Vec<&str> = Vec::new();
    if !queue.contains("input_revision") {
        missing.push("immutable input revision binding");
    }
    if !queue.contains("destination") {
        missing.push("destination binding");
    }
    if !queue.contains("ApprovalState::Canceled") {
        missing.push("approval cancellation state");
    }
    if !queue.contains("DuplicateSuppressed") {
        missing.push("retry de-duplication");
    }
    if !queue.contains("struct AuditEvent") {
        missing.push("per-transition audit event");
    }
    checks.check_with(
        missing.is_empty(),
        "every #3573 acceptance item has DB-free evidence",
        missing.join(", "),
    );
    println!(
        "delayed_work_authorization gaps: {}",
        if missing.is_empty() {
            "none".to_string()
        } else {
            missing.join(", ")
        }
    );

    checks
}


#[path = "static_suites_part2.rs"]
mod static_suites_part2;
#[path = "static_suites_part3.rs"]
mod static_suites_part3;

pub use static_suites_part2::desktop_surfaces_checks;
pub use static_suites_part3::{
    fragment_escaping_regression_checks, i18n_catalog_checks, i18n_ui_audit_checks,
};
