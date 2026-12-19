//! Deterministic provider/tool fixture for issue #4467. It uses the
//! production verification decision rules from `agent_loop/verification.rs`.

use crate::verification::{
    evaluate_verification, last_verdict, review_action, ModelReviewOutcome, ReviewAction,
    VerificationCheck, VerificationReport,
};
use std::collections::BTreeMap;

pub(crate) struct Reply {
    pub(crate) content: Option<&'static str>,
    pub(crate) error: Option<&'static str>,
}

impl Reply {
    pub(crate) fn verified() -> Self {
        Self { content: Some("VERIFIED"), error: None }
    }
    pub(crate) fn failed() -> Self {
        Self { content: Some("FAILED"), error: None }
    }
    pub(crate) fn no_verdict() -> Self {
        Self { content: Some("No explicit verdict here"), error: None }
    }
    pub(crate) fn outage() -> Self {
        Self { content: None, error: Some("HTTP request failed: timed out") }
    }
    pub(crate) fn malformed() -> Self {
        Self { content: None, error: Some("malformed completion payload") }
    }
}

#[derive(Default)]
pub(crate) struct UsageLedger {
    pub(crate) entries: Vec<(String, u32, u32)>,
    pub(crate) failures: usize,
    pub(crate) agent_calls: usize,
    pub(crate) verification_calls: usize,
    pub(crate) elapsed_ms: u64,
}

impl UsageLedger {
    pub(crate) fn total_calls(&self) -> usize {
        self.agent_calls + self.verification_calls
    }
    pub(crate) fn total_tokens(&self) -> u32 {
        self.entries.iter().map(|(_, input, output)| input + output).sum()
    }
}

pub(crate) struct WorkScenario {
    pub(crate) name: &'static str,
    pub(crate) replies: Vec<Reply>,
    pub(crate) entry: VerificationCheck,
    pub(crate) test_declared: bool,
    pub(crate) test: Option<VerificationCheck>,
    pub(crate) readiness: VerificationCheck,
    pub(crate) changed_each_attempt: bool,
}

pub(crate) struct ScenarioOutcome {
    pub(crate) name: &'static str,
    pub(crate) ledger: UsageLedger,
    pub(crate) reports: Vec<VerificationReport>,
    pub(crate) final_state: &'static str,
    pub(crate) error: String,
    pub(crate) files: BTreeMap<String, String>,
    pub(crate) published: bool,
    pub(crate) elapsed_ms: u64,
}

pub(crate) fn run_work_scenario(
    mut scenario: WorkScenario,
    initial_files: &[(&str, &str)],
) -> ScenarioOutcome {
    let mut ledger = UsageLedger::default();
    let mut files: BTreeMap<String, String> = initial_files
        .iter()
        .map(|(path, body)| ((*path).to_string(), (*body).to_string()))
        .collect();
    let mut reports = Vec::new();
    let mut failures = 0u32;
    let mut final_state = if scenario.replies.is_empty() {
        "created"
    } else {
        "failed"
    };
    let mut last_error = String::new();
    let mut last_fingerprint: Option<String> = None;

    for (attempt, reply) in scenario.replies.iter().enumerate() {
        // Agent turn: one model call plus a mutating file write. Repeated
        // attempts write a different file when changed_each_attempt is true.
        ledger.agent_calls += 1;
        ledger.elapsed_ms += 120;
        let write_path = if scenario.changed_each_attempt {
            format!("src/file-{attempt}.js")
        } else {
            "index.js".to_string()
        };
        let write_body = if scenario.changed_each_attempt {
            format!("// attempt {attempt}\n")
        } else {
            "// unchanged\n".to_string()
        };
        files.insert(write_path.clone(), write_body.clone());
        let fingerprint = format!("write:{write_path}:{write_body}");
        if failures > 0 && last_fingerprint.as_deref() == Some(fingerprint.as_str()) {
            last_error = format!(
                "{last_error} Workspace unchanged since the previous review; stopped repeating the same work."
            );
            break;
        }
        last_fingerprint = Some(fingerprint);

        // Verification provider call and usage accounting.
        ledger.verification_calls += 1;
        ledger.elapsed_ms += 80;
        let model = match (reply.content, reply.error) {
            (Some(content), _) => ModelReviewOutcome::from_verdict(last_verdict(content)),
            (None, Some(error)) if error.contains("timed out") => {
                ModelReviewOutcome::from_error(error)
            }
            (None, Some(_)) => ModelReviewOutcome::Malformed,
            (None, None) => ModelReviewOutcome::Inconclusive,
        };
        match model {
            ModelReviewOutcome::Verified
            | ModelReviewOutcome::Rejected
            | ModelReviewOutcome::Inconclusive => {
                ledger.entries.push((
                    model.verdict_label().to_string(),
                    1_900,
                    100,
                ));
            }
            ModelReviewOutcome::Timeout
            | ModelReviewOutcome::ProviderError
            | ModelReviewOutcome::Malformed => {
                ledger.failures += 1;
            }
        }
        let report = evaluate_verification(
            scenario.entry.clone(),
            scenario.test_declared,
            scenario.test.clone(),
            scenario.readiness.clone(),
            model,
        );
        if report.verified() {
            final_state = "completed";
            reports.push(report);
            break;
        }
        last_error = report.failure_reason();
        reports.push(report);
        failures += 1;
        let action = review_action(failures, !scenario.changed_each_attempt);
        match action {
            ReviewAction::Retry => {}
            ReviewAction::StopLimit => break,
            ReviewAction::StopUnchanged => {
                // Still report one agent retry attempt that repeats the same
                // write before stopping without another review call.
                ledger.agent_calls += 1;
                ledger.elapsed_ms += 120;
                break;
            }
        }
    }
    let elapsed_ms = ledger.elapsed_ms;
    ScenarioOutcome {
        name: scenario.name,
        ledger,
        reports,
        final_state,
        error: last_error,
        files,
        published: false,
        elapsed_ms,
    }
}

pub(crate) fn passing_checks() -> (
    VerificationCheck,
    Option<VerificationCheck>,
    VerificationCheck,
) {
    (
        VerificationCheck::passed("entry", "Node entry 'index.js' is present."),
        Some(VerificationCheck::passed(
            "tests",
            "test/run completed with passed=true.",
        )),
        VerificationCheck::passed("readiness", "preview answered HTTP 200."),
    )
}
