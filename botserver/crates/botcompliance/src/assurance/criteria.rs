//! Risk acceptance criteria shared by the register and the Statement of
//! Applicability (SoA).
//!
//! ISO/IEC 27001:2022 clause 6.1.2 requires the organization to define
//! consistent risk criteria *before* it evaluates risks, and clause 6.1.3
//! requires an explicit treatment decision. This module is that definition:
//!
//! * **Likelihood** and **impact** are both scored 1–5 with the published
//!   descriptors below. A score is not a feeling; it maps to one descriptor.
//! * The product of the two scores falls into one of four bands
//!   (low/medium/high/critical) with fixed thresholds.
//! * Acceptance is a *decision with an authority*, not a default. The band
//!   dictates the minimum accepting role and how long the acceptance may run
//!   before review.
//!
//! Keeping the criteria in code means the exported register, the generated SoA
//! and the tests all use one table. An assessor can read this file, compare it
//! with the customer's approved criteria and see exactly which rule produced a
//! band or an acceptance rejection.
//!
//! The module records no personal names and no customer data: authorities are
//! roles, and the register only carries a restricted evidence reference.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::assurance::risk_register::TreatmentStrategy;

/// Lowest score accepted on either scale.
pub const MIN_SCORE: u8 = 1;
/// Highest score accepted on either scale.
pub const MAX_SCORE: u8 = 5;

/// One published point on the likelihood or impact scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScaleCriterion {
    pub score: u8,
    pub label: &'static str,
    pub description: &'static str,
}

/// Likelihood descriptors. The frequencies are deliberate defaults for a
/// software-as-a-service estate; a customer may adopt stricter numbers, but the
/// ordering 1 = rare … 5 = almost certain must stay.
pub const LIKELIHOOD_SCALE: [ScaleCriterion; 5] = [
    ScaleCriterion {
        score: 1,
        label: "rare",
        description:
            "No credible path in the next five years; would need several independent failures.",
    },
    ScaleCriterion {
        score: 2,
        label: "unlikely",
        description: "Credible once in two to five years, or only for a motivated insider.",
    },
    ScaleCriterion {
        score: 3,
        label: "possible",
        description: "Credible about once a year, or whenever a known weakness is left unpatched.",
    },
    ScaleCriterion {
        score: 4,
        label: "likely",
        description: "Credible several times a year; the preconditions already exist.",
    },
    ScaleCriterion {
        score: 5,
        label: "almost certain",
        description: "Expected monthly or continuously, or already observed in the current period.",
    },
];

/// Impact descriptors. The worst credible business consequence decides the
/// score; optimism about detection or recovery does not lower it.
pub const IMPACT_SCALE: [ScaleCriterion; 5] = [
    ScaleCriterion {
        score: 1,
        label: "negligible",
        description: "Internal annoyance; no customer, contractual or regulatory effect.",
    },
    ScaleCriterion {
        score: 2,
        label: "minor",
        description: "Limited internal disruption; a workaround exists; no reportable event.",
    },
    ScaleCriterion {
        score: 3,
        label: "moderate",
        description: "Service degraded for some customers, or a contractual obligation missed but recoverable.",
    },
    ScaleCriterion {
        score: 4,
        label: "major",
        description: "Service unavailable for many customers, material financial loss, or a reportable personal-data event.",
    },
    ScaleCriterion {
        score: 5,
        label: "severe",
        description: "Loss of a regulated dataset, prolonged outage, or viability/legal consequences for the organization.",
    },
];

/// Fixed risk bands. Thresholds match [`crate::assurance::risk_register`], so a
/// `RiskRecord` and a `RiskTreatment` never disagree about the band.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskBand {
    Low,
    Medium,
    High,
    Critical,
}

impl RiskBand {
    /// Band for a 1–25 product. Values outside the domain are clamped so an
    /// invalid stored row still renders a band instead of panicking.
    pub fn from_score(score: u8) -> Self {
        match score {
            0..=4 => Self::Low,
            5..=9 => Self::Medium,
            10..=16 => Self::High,
            _ => Self::Critical,
        }
    }

    pub fn from_scores(likelihood: u8, impact: u8) -> Self {
        Self::from_score(risk_score(likelihood, impact))
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }

    /// Maximum days an acceptance of this band may stay unreviewed.
    pub fn max_review_days(self) -> u32 {
        match self {
            Self::Low => 365,
            Self::Medium => 180,
            Self::High => 90,
            Self::Critical => 30,
        }
    }

    /// Minimum role allowed to accept a residual risk in this band.
    pub fn required_authority(self) -> AcceptanceAuthority {
        match self {
            Self::Low => AcceptanceAuthority::RiskOwner,
            Self::Medium => AcceptanceAuthority::DomainLead,
            Self::High => AcceptanceAuthority::Ciso,
            Self::Critical => AcceptanceAuthority::Executive,
        }
    }

    /// Default treatment option for the band. High and critical risks are
    /// treated unless an explicit, time-bound acceptance exists.
    pub fn default_treatment(self) -> TreatmentStrategy {
        TreatmentStrategy::Mitigate
    }
}

/// Accepting roles in ascending order. `Ord` encodes escalation: a CISO may
/// accept anything a risk owner may accept, and an executive anything at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcceptanceAuthority {
    RiskOwner,
    DomainLead,
    Ciso,
    Executive,
}

impl AcceptanceAuthority {
    /// Normalize the labels found in private records. Returns `None` for an
    /// unrecognised authority instead of silently granting the lowest role.
    pub fn from_key(value: &str) -> Option<Self> {
        let key = value.trim().to_ascii_lowercase();
        let key = key.replace(['-', ' '], "_");
        match key.as_str() {
            "risk_owner" | "owner" | "accountable_owner" | "process_owner" => Some(Self::RiskOwner),
            "domain_lead"
            | "business_owner"
            | "department_lead"
            | "data_owner"
            | "head_of_data"
            | "head_of_operations"
            | "head_of_engineering" => Some(Self::DomainLead),
            "ciso" | "security_lead" | "dpo" | "compliance_manager" => Some(Self::Ciso),
            "executive" | "executive_management" | "management" | "board" => Some(Self::Executive),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::RiskOwner => "risk_owner",
            Self::DomainLead => "domain_lead",
            Self::Ciso => "ciso",
            Self::Executive => "executive",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::RiskOwner => "risk owner",
            Self::DomainLead => "domain lead",
            Self::Ciso => "CISO / DPO",
            Self::Executive => "executive management",
        }
    }
}

/// One row of the published band table, suitable for a CSV or dashboard.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BandRule {
    pub band: RiskBand,
    pub min_score: u8,
    pub max_score: u8,
    pub required_authority: AcceptanceAuthority,
    pub max_review_days: u32,
    pub default_treatment: TreatmentStrategy,
}

/// The four band rules in ascending severity.
pub fn band_rules() -> [BandRule; 4] {
    [
        BandRule {
            band: RiskBand::Low,
            min_score: 1,
            max_score: 4,
            required_authority: AcceptanceAuthority::RiskOwner,
            max_review_days: 365,
            default_treatment: TreatmentStrategy::Mitigate,
        },
        BandRule {
            band: RiskBand::Medium,
            min_score: 5,
            max_score: 9,
            required_authority: AcceptanceAuthority::DomainLead,
            max_review_days: 180,
            default_treatment: TreatmentStrategy::Mitigate,
        },
        BandRule {
            band: RiskBand::High,
            min_score: 10,
            max_score: 16,
            required_authority: AcceptanceAuthority::Ciso,
            max_review_days: 90,
            default_treatment: TreatmentStrategy::Mitigate,
        },
        BandRule {
            band: RiskBand::Critical,
            min_score: 17,
            max_score: 25,
            required_authority: AcceptanceAuthority::Executive,
            max_review_days: 30,
            default_treatment: TreatmentStrategy::Mitigate,
        },
    ]
}

/// A criterion violation. `field` is stable for machine processing; `message`
/// is written for the assessor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceptanceDefect {
    pub field: String,
    pub message: String,
}

impl AcceptanceDefect {
    pub fn new(field: &str, message: &str) -> Self {
        Self {
            field: field.to_string(),
            message: message.to_string(),
        }
    }
}

pub fn likelihood_criterion(score: u8) -> Option<&'static ScaleCriterion> {
    LIKELIHOOD_SCALE.iter().find(|item| item.score == score)
}

pub fn impact_criterion(score: u8) -> Option<&'static ScaleCriterion> {
    IMPACT_SCALE.iter().find(|item| item.score == score)
}

/// Product of the two scores, clamped to the published 1–25 domain.
pub fn risk_score(likelihood: u8, impact: u8) -> u8 {
    likelihood.clamp(MIN_SCORE, MAX_SCORE) * impact.clamp(MIN_SCORE, MAX_SCORE)
}

/// Check that the scores exist on the published scales and that a claimed
/// residual risk does not exceed the inherent risk it is meant to reduce.
pub fn check_scores(
    likelihood: u8,
    impact: u8,
    residual: Option<(u8, u8)>,
) -> Vec<AcceptanceDefect> {
    let mut defects = Vec::new();
    if likelihood_criterion(likelihood).is_none() {
        defects.push(AcceptanceDefect::new(
            "likelihood_score",
            "likelihood must be one of the published 1–5 criteria",
        ));
    }
    if impact_criterion(impact).is_none() {
        defects.push(AcceptanceDefect::new(
            "impact_score",
            "impact must be one of the published 1–5 criteria",
        ));
    }
    if let Some((residual_likelihood, residual_impact)) = residual {
        if likelihood_criterion(residual_likelihood).is_none() {
            defects.push(AcceptanceDefect::new(
                "residual_likelihood_score",
                "residual likelihood must be one of the published 1–5 criteria",
            ));
        }
        if impact_criterion(residual_impact).is_none() {
            defects.push(AcceptanceDefect::new(
                "residual_impact_score",
                "residual impact must be one of the published 1–5 criteria",
            ));
        }
        let inherent = risk_score(likelihood, impact);
        let reduced = risk_score(residual_likelihood, residual_impact);
        if reduced > inherent {
            defects.push(AcceptanceDefect::new(
                "residual_risk_score",
                "residual risk must never exceed the inherent risk",
            ));
        }
    }
    defects
}

/// Validate an acceptance decision against the published criteria.
///
/// A missing rationale, authority or review date is a defect here; the trace
/// layer turns the same gap into an evidence request instead of a pass.
pub fn check_acceptance(
    band: RiskBand,
    authority: Option<AcceptanceAuthority>,
    review_date: Option<NaiveDate>,
    as_of: NaiveDate,
    rationale: Option<&str>,
) -> Vec<AcceptanceDefect> {
    let mut defects = Vec::new();
    if !has_text(rationale) {
        defects.push(AcceptanceDefect::new(
            "description",
            "an accepted risk must record the acceptance rationale",
        ));
    }
    match authority {
        Some(provided) => {
            let required = band.required_authority();
            if provided < required {
                defects.push(AcceptanceDefect::new(
                    "accepting_authority",
                    &format!(
                        "a {} risk requires acceptance by {} (recorded: {})",
                        band.as_str(),
                        required.label(),
                        provided.label()
                    ),
                ));
            }
        }
        None => defects.push(AcceptanceDefect::new(
            "accepting_authority",
            &format!(
                "a {} risk requires acceptance by {}",
                band.as_str(),
                band.required_authority().label()
            ),
        )),
    }
    match review_date {
        Some(date) => {
            if date <= as_of {
                defects.push(AcceptanceDefect::new(
                    "next_review",
                    "the acceptance review date must be in the future",
                ));
            } else {
                let days = (date - as_of).num_days();
                if days > i64::from(band.max_review_days()) {
                    defects.push(AcceptanceDefect::new(
                        "next_review",
                        &format!(
                            "a {} acceptance may run at most {} days before review (recorded: {days})",
                            band.as_str(),
                            band.max_review_days()
                        ),
                    ));
                }
            }
        }
        None => defects.push(AcceptanceDefect::new(
            "next_review",
            "an accepted risk must record when the acceptance is reviewed",
        )),
    }
    defects
}

fn has_text(value: Option<&str>) -> bool {
    value.map(str::trim).is_some_and(|text| !text.is_empty())
}

#[cfg(test)]
#[path = "criteria_tests.rs"]
mod tests;
