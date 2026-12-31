//! #4467 verification verdict and evidence tests.

use super::verification::{evaluate_verification, CheckOutcome, VerificationCheck};
use super::*;

#[test]
fn unknown_and_outage_verdicts_never_verify() {
    for reply in [
        "UNVERIFIED",
        "NOT VERIFIED",
        "FAILED. Result UNVERIFIED",
        "failed",
        "No verdict",
        "No explicit verdict here",
    ] {
        assert_eq!(AgentLoop::last_verdict(reply), None, "ambiguous reply: {reply}");
        assert_eq!(
            ModelReviewOutcome::from_verdict(AgentLoop::last_verdict(reply)).outcome(),
            CheckOutcome::Unavailable,
            "unknown verdict must stay unverified: {reply}"
        );
    }
    assert_eq!(
        ModelReviewOutcome::from_error("request timed out").outcome(),
        CheckOutcome::Unavailable
    );
    assert_eq!(
        ModelReviewOutcome::from_error("LLM returned status 503").outcome(),
        CheckOutcome::Unavailable
    );
}

#[test]
fn provider_outage_and_unknown_reviews_block_verification_with_positive_checks() {
    for model in [
        ModelReviewOutcome::Rejected,
        ModelReviewOutcome::Inconclusive,
        ModelReviewOutcome::Timeout,
        ModelReviewOutcome::ProviderError,
        ModelReviewOutcome::Malformed,
    ] {
        let report = evaluate_verification(
            VerificationCheck::passed("entry", "entry is present"),
            false,
            None,
            VerificationCheck::passed("readiness", "preview answered HTTP 200"),
            model,
        );
        assert!(!report.verified(), "model outcome {model:?} cannot pass");
        assert_eq!(
            report.check("model_review").map(|check| check.outcome),
            Some(model.outcome()),
            "model outcome {model:?} must remain visible in the report"
        );
        assert!(!report.failure_reason().is_empty());
    }
}

#[test]
fn verification_prioritizes_executed_checks_over_model_prose() {
    let entry = VerificationCheck::passed("entry", "Node entry 'index.js' is present.");
    let readiness = VerificationCheck::passed("readiness", "preview answered HTTP 200");
    let failed_tests = VerificationCheck::failed("tests", "exit code 1");
    let report = evaluate_verification(
        entry.clone(),
        true,
        Some(failed_tests),
        readiness.clone(),
        ModelReviewOutcome::Verified,
    );
    assert!(!report.verified(), "failed tests must override VERIFIED prose");
    assert_eq!(report.badge(), "failed");
    let reason = report.failure_reason();
    assert!(reason.contains("project test command failed"), "{reason}");
    assert!(reason.contains("exit code 1"), "{reason}");
    assert!(reason.contains("Last useful check:"), "{reason}");
    assert!(reason.chars().count() <= 700, "reason must be bounded: {}", reason.len());

    let unknown = evaluate_verification(
        entry.clone(),
        false,
        None,
        readiness.clone(),
        ModelReviewOutcome::Inconclusive,
    );
    assert!(!unknown.verified());
    assert_eq!(unknown.badge(), "inconclusive");
    assert!(unknown.failure_reason().contains("explicit verdict"));

    let timeout = evaluate_verification(
        entry.clone(),
        false,
        None,
        readiness.clone(),
        ModelReviewOutcome::Timeout,
    );
    assert!(!timeout.verified());
    assert!(timeout.failure_reason().contains("timed out"));

    let missing_vm = evaluate_verification(
        entry,
        false,
        None,
        VerificationCheck::unavailable("readiness", "The project VM instance is missing."),
        ModelReviewOutcome::Verified,
    );
    assert!(!missing_vm.verified());
    assert!(missing_vm.failure_reason().contains("runtime readiness"));

    assert_eq!(review_action(1, true), ReviewAction::StopUnchanged);
    assert_eq!(review_action(1, false), ReviewAction::Retry);
    assert_eq!(review_action(2, false), ReviewAction::StopLimit);
    assert_eq!(
        VerificationCheck::failed("tests", "line one\nline two").detail,
        "line one line two"
    );
}

#[test]
fn repeated_provider_sequence_uses_production_review_and_snapshot_decisions() {
    use super::verification::{review_action, ModelReviewOutcome, ReviewAction};

    // These are the outcomes produced by the provider parser/error mapper.
    // Keep this sequence deterministic and pass each through the same report
    // and retry decisions used by the agent loop.
    let sequence = [
        ModelReviewOutcome::Rejected,
        ModelReviewOutcome::Timeout,
        ModelReviewOutcome::ProviderError,
    ];
    assert_eq!(
        ModelReviewOutcome::from_error("request timed out"),
        ModelReviewOutcome::Timeout
    );
    assert_eq!(
        ModelReviewOutcome::from_error("LLM returned status 503"),
        ModelReviewOutcome::ProviderError
    );

    for (index, model) in sequence.into_iter().enumerate() {
        let report = evaluate_verification(
            VerificationCheck::passed("entry", "index.js is present"),
            false,
            None,
            VerificationCheck::unavailable(
                "readiness",
                "The project VM instance is missing or unavailable.",
            ),
            model,
        );
        assert!(!report.verified(), "provider result {model:?} cannot verify");
        assert_eq!(
            report.check("model_review").map(|check| check.outcome),
            Some(model.outcome())
        );
        assert_eq!(
            report.check("readiness").map(|check| check.outcome),
            Some(CheckOutcome::Unavailable)
        );
        assert!(report.failure_reason().contains("runtime readiness"));

        let failures = (index + 1) as u32;
        let action = review_action(failures, false);
        assert_eq!(
            action,
            if failures >= super::verification::MAX_VERIFY_FAILURES {
                ReviewAction::StopLimit
            } else {
                ReviewAction::Retry
            },
            "provider sequence step {index}"
        );
        // The agent loop compares workspace fingerprints before another
        // review. A repeated snapshot is stopped even before the failure cap.
        assert_eq!(review_action(failures, true), ReviewAction::StopUnchanged);
    }
}

#[tokio::test]
async fn repeated_identical_writes_do_not_buy_another_failed_review() {
    use super::model_fixture::{run_fixture_with_review, tool_call_response};
    use crate::api::test_support::{TestState, TestWorkspace};
    use crate::harness::{ensure_workspace, read_rel_file, WORKSPACE_ENV_LOCK};
    let _guard = WORKSPACE_ENV_LOCK.lock().await;
    let _workspace = TestWorkspace::new();
    for (project, verdict) in [
        ("review-rejected", Some("FAILED")),
        ("review-unclear", Some("No verdict")),
        ("review-unavailable", None),
    ] {
        ensure_workspace(project).expect("fixture workspace");
        let page = "<title>Review</title><h1>Keep this page</h1>";
        let write = tool_call_response(
            "file/write",
            serde_json::json!({"path": "index.html", "content": page}),
        );
        let out = run_fixture_with_review(
            project,
            "Create index.html with the heading Keep this page",
            vec![write; 4],
            None,
            std::sync::Arc::new(TestState::new()),
            verdict,
        ).await;
        assert_eq!(out.run.state, VibeRunState::Failed, "{project}");
        let reason = out.run.error.as_deref().unwrap_or_default();
        assert!(reason.contains("Workspace unchanged"), "{project}: {reason}");
        assert_eq!(out.counts.main_calls, 2);
        assert_eq!(out.counts.verify_calls, 1);
        assert_eq!(out.counts.pending_main_responses, 2);
        assert!(out.elapsed_ms < 30_000);
        assert!(out.run.tool_calls.iter().all(|call| call.tool_name == "file/write"));
        assert_eq!(read_rel_file(project, "index.html", 1024).unwrap(), page.as_bytes());
        let events = out.telemetry.get_events_for_run(out.run.run_id, 100).await;
        assert_eq!(events.iter().filter(|event| {
            event.metadata.get("purpose").map(String::as_str) == Some("workspace_review")
        }).count(), 1);
    }
}

#[tokio::test]
async fn a_changed_file_after_rejection_gets_a_fresh_review() {
    use super::model_fixture::{run_fixture_with_review, tool_call_response};
    use crate::api::test_support::{TestState, TestWorkspace};
    use crate::harness::{ensure_workspace, read_rel_file, WORKSPACE_ENV_LOCK};
    let _guard = WORKSPACE_ENV_LOCK.lock().await;
    let _workspace = TestWorkspace::new();
    let project = "review-changed";
    ensure_workspace(project).expect("fixture workspace");
    let writes = ["<h1>Draft</h1>", "<h1>Revised</h1>"].map(|page| {
        tool_call_response("file/write", serde_json::json!({"path":"index.html","content":page}))
    });
    let out = run_fixture_with_review(
        project, "Create index.html with a revised heading", writes.to_vec(),
        None, std::sync::Arc::new(TestState::new()), Some("FAILED"),
    ).await;
    assert_eq!(out.counts.verify_calls, 2);
    assert_eq!(out.run.state, VibeRunState::Failed);
    assert_eq!(read_rel_file(project, "index.html", 1024).unwrap(), b"<h1>Revised</h1>");
}
