//! Self-verification evidence and verdicts for the Vibe agent loop (#4467).
//!
//! This module is intentionally free of crate dependencies so the botcheck
//! provider fixture can exercise the exact decision rules. Concrete checks
//! (entry, declared test command, runtime readiness) take priority over a
//! model prose claim; an unavailable/timeout/unknown review can never mark a
//! run as verified.

pub(crate) const MAX_VERIFY_FAILURES: u32 = 2;

pub(crate) const MAX_DETAIL_CHARS: usize = 240;

pub(crate) const MAX_REASON_CHARS: usize = 700;

#[cfg(target_os = "windows")]
pub(crate) fn path_requires_repair(path: &str) -> bool {
    matches!(
        path.trim(),
        "" | "." | "./" | ".\\" | "/" | "\\" | "..." | "…"
    )
}

/// Outcome of one tool-call step in the agent loop. `Executed` = the tool
/// ran (regardless of outcome); `Skipped` = the tool was rejected
/// pre-execution (validation) and the loop keeps going.
pub(crate) enum ToolStep {
    Executed,
    Skipped,
}

/// Failure of one self-verification attempt. A budget stop is not a negative
/// review verdict and must terminate the run instead of feeding a correction
/// back to another paid model turn. A reason is a bounded, safe diagnostic.
pub(crate) enum VerifyFailure {
    BudgetReached,
    Reason(String),
}

/// Outcome of one verification check. Every criterion names one of these so
/// the user can distinguish a skipped check from a check that could not run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CheckOutcome {
    Passed,
    Failed,
    Skipped,
    Unavailable,
}

impl CheckOutcome {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
            Self::Unavailable => "unavailable",
        }
    }

    pub(crate) fn is_blocking(self) -> bool {
        matches!(self, Self::Failed | Self::Unavailable)
    }
}

/// One bounded, user-safe verification check with concrete evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VerificationCheck {
    pub(crate) name: &'static str,
    pub(crate) outcome: CheckOutcome,
    pub(crate) detail: String,
}

impl VerificationCheck {
    pub(crate) fn new(
        name: &'static str,
        outcome: CheckOutcome,
        detail: impl AsRef<str>,
    ) -> Self {
        Self {
            name,
            outcome,
            detail: sanitize_detail(detail.as_ref()),
        }
    }

    pub(crate) fn passed(name: &'static str, detail: impl AsRef<str>) -> Self {
        Self::new(name, CheckOutcome::Passed, detail)
    }

    pub(crate) fn failed(name: &'static str, detail: impl AsRef<str>) -> Self {
        Self::new(name, CheckOutcome::Failed, detail)
    }

    pub(crate) fn skipped(name: &'static str, detail: impl AsRef<str>) -> Self {
        Self::new(name, CheckOutcome::Skipped, detail)
    }

    pub(crate) fn unavailable(name: &'static str, detail: impl AsRef<str>) -> Self {
        Self::new(name, CheckOutcome::Unavailable, detail)
    }
}

/// Well-defined model review outcomes. Unknown prose, timeouts, provider
/// outages and malformed replies are all distinct from a verified change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModelReviewOutcome {
    Verified,
    Rejected,
    Inconclusive,
    Timeout,
    ProviderError,
    Malformed,
}

impl ModelReviewOutcome {
    pub(crate) fn from_verdict(verdict: Option<bool>) -> Self {
        match verdict {
            Some(true) => Self::Verified,
            Some(false) => Self::Rejected,
            None => Self::Inconclusive,
        }
    }

    pub(crate) fn from_error(error: &str) -> Self {
        let lower = error.to_ascii_lowercase();
        if lower.contains("timed out") || lower.contains("timeout") || lower.contains("time limit") {
            Self::Timeout
        } else {
            Self::ProviderError
        }
    }

    pub(crate) fn outcome(self) -> CheckOutcome {
        match self {
            Self::Verified => CheckOutcome::Passed,
            Self::Rejected => CheckOutcome::Failed,
            Self::Inconclusive | Self::Timeout | Self::ProviderError | Self::Malformed => {
                CheckOutcome::Unavailable
            }
        }
    }

    pub(crate) fn detail(self) -> &'static str {
        match self {
            Self::Verified => "model review returned an explicit VERIFIED verdict",
            Self::Rejected => "model review returned an explicit FAILED verdict",
            Self::Inconclusive => "model review did not return an explicit verdict",
            Self::Timeout => "model review timed out before returning a verdict",
            Self::ProviderError => "model review provider request failed",
            Self::Malformed => "model review returned a malformed response",
        }
    }

    pub(crate) fn verdict_label(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Rejected => "rejected",
            Self::Inconclusive => "inconclusive",
            Self::Timeout => "timeout",
            Self::ProviderError => "provider_failure",
            Self::Malformed => "malformed_response",
        }
    }
}

/// Parses a self-verification reply into a verdict. Only a reply that is
/// exactly `VERIFIED` or `FAILED` after trimming counts; substring matches
/// such as `UNVERIFIED`, `NOT VERIFIED` or `FAILED. Result UNVERIFIED` stay
/// ambiguous and therefore never verify a test badge.
pub(crate) fn last_verdict(response: &str) -> Option<bool> {
    match response.trim() {
        "VERIFIED" => Some(true),
        "FAILED" => Some(false),
        _ => None,
    }
}

fn sanitize_detail(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.chars().count() <= MAX_DETAIL_CHARS {
        return trimmed.to_string();
    }
    let prefix: String = trimmed.chars().take(MAX_DETAIL_CHARS - 3).collect();
    format!("{}...", prefix.trim_end())
}

fn truncate_reason(text: &str) -> String {
    if text.chars().count() <= MAX_REASON_CHARS {
        return text.to_string();
    }
    let prefix: String = text.chars().take(MAX_REASON_CHARS - 3).collect();
    format!("{}...", prefix.trim_end())
}

/// Bounded verification report containing every check's explicit outcome.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct VerificationReport {
    pub(crate) checks: Vec<VerificationCheck>,
}

impl VerificationReport {
    pub(crate) fn new() -> Self {
        Self { checks: Vec::new() }
    }

    pub(crate) fn push(&mut self, check: VerificationCheck) -> &mut Self {
        self.checks.push(check);
        self
    }

    pub(crate) fn check(&self, name: &str) -> Option<&VerificationCheck> {
        self.checks.iter().find(|check| check.name == name)
    }

    /// Verified only when the entry check did not fail and no check failed or
    /// could not be performed. A run without a project workspace records the
    /// entry check as `Skipped`; real project runs record Passed/Failed.
    /// Unknown/timeout model reviews are `Unavailable`, so they never produce
    /// a verified badge.
    pub(crate) fn verified(&self) -> bool {
        let Some(entry) = self.check("entry") else {
            return false;
        };
        if !matches!(entry.outcome, CheckOutcome::Passed | CheckOutcome::Skipped) {
            return false;
        }
        if self.checks.iter().any(|check| check.outcome.is_blocking()) {
            return false;
        }
        matches!(
            self.check("tests").map(|check| check.outcome),
            Some(CheckOutcome::Passed | CheckOutcome::Skipped)
        ) && matches!(
            self.check("readiness").map(|check| check.outcome),
            Some(CheckOutcome::Passed | CheckOutcome::Skipped)
        ) && matches!(
            self.check("model_review").map(|check| check.outcome),
            Some(CheckOutcome::Passed)
        )
    }

    #[cfg(test)]
    pub(crate) fn badge(&self) -> &'static str {
        if self.verified() {
            "verified"
        } else if self
            .checks
            .iter()
            .any(|check| check.outcome == CheckOutcome::Failed)
        {
            "failed"
        } else {
            "inconclusive"
        }
    }

    pub(crate) fn last_useful_check(&self) -> Option<String> {
        let concrete = self
            .checks
            .iter()
            .rev()
            .find(|check| {
                check.name != "model_review"
                    && check.outcome != CheckOutcome::Skipped
                    && !check.detail.is_empty()
            })
            .or_else(|| {
                self.checks
                    .iter()
                    .rev()
                    .find(|check| !check.detail.is_empty())
            })?;
        Some(truncate_reason(&format!(
            "{}: {} ({})",
            concrete.name,
            concrete.outcome.as_str(),
            concrete.detail
        )))
    }

    pub(crate) fn summary(&self) -> String {
        self.checks
            .iter()
            .map(|check| {
                if check.detail.is_empty() {
                    format!("{}: {}", check.name, check.outcome.as_str())
                } else {
                    format!(
                        "{}: {} ({})",
                        check.name,
                        check.outcome.as_str(),
                        check.detail
                    )
                }
            })
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// Bounded, user-safe failure reason. Concrete executed checks win over a
    /// prose model claim: tests and runtime readiness are reported before the
    /// entry and model review.
    pub(crate) fn failure_reason(&self) -> String {
        let priority = ["tests", "readiness", "entry", "model_review"];
        let blocking = priority
            .iter()
            .find_map(|name| {
                self.check(name)
                    .filter(|check| check.outcome.is_blocking())
                    .map(|check| (*name, check))
            })
            .or_else(|| {
                self.checks
                    .iter()
                    .find(|check| check.outcome.is_blocking())
                    .map(|check| (check.name, check))
            });
        let mut reason = match blocking {
            Some((name, check)) => match (name, check.outcome) {
                ("tests", CheckOutcome::Failed) => format!(
                    "Verification failed: the project test command failed ({})",
                    check.detail
                ),
                ("tests", CheckOutcome::Unavailable) => format!(
                    "Verification incomplete: the test command could not be performed ({})",
                    check.detail
                ),
                ("readiness", CheckOutcome::Failed) => format!(
                    "Verification failed: project runtime readiness failed ({})",
                    check.detail
                ),
                ("readiness", CheckOutcome::Unavailable) => format!(
                    "Verification incomplete: project runtime readiness could not be confirmed ({})",
                    check.detail
                ),
                ("entry", CheckOutcome::Failed) => format!(
                    "Verification failed: the project entry check failed ({})",
                    check.detail
                ),
                ("entry", CheckOutcome::Unavailable) => format!(
                    "Verification incomplete: the project entry check could not be performed ({})",
                    check.detail
                ),
                ("model_review", _) => format!(
                    "Verification could not confirm the latest change: {}",
                    check.detail
                ),
                _ => format!(
                    "Verification incomplete: {} ({})",
                    check.name, check.detail
                ),
            },
            None if self.verified() => String::new(),
            None => "Verification incomplete: no confirming evidence was recorded.".to_string(),
        };
        if reason.is_empty() {
            return reason;
        }
        reason.push_str(". Checks: ");
        reason.push_str(&self.summary());
        if let Some(last) = self.last_useful_check() {
            reason.push_str(". Last useful check: ");
            reason.push_str(&last);
        }
        truncate_reason(&reason)
    }
}

/// Build a report from concrete entry/test/readiness evidence plus the model
/// review outcome. Tests and readiness outcomes are never overwritten by the
/// model's prose verdict.
pub(crate) fn evaluate_verification(
    entry: VerificationCheck,
    test_declared: bool,
    test: Option<VerificationCheck>,
    readiness: VerificationCheck,
    model: ModelReviewOutcome,
) -> VerificationReport {
    let mut report = VerificationReport::new();
    report.push(entry);
    match test {
        Some(check) => {
            report.push(check);
        }
        None if test_declared => {
            report.push(VerificationCheck::unavailable(
                "tests",
                "The declared test command was not executed.",
            ));
        }
        None => {
            report.push(VerificationCheck::skipped(
                "tests",
                "No test command is declared in the workspace.",
            ));
        }
    }
    report.push(readiness);
    report.push(VerificationCheck::new(
        "model_review",
        model.outcome(),
        model.detail(),
    ));
    report
}

/// What the loop should do after one failed review. Repeating a review on an
/// unchanged workspace is stopped immediately; repeated negative verdicts with
/// new work are bounded by `MAX_VERIFY_FAILURES`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReviewAction {
    Retry,
    StopLimit,
    StopUnchanged,
}

pub(crate) fn review_action(failures: u32, unchanged_work: bool) -> ReviewAction {
    if unchanged_work {
        ReviewAction::StopUnchanged
    } else if failures >= MAX_VERIFY_FAILURES {
        ReviewAction::StopLimit
    } else {
        ReviewAction::Retry
    }
}
