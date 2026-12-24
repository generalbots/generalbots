//! Format-neutral verification report and visible check statuses.

use crate::error::CoreError;

/// Status of one verification or evidence check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Passed,
    Failed,
    Unverified,
}

impl CheckStatus {
    /// Stable label used in reports.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Unverified => "unverified",
        }
    }
}

/// One named verification check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationCheck {
    pub name: String,
    pub required: bool,
    pub status: CheckStatus,
    pub detail: String,
}

/// Caller-supplied evidence (for example an optional visual comparison).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceItem {
    pub name: String,
    pub required: bool,
    pub status: CheckStatus,
    pub detail: String,
}

/// Format-neutral result of verifying candidate bytes before storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationReport {
    pub checks: Vec<VerificationCheck>,
    pub optional_unverified: Vec<String>,
    passed: bool,
}

impl VerificationReport {
    /// Builds a report and derives the overall pass/fail decision.
    #[must_use]
    pub fn new(checks: Vec<VerificationCheck>, optional_unverified: Vec<String>) -> Self {
        let passed = checks
            .iter()
            .all(|check| !check.required || check.status == CheckStatus::Passed);
        Self {
            checks,
            optional_unverified,
            passed,
        }
    }

    /// True only when every required check passed.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.passed
    }

    /// First required check that did not pass.
    #[must_use]
    pub fn first_failure(&self) -> Option<&VerificationCheck> {
        self.checks
            .iter()
            .find(|check| check.required && check.status != CheckStatus::Passed)
    }

    /// Denies storage unless every required check passed.
    pub fn require_verified(&self) -> Result<(), CoreError> {
        if self.passed {
            Ok(())
        } else {
            Err(CoreError::Verification(
                "candidate verification has a failed or missing required check",
            ))
        }
    }
}
