//! Explicit submit policy for the XRM autopilot.
//!
//! The loop fills forms; it never submits them. A submission is a human action:
//! the visible Browser tab shows the filled page, the reviewer checks consent and
//! presses submit, and only then may the run be recorded as `submitted`.
//!
//! [`AUTO_SUBMIT`] is the single decision point for autonomous submissions. It is
//! permanently [`SubmitMode::Never`]; enabling it would require a product/legal
//! decision, not a task flag. [`submit_decision`] answers whether an explicit,
//! human-confirmed submission is allowed for a concrete run.

use serde::{Deserialize, Serialize};

/// Autonomous submission is disabled. Callers must not add a bypass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubmitMode {
    /// The autopilot fills only; a person submits in the Browser tab.
    Never,
    /// Submission is possible after an explicit confirmation.
    Confirmed,
}

/// The product decision: no automatic submits, ever.
pub const AUTO_SUBMIT: SubmitMode = SubmitMode::Never;

/// Result of the policy check for one fill run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmitDecision {
    pub allowed: bool,
    pub requires_confirmation: bool,
    pub mode: String,
    pub reasons: Vec<String>,
}

/// True while the autopilot may never submit on its own.
pub fn auto_submit_disabled() -> bool {
    AUTO_SUBMIT == SubmitMode::Never
}

/// True only when autonomous submission is enabled. It is never true today;
/// the API reports this value so a client cannot assume an implicit policy.
pub fn auto_submit_enabled() -> bool {
    AUTO_SUBMIT == SubmitMode::Confirmed
}

impl SubmitDecision {
    /// Short, user-facing reason when the submission is refused.
    pub fn summary(&self) -> String {
        if self.reasons.is_empty() {
            return String::new();
        }
        self.reasons.join("; ")
    }
}

/// Allow submission only for a clean `handoff` run and still require an explicit
/// human confirmation. Missing facts, a human gate (CAPTCHA/login/payment) or a
/// run that is already blocked/submitted can never be submitted by the executor.
pub fn submit_decision(
    status: &str,
    missing_facts: &[String],
    requires_human: bool,
) -> SubmitDecision {
    let mut reasons = Vec::new();
    if !missing_facts.is_empty() {
        reasons.push(format!("missing facts: {}", missing_facts.join(", ")));
    }
    if requires_human {
        reasons.push("the page requires a human check".to_string());
    }
    if status != "handoff" {
        reasons.push(format!("run status is {status}"));
    }
    SubmitDecision {
        allowed: reasons.is_empty(),
        requires_confirmation: true,
        mode: "confirmed".to_string(),
        reasons,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_submission_is_disabled() {
        assert_eq!(AUTO_SUBMIT, SubmitMode::Never);
        assert!(auto_submit_disabled());
        assert!(!auto_submit_enabled());
    }

    #[test]
    fn a_clean_handoff_still_requires_confirmation() {
        let decision = submit_decision("handoff", &[], false);
        assert!(decision.allowed);
        assert!(decision.requires_confirmation);
        assert_eq!(decision.mode, "confirmed");
        assert!(decision.reasons.is_empty());
    }

    #[test]
    fn missing_facts_block_submission() {
        let decision = submit_decision(
            "blocked",
            &["missing required fact: tax_id".to_string()],
            false,
        );
        assert!(!decision.allowed);
        assert!(decision.summary().contains("tax_id"));
        assert!(decision.requires_confirmation);
    }

    #[test]
    fn human_gates_and_non_handoff_runs_block_submission() {
        let captcha = submit_decision("handoff", &[], true);
        assert!(!captcha.allowed);
        assert!(captcha.summary().contains("human"));
        let submitted = submit_decision("submitted", &[], false);
        assert!(!submitted.allowed);
        assert!(submitted.summary().contains("submitted"));
    }
}
