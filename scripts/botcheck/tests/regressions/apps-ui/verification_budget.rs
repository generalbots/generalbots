//! Offline Rust botcheck regression for issue #4515.
//!
//! Verification usage is metered once per billable response, unknown usage is
//! explicit, the budget gate runs before verification and before every paid
//! request, and Run Dock / project history keep model usage out of executed
//! workspace tool counts.
//!
//! Run with:
//! `cargo test --manifest-path scripts/botcheck/Cargo.toml --test issue_4515_verification_budget`

use std::fs;
use std::path::{Path, PathBuf};

#[path = "../apps-ui/verification_budget_support/ledger.rs"]
mod ledger;

use ledger::{RecordingLedger, VerificationOutcome};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read_repo(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(
        haystack.contains(needle),
        "missing {label}: expected to find {needle:?}"
    );
}

fn approx(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn verification_usage_closes_the_budget_and_blocks_further_provider_calls() {
    let mut ledger = RecordingLedger::default();
    ledger.seed_cents(9.0);
    assert!(!ledger.decision(10).reached, "9 cents is still under the 10-cent cap");
    assert_eq!(ledger.provider_calls, 0);

    let called = ledger.execute_verification(
        10,
        "fixture-model",
        VerificationOutcome::Verified(Some((1900, 100))),
        10.0,
    );
    assert!(called, "verification is allowed while the cap is not yet reached");
    assert_eq!(ledger.provider_calls, 1);

    let entries = ledger.verification_entries();
    assert_eq!(entries.len(), 1, "verification usage is recorded exactly once");
    let verification = entries[0];
    assert_eq!(verification.total_tokens, Some(2000));
    assert_eq!(verification.input_tokens, Some(1900));
    assert_eq!(verification.output_tokens, Some(100));
    approx(verification.estimated_cost, 0.02);
    assert!(verification.usage_known);

    let metadata = verification.metadata(&[("verdict", "verified")]);
    assert_eq!(metadata.get("model").map(String::as_str), Some("fixture-model"));
    assert_eq!(metadata.get("purpose").map(String::as_str), Some("workspace_review"));
    assert_eq!(metadata.get("input_tokens").map(String::as_str), Some("1900"));
    assert_eq!(metadata.get("output_tokens").map(String::as_str), Some("100"));
    assert_eq!(metadata.get("usage_known").map(String::as_str), Some("true"));
    assert_eq!(metadata.get("usage_status").map(String::as_str), Some("reported"));
    assert_eq!(metadata.get("verdict").map(String::as_str), Some("verified"));

    approx(ledger.total_cost(), 0.11);
    let decision = ledger.decision(10);
    assert_eq!(decision.spent_cents, 11);
    assert!(decision.reached, "9 + 2 cents reaches the 10-cent cap");

    let provider_calls_before = ledger.provider_calls;
    assert!(!ledger.run_paid_turn(10, "fixture-model", 100, 10, 10.0));
    assert!(!ledger.execute_verification(
        10,
        "fixture-model",
        VerificationOutcome::Verified(Some((100, 10))),
        10.0
    ));
    assert_eq!(
        ledger.provider_calls, provider_calls_before,
        "zero further provider calls after the cap is reached"
    );
    assert_eq!(ledger.provider_calls, 1);
    assert_eq!(ledger.entries.len(), 2);
}

#[test]
fn negative_and_malformed_verdicts_are_metered_and_repeated_calls_count_once() {
    let mut ledger = RecordingLedger::default();
    for outcome in [
        VerificationOutcome::Rejected(Some((1900, 100))),
        VerificationOutcome::Malformed(Some((1900, 100))),
    ] {
        assert!(ledger.execute_verification(10, "fixture-model", outcome, 10.0));
    }
    let entries = ledger.verification_entries();
    assert_eq!(entries.len(), 2, "each response is metered once");
    assert_eq!(entries[0].total_tokens, Some(2000));
    assert_eq!(entries[1].total_tokens, Some(2000));
    approx(entries[0].estimated_cost, 0.02);
    approx(entries[1].estimated_cost, 0.02);
    approx(ledger.total_cost(), 0.04);
    assert_eq!(ledger.provider_calls, 2);

    // Repeated verification keeps counting each response once until the cap.
    let mut repeated = RecordingLedger::default();
    let mut allowed = 0;
    for _ in 0..8 {
        if repeated.execute_verification(
            10,
            "fixture-model",
            VerificationOutcome::Verified(Some((1900, 100))),
            10.0,
        ) {
            allowed += 1;
        }
    }
    assert_eq!(allowed, 5, "five 2,000-token calls at $10/1M reach 10 cents");
    assert_eq!(repeated.provider_calls, 5);
    assert_eq!(repeated.verification_entries().len(), 5);
    assert_eq!(
        repeated
            .verification_entries()
            .iter()
            .map(|entry| entry.total_tokens.unwrap_or(0))
            .sum::<u32>(),
        10_000
    );
}

#[test]
fn missing_usage_is_explicit_and_never_fabricates_cost() {
    let mut ledger = RecordingLedger::default();
    assert!(ledger.execute_verification(
        10,
        "fixture-model",
        VerificationOutcome::Verified(None),
        10.0
    ));
    let entries = ledger.verification_entries();
    assert_eq!(entries.len(), 1);
    let entry = entries[0];
    assert!(!entry.usage_known);
    assert_eq!(entry.total_tokens, None);
    assert_eq!(entry.input_tokens, None);
    assert_eq!(entry.output_tokens, None);
    approx(entry.estimated_cost, 0.0);
    let metadata = entry.metadata(&[("verdict", "verified")]);
    assert_eq!(metadata.get("usage_known").map(String::as_str), Some("false"));
    assert_eq!(metadata.get("usage_status").map(String::as_str), Some("unknown"));
    assert!(!metadata.contains_key("input_tokens"));
    assert!(!metadata.contains_key("output_tokens"));
    approx(ledger.total_cost(), 0.0);
    assert!(!ledger.decision(10).reached);
    assert!(ledger.run_paid_turn(10, "fixture-model", 100, 10, 10.0));
}

#[test]
fn provider_failure_records_unknown_usage_without_a_fabricated_charge() {
    let mut ledger = RecordingLedger::default();
    assert!(ledger.execute_verification(
        10,
        "fixture-model",
        VerificationOutcome::ProviderFailure,
        10.0
    ));
    assert_eq!(ledger.provider_calls, 1);
    let entries = ledger.verification_entries();
    assert_eq!(entries.len(), 1, "the failed model attempt is explicit");
    let entry = entries[0];
    assert!(!entry.success);
    assert!(!entry.usage_known);
    assert_eq!(entry.total_tokens, None);
    approx(entry.estimated_cost, 0.0);
    let metadata = entry.metadata(&[("outcome", "provider_failure")]);
    assert_eq!(
        metadata.get("outcome").map(String::as_str),
        Some("provider_failure")
    );
    assert_eq!(metadata.get("usage_known").map(String::as_str), Some("false"));
    approx(ledger.total_cost(), 0.0);
}

#[test]
fn disabled_limit_never_blocks_and_exhausted_budget_blocks_before_the_call() {
    let mut unlimited = RecordingLedger::default();
    unlimited.seed_cents(9.0);
    for _ in 0..10 {
        assert!(unlimited.run_paid_turn(0, "fixture-model", 10_000, 1_000, 10.0));
    }
    assert_eq!(unlimited.provider_calls, 10);
    assert!(unlimited.total_cost() > 1.0);
    assert!(!unlimited.decision(0).reached, "zero budget disables the cap");

    let mut exhausted = RecordingLedger::default();
    exhausted.seed_cents(10.0);
    assert!(exhausted.decision(10).reached);
    assert!(!exhausted.execute_verification(
        10,
        "fixture-model",
        VerificationOutcome::Verified(Some((1900, 100))),
        10.0
    ));
    assert!(!exhausted.run_paid_turn(10, "fixture-model", 100, 10, 10.0));
    assert_eq!(
        exhausted.provider_calls, 0,
        "an already exhausted ledger sends no provider request"
    );
    assert_eq!(exhausted.entries.len(), 1, "no verification entry is fabricated");
}

#[test]
fn production_loop_gates_verification_and_every_paid_request() {
    let response = read_repo("botserver/crates/botvibe/src/agent_loop/llm_response.rs");
    let run = read_repo("botserver/crates/botvibe/src/agent_loop/llm_run.rs");
    let request = read_repo("botserver/crates/botvibe/src/agent_loop/llm_request.rs");
    let nonstream = read_repo("botserver/crates/botvibe/src/agent_loop/llm_nonstream.rs");
    let plan = read_repo("botserver/crates/botvibe/src/agent_loop/llm_plan.rs");
    let loop_helpers = read_repo("botserver/crates/botvibe/src/agent_loop/run_loop.rs");
    let accounting = read_repo("botserver/crates/botvibe/src/agent_loop/llm_accounting.rs");
    let metering_source = read_repo("botserver/crates/botvibe/src/agent_loop/metering.rs");
    let llm_client = read_repo("botserver/crates/botvibe/src/llm_client.rs");

    contains(
        &response,
        "let usage = plain.usage;",
        "verification keeps provider usage before verdict handling",
    );
    contains(
        &response,
        "\"workspace_review\"",
        "verification records the workspace review purpose",
    );
    contains(
        &response,
        "\"provider_failure\"",
        "provider failure is recorded explicitly",
    );
    contains(
        &response,
        "\"malformed_response\"",
        "malformed response is explicit",
    );
    contains(
        &response,
        "if self.budget_exceeded(run).await",
        "plain provider call checks budget before sending",
    );
    let verify = response
        .find("pub(crate) async fn verify_latest")
        .unwrap_or_else(|| panic!("verify_latest missing"));
    let verify_source = &response[verify..];
    let usage_record = verify_source
        .find("self.record_llm_usage(")
        .unwrap_or_else(|| panic!("verification does not record usage"));
    let verdict_match = verify_source
        .find("Some(true) => Ok(())")
        .unwrap_or_else(|| panic!("verdict match missing"));
    assert!(
        usage_record < verdict_match,
        "usage is recorded once before negative/malformed verdicts return"
    );

    contains(
        &run,
        "if self.budget_exceeded(run).await",
        "run loop checks budget before paid steps and verification",
    );
    let verify_call = run
        .find("self.verify_latest")
        .unwrap_or_else(|| panic!("verify_latest call missing"));
    let pre_verify_source = &run[..verify_call];
    let pre_verify_budget = pre_verify_source
        .rfind("if self.budget_exceeded(run).await")
        .unwrap_or_else(|| panic!("no budget check before verification"));
    assert!(
        pre_verify_budget < verify_call,
        "budget is checked immediately before self-verification"
    );
    contains(
        &run,
        "self.record_llm_usage(",
        "main model response is metered with actual model",
    );
    contains(
        &run,
        "remaining agent steps after workspace review",
        "post-review budget stop reports unperformed remaining steps",
    );
    contains(
        &loop_helpers,
        "Unperformed check(s):",
        "budget stop names the checks that were not performed",
    );
    contains(
        &loop_helpers,
        "Produced files remain in the workspace",
        "budget stop preserves produced artifacts",
    );
    contains(
        &loop_helpers,
        "metering::budget_decision",
        "internal budget decision uses shared telemetry accounting",
    );

    contains(
        &request,
        "if self.budget_exceeded(run).await",
        "retry loop checks budget before each attempt",
    );
    contains(
        &request,
        "Err(LlmCallError::BudgetReached) => return Err(LlmCallError::BudgetReached)",
        "budget stop is not retried as a provider failure",
    );
    contains(
        &nonstream,
        "if self.budget_exceeded(request.run).await",
        "non-streaming fallback checks budget before sending",
    );
    contains(
        &plan,
        "chat_completion_with_usage",
        "planner meter uses provider usage helper",
    );
    contains(
        &plan,
        "if self.budget_exceeded(run).await",
        "planner checks budget before its paid request",
    );
    contains(
        &llm_client,
        "pub async fn chat_completion_with_usage",
        "planner completion helper preserves usage",
    );

    contains(
        &accounting,
        "metering::LLM_CHAT_TOOL_NAME.to_string()",
        "model events use the dedicated llm/chat telemetry name",
    );
    contains(&metering_source, "\"llm/chat\"", "llm/chat constant");
    contains(&metering_source, "\"usage_known\"", "explicit known/unknown marker");
    contains(&metering_source, "\"usage_status\"", "explicit unknown status");
    contains(&metering_source, "\"input_tokens\"", "input token metadata");
    contains(&metering_source, "\"output_tokens\"", "output token metadata");
    contains(&metering_source, "\"model\"", "actual model metadata");
}

#[test]
fn run_dock_and_project_history_reconcile_the_same_model_telemetry() {
    let telemetry = read_repo("botserver/crates/botvibe/src/telemetry/mod.rs");
    let snapshot = read_repo("botserver/crates/botvibe/src/api/run_snapshot.rs");
    let history = read_repo("botserver/crates/botvibe/src/projects_api/workspace_serve.rs");

    contains(
        &telemetry,
        "event.tool_name.as_deref() == Some(\"llm/chat\")",
        "model usage is excluded from executed workspace tool counts",
    );
    contains(
        &telemetry,
        "pub(crate) fn is_model_call_event",
        "model calls have their own telemetry predicate",
    );
    contains(
        &snapshot,
        "response.model_call_count = model_events.len();",
        "Run Dock model call count comes from model events",
    );
    contains(
        &snapshot,
        "response.token_usage = model_events",
        "Run Dock token usage sums model events",
    );
    contains(
        &history,
        "t.metadata->>'input_tokens'",
        "project history sums verification input tokens",
    );
    contains(
        &history,
        "t.metadata->>'output_tokens'",
        "project history sums verification output tokens",
    );
    contains(
        &history,
        "SUM(t.tokens_used)",
        "project history sums total model tokens",
    );
}
