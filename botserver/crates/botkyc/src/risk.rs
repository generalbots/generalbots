//! Deterministic risk score for a customer's KYC pack.
//!
//! The compliance review needs a number it can explain: the reviewer sees the
//! score *and* the reasons behind it, and the same inputs always produce the
//! same score. There is no model call here — the inputs are the facts already
//! stored for the customer (identity profile, documents, case status), so the
//! score can be recomputed and audited after the fact.
//!
//! Weights are additive and bounded: `0..=100`, higher is riskier.

/// Facts the score is computed from. `None` means the field is absent.
#[derive(Debug, Clone, Copy, Default)]
pub struct RiskInput<'a> {
    /// Legal name recorded on the identity profile.
    pub legal_name: Option<&'a str>,
    /// Tax id recorded on the identity profile.
    pub tax_id: Option<&'a str>,
    /// Risk score already stored by a previous assessment (0..=100).
    pub stored_score: Option<i32>,
    /// Documents attached to the customer's profile.
    pub document_count: usize,
    /// Documents still awaiting verification.
    pub pending_documents: usize,
    /// Status of the newest KYC case, as stored (`pending`, `under_review`, …).
    pub case_status: Option<&'a str>,
    /// A previous case of this customer ended rejected.
    pub previously_rejected: bool,
}

/// Score, band and the reason codes that produced it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RiskAssessment {
    /// 0 (no concern) to 100 (highest concern).
    pub score: i32,
    /// `low`, `medium` or `high`.
    pub level: &'static str,
    /// Stable reason codes, translated by the UI.
    pub reasons: Vec<String>,
}

/// Reason codes emitted by [`assess`].
pub const REASON_MISSING_LEGAL_NAME: &str = "missing_legal_name";
pub const REASON_MISSING_TAX_ID: &str = "missing_tax_id";
pub const REASON_NO_DOCUMENTS: &str = "no_documents";
pub const REASON_PENDING_DOCUMENTS: &str = "documents_pending_verification";
pub const REASON_UNDER_REVIEW: &str = "case_under_review";
pub const REASON_PREVIOUSLY_REJECTED: &str = "previous_rejection";
pub const REASON_STORED_SCORE: &str = "stored_risk_score";

/// Baseline points added for every customer, even a complete one.
const BASELINE: i32 = 10;

fn blank(value: Option<&str>) -> bool {
    value.map(|v| v.trim().is_empty()).unwrap_or(true)
}

/// Band for a 0..=100 score.
pub fn level_for(score: i32) -> &'static str {
    if score >= 70 {
        "high"
    } else if score >= 40 {
        "medium"
    } else {
        "low"
    }
}

/// Computes the risk assessment for one customer.
pub fn assess(input: &RiskInput<'_>) -> RiskAssessment {
    let mut score = BASELINE;
    let mut reasons = Vec::new();

    if blank(input.legal_name) {
        score += 30;
        reasons.push(REASON_MISSING_LEGAL_NAME.to_string());
    }
    if blank(input.tax_id) {
        score += 20;
        reasons.push(REASON_MISSING_TAX_ID.to_string());
    }
    if input.document_count == 0 {
        score += 20;
        reasons.push(REASON_NO_DOCUMENTS.to_string());
    } else if input.pending_documents > 0 {
        score += 10;
        reasons.push(REASON_PENDING_DOCUMENTS.to_string());
    }
    if input.case_status == Some("under_review") {
        score += 5;
        reasons.push(REASON_UNDER_REVIEW.to_string());
    }
    if input.previously_rejected {
        score += 15;
        reasons.push(REASON_PREVIOUSLY_REJECTED.to_string());
    }

    // A stored assessment may be stricter (a human set it), never looser than
    // the facts already prove.
    if let Some(stored) = input.stored_score {
        if stored > score {
            score = stored;
            reasons.push(REASON_STORED_SCORE.to_string());
        }
    }

    let score = score.clamp(0, 100);
    RiskAssessment {
        score,
        level: level_for(score),
        reasons,
    }
}

#[cfg(test)]
#[path = "risk_tests.rs"]
mod risk_tests;
