//! Offline Rust botcheck regression for issue #4467:
//! empty briefs seed once without a second open-ended run; supplied briefs
//! continue from the starter; concrete entry/test/readiness checks are
//! recorded with explicit passed/failed/skipped/unavailable outcomes; unknown
//! or timed-out reviews never mark work verified; unchanged work stops; and a
//! deterministic provider fixture covers the required scenario matrix with
//! calls, elapsed work, final state, retained files and no publish action.

#![cfg(any(
    feature = "runner",
    feature = "site",
    feature = "tools",
    feature = "audit"
))]

use std::fs;
use std::path::PathBuf;

#[path = "../../../../../botserver/crates/botvibe/src/agent_loop/verification.rs"]
mod verification;
#[path = "../../../../../botserver/crates/botvibe/src/scaffold_decision.rs"]
mod scaffold_decision;
#[path = "../vibe/vibe_verification_support/mod.rs"]
mod support;

use scaffold_decision::{starter_decision, StarterDecision};
use support::{passing_checks, run_work_scenario, Reply, WorkScenario};
use verification::{
    evaluate_verification, last_verdict, review_action, CheckOutcome, ModelReviewOutcome,
    ReviewAction, VerificationCheck, MAX_VERIFY_FAILURES,
};

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read_repo(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(
        haystack.contains(needle),
        "missing {label}: expected to find {needle:?}"
    );
}

#[test]
fn verdict_table_marks_unknown_and_outage_responses_unverified() {
    let rows: [(&str, Option<bool>); 10] = [
        ("VERIFIED", Some(true)),
        ("FAILED", Some(false)),
        ("UNVERIFIED", None),
        ("NOT VERIFIED", None),
        ("FAILED. Result UNVERIFIED", None),
        ("failed", None),
        ("No verdict", None),
        ("", None),
        ("No tests ran, cannot mark VERIFIED", None),
        ("VERIFIED\nFAILED", None),
    ];
    for (reply, expected) in rows {
        assert_eq!(last_verdict(reply), expected, "reply: {reply:?}");
        let outcome = ModelReviewOutcome::from_verdict(last_verdict(reply));
        if expected == Some(true) {
            assert_eq!(outcome, ModelReviewOutcome::Verified);
        } else {
            assert_ne!(
                outcome.outcome(),
                CheckOutcome::Passed,
                "unknown or negative reply must not verify: {reply:?}"
            );
        }
    }
    for error in ["request timed out", "HTTP request failed", "status 503"] {
        assert_eq!(
            ModelReviewOutcome::from_error(error).outcome(),
            CheckOutcome::Unavailable,
            "provider error must never verify: {error}"
        );
    }
}

#[test]
fn verification_reports_all_check_states_and_prioritizes_executed_tests() {
    let entry = VerificationCheck::passed("entry", "Python entry 'app.py' is present.");
    let tests = VerificationCheck::failed("tests", "exit code 1");
    let readiness = VerificationCheck::passed("readiness", "HTTP 200");
    let failed = evaluate_verification(
        entry.clone(),
        true,
        Some(tests),
        readiness.clone(),
        ModelReviewOutcome::Verified,
    );
    assert_eq!(failed.badge(), "failed");
    assert!(!failed.verified());
    assert_eq!(
        failed.check("tests").map(|check| check.outcome),
        Some(CheckOutcome::Failed)
    );
    assert!(failed.failure_reason().contains("test command failed"));
    assert!(failed.failure_reason().contains("Last useful check:"));

    let unknown = evaluate_verification(
        entry.clone(),
        true,
        Some(VerificationCheck::unavailable("tests", "Declared test command 'npm test' was not executed.")),
        readiness.clone(),
        ModelReviewOutcome::Inconclusive,
    );
    assert_eq!(
        unknown.check("tests").map(|check| check.outcome),
        Some(CheckOutcome::Unavailable)
    );
    assert_eq!(unknown.badge(), "inconclusive");
    assert!(unknown.failure_reason().contains("test command could not be performed"));

    let skipped = evaluate_verification(
        entry.clone(),
        false,
        None,
        readiness.clone(),
        ModelReviewOutcome::Verified,
    );
    assert_eq!(
        skipped.check("tests").map(|check| check.outcome),
        Some(CheckOutcome::Skipped)
    );
    assert!(skipped.verified());

    let missing_vm = evaluate_verification(
        entry.clone(),
        false,
        None,
        VerificationCheck::unavailable("readiness", "The project VM instance is missing."),
        ModelReviewOutcome::Verified,
    );
    assert!(!missing_vm.verified());
    assert!(missing_vm.failure_reason().contains("runtime readiness could not be confirmed"));

    let timeout = evaluate_verification(
        entry,
        false,
        None,
        readiness,
        ModelReviewOutcome::Timeout,
    );
    assert!(!timeout.verified());
    assert!(timeout.failure_reason().contains("timed out"));
    assert_eq!(timeout.badge(), "inconclusive");

    assert_eq!(review_action(1, true), ReviewAction::StopUnchanged);
    assert_eq!(review_action(1, false), ReviewAction::Retry);
    assert_eq!(
        review_action(MAX_VERIFY_FAILURES, false),
        ReviewAction::StopLimit
    );
}

#[test]
fn fixture_matrix_covers_empty_normal_repeated_no_verdict_outage_and_missing_vm() {
    // Empty brief: built-in starter only, no provider call and no second
    // open-ended run, files retained, no publish.
    assert_eq!(starter_decision("apps", None), StarterDecision::Template);
    assert_eq!(
        starter_decision("apps", Some(" \n")),
        StarterDecision::Template
    );
    let empty = run_work_scenario(
        WorkScenario {
            name: "empty_brief",
            replies: Vec::new(),
            entry: VerificationCheck::passed("entry", "starter index.js"),
            test_declared: true,
            test: Some(VerificationCheck::skipped("tests", "test/run skipped")),
            readiness: VerificationCheck::skipped("readiness", "no VM requested"),
            changed_each_attempt: false,
        },
        &[
            ("package.json", r#"{"scripts":{"test":"node test.js"}}"#),
            ("index.js", "// node starter"),
            ("test.js", "// starter tests"),
        ],
    );
    assert_eq!(empty.ledger.total_calls(), 0, "blank brief must not call a provider");
    assert_eq!(empty.final_state, "created", "blank brief ends ready from the built-in starter");
    assert_eq!(empty.files.len(), 3);
    assert!(!empty.published);

    // Normal brief: scaffold provider shapes the starter once; the agent
    // continues without repeating seeded work; tests and readiness pass.
    assert_eq!(
        starter_decision("apps", Some("invoice app reading CSV")),
        StarterDecision::Llm
    );
    let (entry, test, readiness) = passing_checks();
    let normal = run_work_scenario(
        WorkScenario {
            name: "normal_brief",
            replies: vec![Reply::verified()],
            entry,
            test_declared: true,
            test,
            readiness,
            changed_each_attempt: false,
        },
        &[
            ("package.json", r#"{"scripts":{"test":"node test.js"}}"#),
            ("index.js", "// scaffolded starter"),
        ],
    );
    assert_eq!(normal.final_state, "completed");
    assert_eq!(normal.ledger.agent_calls, 1);
    assert_eq!(normal.ledger.verification_calls, 1);
    assert!(normal.ledger.total_tokens() > 0);
    assert!(normal.files.contains_key("index.js"));
    assert!(!normal.published);

    // Repeated negative verdicts with new work: bounded by
    // MAX_VERIFY_FAILURES and never verified.
    let (entry, test, readiness) = passing_checks();
    let repeated = run_work_scenario(
        WorkScenario {
            name: "repeated_negative",
            replies: vec![
                Reply::failed(),
                Reply::failed(),
                Reply::failed(),
                Reply::failed(),
            ],
            entry,
            test_declared: true,
            test,
            readiness,
            changed_each_attempt: true,
        },
        &[("index.js", "// starter")],
    );
    assert_eq!(repeated.final_state, "failed");
    assert_eq!(
        repeated.ledger.verification_calls,
        MAX_VERIFY_FAILURES as usize,
        "repeated negative verdicts must stop at the limit"
    );
    assert_eq!(repeated.reports.len(), MAX_VERIFY_FAILURES as usize);
    assert!(!repeated.reports.iter().any(|report| report.verified()));
    assert!(repeated.error.contains("explicit FAILED verdict"));
    assert!(repeated.files.contains_key("index.js"));
    assert!(!repeated.published);

    // No verdict: ambiguous prose is inconclusive and never a verified badge.
    let (entry, test, readiness) = passing_checks();
    let no_verdict = run_work_scenario(
        WorkScenario {
            name: "no_verdict",
            replies: vec![Reply::no_verdict(), Reply::no_verdict()],
            entry,
            test_declared: true,
            test,
            readiness,
            changed_each_attempt: true,
        },
        &[("index.js", "// starter")],
    );
    assert_eq!(no_verdict.final_state, "failed");
    assert_eq!(no_verdict.ledger.verification_calls, 2);
    assert!(!no_verdict.reports.iter().any(|report| report.verified()));
    assert!(no_verdict.error.contains("explicit verdict"));
    assert!(no_verdict.files.contains_key("index.js"));
    assert!(!no_verdict.published);

    // Provider outage: failure is metered, bounded, and preserves artifacts.
    let (entry, test, readiness) = passing_checks();
    let outage = run_work_scenario(
        WorkScenario {
            name: "provider_outage",
            replies: vec![Reply::outage(), Reply::outage()],
            entry,
            test_declared: true,
            test,
            readiness,
            changed_each_attempt: true,
        },
        &[("index.js", "// starter")],
    );
    assert_eq!(outage.final_state, "failed");
    assert_eq!(outage.ledger.verification_calls, 2);
    assert_eq!(outage.ledger.failures, 2);
    assert!(!outage.reports.iter().any(|report| report.verified()));
    assert!(outage.error.contains("timed out"));
    assert!(outage.files.contains_key("index.js"));
    assert!(!outage.published);

    // Missing VM: readiness is unavailable, so a VERIFIED model reply cannot
    // turn the run into verified; unchanged work stops after one review.
    let (entry, test, _) = passing_checks();
    let missing_vm = run_work_scenario(
        WorkScenario {
            name: "missing_vm",
            replies: vec![Reply::verified(), Reply::verified()],
            entry,
            test_declared: true,
            test,
            readiness: VerificationCheck::unavailable(
                "readiness",
                "The project VM instance is missing or unavailable.",
            ),
            changed_each_attempt: false,
        },
        &[("index.js", "// starter")],
    );
    assert_eq!(missing_vm.final_state, "failed");
    assert_eq!(missing_vm.ledger.verification_calls, 1);
    assert_eq!(missing_vm.ledger.agent_calls, 2, "one unchanged retry stopped without another review");
    assert!(!missing_vm.reports.iter().any(|report| report.verified()));
    assert!(missing_vm.error.contains("runtime readiness could not be confirmed"));
    assert!(missing_vm.error.contains("missing"));
    assert!(missing_vm.files.contains_key("index.js"));
    assert!(!missing_vm.published);

    // Unchanged workspace after a failed review stops repeating work.
    let (entry, test, readiness) = passing_checks();
    let unchanged = run_work_scenario(
        WorkScenario {
            name: "unchanged_work",
            replies: vec![Reply::failed(), Reply::failed()],
            entry,
            test_declared: true,
            test,
            readiness,
            changed_each_attempt: false,
        },
        &[("index.js", "// starter")],
    );
    assert_eq!(unchanged.ledger.verification_calls, 1);
    assert_eq!(unchanged.final_state, "failed");
    assert!(!unchanged.published);

    // Compare with the live #4467 sample (failed after 353s / 219330 tokens)
    // and #4456 (263s / 16 calls): deterministic fixtures stay small/bounded.
    assert!(normal.elapsed_ms < 353_000 && normal.ledger.total_tokens() < 219_330);
    assert!(repeated.ledger.total_calls() <= 4 && repeated.elapsed_ms < 263_000);
}

#[test]
fn production_wires_checks_surfaces_scaffold_guard_and_locales() {
    let llm_response = read_repo("botserver/crates/botvibe/src/agent_loop/llm_response.rs");
    let llm_run = read_repo("botserver/crates/botvibe/src/agent_loop/llm_run.rs");
    let checks = read_repo("botserver/crates/botvibe/src/agent_loop/verification_checks.rs");
    let run_loop = read_repo("botserver/crates/botvibe/src/agent_loop/run_loop.rs");
    let scaffold = read_repo("botserver/crates/botvibe/src/scaffold.rs");
    let wizard = read_repo("botui/ui/suite/vibe/vibe-new-project.js");
    let tools_api = read_repo("botserver/crates/botvibe/src/api/tools.rs");
    let snapshot = read_repo("botserver/crates/botvibe/src/api/run_snapshot.rs");
    let render = read_repo("botui/ui/suite/vibe/run/02_render.js");
    let polling = read_repo("botui/ui/suite/vibe/run/03_polling.js");
    let properties = read_repo("botui/ui/suite/vibe/agents/03_project_info.js");

    for needle in [
        "collect_verification_evidence",
        "finalize_report",
        "ModelReviewOutcome::from_error",
        "report.failure_reason()",
        "(\"verification\", \"true\")",
    ] {
        contains(&llm_response, needle, "verification wiring");
    }
    contains(&llm_run, "workspace_verification_fingerprint", "fingerprint before review");
    contains(&llm_run, "Workspace unchanged since the previous review", "unchanged work stop");
    contains(&llm_run, "Stopped after {verify_failures} verification failures.", "bounded repeated failures");
    for needle in [
        "Declared test command",
        "test/run",
        "resolve_web_entry_with_config",
        "run_config_for_project",
        "project_run_port_for_name",
        "vm.project_name.as_str()",
        "probe_host_preview",
        "The project VM instance is missing",
        "harness::list_rel",
    ] {
        contains(&checks, needle, "concrete check evidence");
    }
    let projects = read_repo("botserver/crates/botvibe/src/projects_api/projects.rs");
    contains(
        &projects,
        "pub(crate) fn project_run_port_for_name(name: &str) -> u16",
        "single raw-name port derivation shared by Run and verification",
    );
    assert!(
        !checks.contains("preview_port_for_name("),
        "verification must not hash the slugged workspace key for readiness"
    );
    contains(&run_loop, "Produced files remain in the workspace", "artifacts retained on failure");

    contains(&scaffold, "starter_decision(project_type, description)", "blank brief uses starter decision");
    contains(&scaffold, "ScaffoldSource::Template", "template starter recorded");
    contains(&wizard, "var intent = payload.description;", "wizard intent from brief only");
    contains(&wizard, "if (intent && source.id === \"internal\"", "blank brief does not start a second run");
    contains(&wizard, "Keep working parts and implement only what remains.", "supplied brief continues from starter");

    for needle in ["last_useful_check", "truncate_chars"] {
        contains(&tools_api, needle, "API exposes last useful check");
        contains(&snapshot, needle, "telemetry reconciliation exposes last useful check");
    }
    contains(&render, "vibe-run-last-check", "Run Dock renders last check label");
    contains(&render, "state.run.last_useful_check", "Run Dock renders last useful check");
    contains(&polling, "vibe-run-failed-chat", "Chat renders failure reason");
    contains(&polling, "data.last_useful_check", "Chat renders last useful check");
    contains(&properties, "String(r.error)", "Properties renders full bounded reason");
    assert!(!properties.contains("String(r.error).substring(0, 90)"), "Properties must not truncate the actionable reason to 90 chars");

    for locale in LOCALES {
        let catalog = read_repo(&format!("botlib/locales/{locale}/suite-vibe.ftl"));
        for key in ["vibe-run-last-check", "vibe-run-failed-chat"] {
            let marker = format!("\n{key} = ");
            assert_eq!(
                catalog.matches(marker.as_str()).count(),
                1,
                "locale {locale} must define {key} exactly once"
            );
        }
        let failed = catalog
            .lines()
            .find(|line| line.starts_with("vibe-run-failed-chat = "))
            .unwrap_or("");
        assert!(failed.contains("{ $reason }"), "locale {locale} reason placeholder");
    }
}
