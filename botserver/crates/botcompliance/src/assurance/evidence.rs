//! Control evidence maturity.
//!
//! ISO 27001 auditors ask three different questions about the same control:
//!
//! * **Documented** — is the control defined in an approved policy, procedure
//!   or standard?
//! * **Tested** — has somebody independently checked that the definition works
//!   (audit, test report, penetration test, sample review)?
//! * **Operating** — is there current evidence that the control actually runs
//!   in production (logs, monitoring, tickets, backups, access reviews)?
//!
//! A control with a policy but no test is *documented*, not *operating*. This
//! module keeps the three dimensions separate and also exposes an overall
//! `stage` for dashboards. The stage is the highest tier with evidence; the
//! `complete` flag is only true when all three tiers are present.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Evidence family inferred from the evidence type label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    Documented,
    Tested,
    Operating,
    /// Approved evidence whose type does not match a known family; a human
    /// must classify it before the control can claim the corresponding tier.
    Unknown,
}

/// Highest assurance tier reached by a control.
///
/// Ordering is intentional: `None < Documented < Tested < Operating`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssuranceStage {
    None,
    Documented,
    Tested,
    Operating,
}

impl AssuranceStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Documented => "documented",
            Self::Tested => "tested",
            Self::Operating => "operating",
        }
    }
}

impl Default for AssuranceStage {
    fn default() -> Self {
        Self::None
    }
}

/// One evidence row, reduced to the fields the classifier needs. The HTTP
/// layer maps `compliance_control_evidence` rows into this value.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceItem {
    pub evidence_type: String,
    pub status: String,
    pub approved_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

impl EvidenceItem {
    pub fn is_approved(&self) -> bool {
        self.status.eq_ignore_ascii_case("approved")
    }

    /// Approval time when present, otherwise collection time. An unapproved
    /// item never reaches this method in the classifier.
    pub fn effective_at(&self) -> DateTime<Utc> {
        self.approved_at.unwrap_or(self.created_at)
    }
}

impl EvidenceKind {
    /// Classify a free-form evidence type. The database historically stored
    /// labels such as `artifact`, `policy`, `test_report` and `audit_log`, so
    /// matching is token based rather than an exact enum.
    pub fn from_type(evidence_type: &str) -> Self {
        let key = normalize(evidence_type);
        if key.is_empty() {
            return Self::Unknown;
        }

        // Operating records whose token also means "test" when used alone.
        if matches!(
            key.as_str(),
            "audit_log" | "access_log" | "event_log" | "system_log" | "monitoring_log"
        ) {
            return Self::Operating;
        }

        let tokens: Vec<&str> = key.split('_').filter(|token| !token.is_empty()).collect();
        let has = |set: &[&str]| tokens.iter().any(|token| set.contains(token));

        if has(&[
            "policy",
            "policies",
            "procedure",
            "procedures",
            "standard",
            "standards",
            "guideline",
            "guidelines",
            "plan",
            "plans",
            "charter",
            "manual",
            "manuals",
            "specification",
            "specifications",
            "architecture",
            "design",
            "register",
            "matrix",
            "document",
            "documents",
            "documentation",
            "description",
            "statement",
        ]) {
            return Self::Documented;
        }

        if has(&[
            "test",
            "tests",
            "tested",
            "testing",
            "audit",
            "audits",
            "assessment",
            "assessments",
            "review",
            "reviews",
            "scan",
            "scans",
            "pentest",
            "penetration",
            "exercise",
            "exercises",
            "drill",
            "drills",
            "inspection",
            "inspections",
            "verification",
            "verifications",
            "sample",
            "samples",
        ]) {
            return Self::Tested;
        }

        if has(&[
            "log",
            "logs",
            "monitoring",
            "monitor",
            "alert",
            "alerts",
            "ticket",
            "tickets",
            "incident",
            "incidents",
            "record",
            "records",
            "backup",
            "backups",
            "restore",
            "restores",
            "runbook",
            "runbooks",
            "metric",
            "metrics",
            "dashboard",
            "screenshot",
            "screenshots",
            "production",
            "operating",
            "operation",
            "operations",
            "training",
        ]) {
            return Self::Operating;
        }

        Self::Unknown
    }
}

/// Validity windows used to decide whether test and operating evidence are
/// still current. Defaults follow a common ISO 27001 surveillance cadence:
/// tests are refreshed annually, operating evidence quarterly.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AssurancePolicy {
    pub test_valid_days: i64,
    pub operating_valid_days: i64,
}

impl Default for AssurancePolicy {
    fn default() -> Self {
        Self {
            test_valid_days: 365,
            operating_valid_days: 90,
        }
    }
}

/// Evidence state of a single control.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlAssurance {
    pub documented: bool,
    pub tested: bool,
    pub operating: bool,
    /// True only when documented, tested and operating are all present.
    pub complete: bool,
    pub stage: AssuranceStage,
    pub documented_count: usize,
    pub tested_count: usize,
    pub operating_count: usize,
    pub pending_count: usize,
    pub expired_count: usize,
    pub unclassified_count: usize,
    pub last_evidence_at: Option<DateTime<Utc>>,
    pub gaps: Vec<String>,
}

/// Classify the approved evidence attached to one control at `as_of`.
pub fn classify_control(
    items: &[EvidenceItem],
    as_of: DateTime<Utc>,
    policy: &AssurancePolicy,
) -> ControlAssurance {
    let mut documented_count = 0usize;
    let mut tested_count = 0usize;
    let mut operating_count = 0usize;
    let mut pending_count = 0usize;
    let mut expired_count = 0usize;
    let mut unclassified_count = 0usize;
    let mut last_evidence_at: Option<DateTime<Utc>> = None;

    for item in items {
        if !item.is_approved() {
            pending_count += 1;
            continue;
        }

        let at = item.effective_at();
        if last_evidence_at.map_or(true, |last| at > last) {
            last_evidence_at = Some(at);
        }
        let age_days = as_of.signed_duration_since(at).num_days().max(0);

        match EvidenceKind::from_type(&item.evidence_type) {
            EvidenceKind::Documented => documented_count += 1,
            EvidenceKind::Tested => {
                if age_days <= policy.test_valid_days {
                    tested_count += 1;
                } else {
                    expired_count += 1;
                }
            }
            EvidenceKind::Operating => {
                if age_days <= policy.operating_valid_days {
                    operating_count += 1;
                } else {
                    expired_count += 1;
                }
            }
            EvidenceKind::Unknown => unclassified_count += 1,
        }
    }

    let documented = documented_count > 0;
    let tested = tested_count > 0;
    let operating = operating_count > 0;
    let stage = if operating {
        AssuranceStage::Operating
    } else if tested {
        AssuranceStage::Tested
    } else if documented {
        AssuranceStage::Documented
    } else {
        AssuranceStage::None
    };

    let mut gaps = Vec::new();
    if !documented {
        gaps.push("No approved policy or procedure evidence (documented)".to_string());
    }
    if !tested {
        gaps.push("No current test or audit evidence (tested)".to_string());
    }
    if !operating {
        gaps.push("No current operating evidence (operating)".to_string());
    }
    if unclassified_count > 0 {
        gaps.push(format!(
            "{unclassified_count} approved evidence item(s) have an unrecognised type"
        ));
    }
    if expired_count > 0 {
        gaps.push(format!(
            "{expired_count} approved evidence item(s) are outside the validity window"
        ));
    }

    ControlAssurance {
        documented,
        tested,
        operating,
        complete: documented && tested && operating,
        stage,
        documented_count,
        tested_count,
        operating_count,
        pending_count,
        expired_count,
        unclassified_count,
        last_evidence_at,
        gaps,
    }
}

fn normalize(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut previous_underscore = false;
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            previous_underscore = false;
        } else if !previous_underscore && !out.is_empty() {
            out.push('_');
            previous_underscore = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

#[cfg(test)]
#[path = "evidence_tests.rs"]
mod tests;
