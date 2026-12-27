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
