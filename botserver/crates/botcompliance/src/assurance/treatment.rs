//! Treatment decisions that connect a risk-register row to the controls, the
//! policy and the operating procedure that actually treat it.
//!
//! The stored row ([`RiskRecord`]) answers *what is the risk*. An ISO 27001
//! assessment also has to answer *what did we decide, who accepted it, what
//! did we change, when will it be done, and what is left*. This module holds
//! that decision next to the row with `#[serde(flatten)]`, so the portable
//! export stays one record per risk and a database row can still be converted
//! without losing data.
//!
//! Every field is a role, an opaque reference or a plain decision:
//!
//! * `asset_or_process` — what the risk lives in, never a customer identifier.
//! * `business_consequence` — the consequence the board would recognize.
//! * `action` and the row's `due_date` — the treatment and its deadline.
//! * `residual_*` — the score after the selected controls, never above the
//!   inherent score.
//! * `accepting_authority` and `next_review` — the acceptance decision, with a
//!   role token (never a person's name) and its review deadline.
//! * `evidence_reference` — an `evidence://restricted/…` pointer; the artifact
//!   itself stays in the private evidence store.
//! * `control_links` — for each selected Annex A or organization-specific
//!   control: the policy, the operating procedure and the current evidence.
//!
//! A field that is absent is not an automatic pass. [`RiskTreatment::missing_records`]
//! lists it and [`crate::assurance::trace`] turns the list into evidence
//! requests for the next assessment interview.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::assurance::criteria::{self, AcceptanceAuthority, AcceptanceDefect, RiskBand};
use crate::assurance::risk_register::{
    RiskLifecycle, RiskRecord, RiskRegisterDefect, TreatmentStrategy,
};

/// Link from a treatment decision to one selected control.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlLink {
    pub control_id: String,
    /// Approved policy that defines the control, for example `SECURITY.md`.
    #[serde(default)]
    pub policy: Option<String>,
    /// Operating procedure that makes the control run, for example a runbook.
    #[serde(default)]
    pub procedure: Option<String>,
    /// `evidence://restricted/…` reference to the current evidence.
    #[serde(default)]
    pub evidence_reference: Option<String>,
    /// True when the control is organization-specific rather than Annex A.
    #[serde(default)]
    pub organization_specific: bool,
}

/// A register row plus its treatment decision.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskTreatment {
    #[serde(flatten)]
    pub risk: RiskRecord,
    /// Business domain sampled for assurance coverage, for example
    /// `software_delivery`, `data_handling` or `operations`.
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub asset_or_process: Option<String>,
    #[serde(default)]
    pub business_consequence: Option<String>,
    /// Treatment action taken or planned. The deadline is `risk.due_date`.
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub residual_likelihood_score: Option<u8>,
    #[serde(default)]
    pub residual_impact_score: Option<u8>,
    /// Role token from [`AcceptanceAuthority`], never a person's name.
    #[serde(default)]
    pub accepting_authority: Option<String>,
    /// When the acceptance or treatment decision is reviewed.
    #[serde(default)]
    pub next_review: Option<NaiveDate>,
    /// `evidence://restricted/…` pointer for the treatment as a whole.
    #[serde(default)]
    pub evidence_reference: Option<String>,
    #[serde(default)]
    pub control_links: Vec<ControlLink>,
}

impl RiskTreatment {
    pub fn band(&self) -> RiskBand {
        RiskBand::from_scores(self.risk.likelihood_score, self.risk.impact_score)
    }

    pub fn residual_score(&self) -> Option<u8> {
        match (self.residual_likelihood_score, self.residual_impact_score) {
            (Some(likelihood), Some(impact)) => Some(criteria::risk_score(likelihood, impact)),
            _ => None,
        }
    }

    pub fn residual_band(&self) -> Option<RiskBand> {
        self.residual_score().map(RiskBand::from_score)
    }

    pub fn authority(&self) -> Option<AcceptanceAuthority> {
        self.accepting_authority
            .as_deref()
            .and_then(AcceptanceAuthority::from_key)
    }

    /// The acceptance path is active for an `accept` treatment or an accepted
    /// lifecycle. Both are honoured so a row created by the UI cannot skip the
    /// authority check by leaving the treatment at its default.
    pub fn is_acceptance(&self) -> bool {
        self.risk.treatment == TreatmentStrategy::Accept
            || self.risk.lifecycle == RiskLifecycle::Accepted
    }

    pub fn control_link(&self, control_id: &str) -> Option<&ControlLink> {
        let wanted = normalize_control(control_id);
        self.control_links
            .iter()
            .find(|link| normalize_control(&link.control_id) == wanted)
    }

    /// Structural defects: values that are present but invalid. Missing
    /// records are reported separately so they become evidence requests.
    pub fn validate(&self, as_of: NaiveDate) -> Vec<TreatmentDefect> {
        let mut defects: Vec<TreatmentDefect> = self
            .risk
            .validate()
            .into_iter()
            .map(|defect| TreatmentDefect::from_register(&self.risk.id, defect))
            .collect();

        let residual = match (self.residual_likelihood_score, self.residual_impact_score) {
            (Some(likelihood), Some(impact)) => Some((likelihood, impact)),
            _ => None,
        };
        for defect in
            criteria::check_scores(self.risk.likelihood_score, self.risk.impact_score, residual)
        {
            defects.push(TreatmentDefect::from_acceptance(&self.risk.id, defect));
        }

        if self.residual_likelihood_score.is_some() != self.residual_impact_score.is_some() {
            defects.push(TreatmentDefect::new(
                &self.risk.id,
                "residual_risk_score",
                "residual likelihood and impact must be recorded together",
            ));
        }

        if self.is_acceptance() {
            let band = self.residual_band().unwrap_or_else(|| self.band());
            for defect in criteria::check_acceptance(
                band,
                self.authority(),
                self.next_review,
                as_of,
                self.risk.description.as_deref(),
            ) {
                defects.push(TreatmentDefect::from_acceptance(&self.risk.id, defect));
            }
        }

        if let Some(reference) = self.evidence_reference.as_deref() {
            defects.extend(reference_defect(
                &self.risk.id,
                "evidence_reference",
                reference,
            ));
        }
        if let Some(domain) = self.domain.as_deref() {
            if domain.trim().is_empty() {
                defects.push(TreatmentDefect::new(
                    &self.risk.id,
                    "domain",
                    "domain must be a non-empty business domain",
                ));
            }
        }

        let mut seen: Vec<String> = Vec::new();
        for link in &self.control_links {
            let key = normalize_control(&link.control_id);
            if key.is_empty() {
                defects.push(TreatmentDefect::new(
                    &self.risk.id,
                    "control_links.control_id",
                    "a control link must name a control",
                ));
                continue;
            }
            if seen.contains(&key) {
                defects.push(TreatmentDefect::new(
                    &self.risk.id,
                    "control_links.control_id",
                    &format!("control {} is linked more than once", link.control_id),
                ));
            } else {
                seen.push(key);
            }
            if let Some(reference) = link.evidence_reference.as_deref() {
                defects.extend(reference_defect(
                    &self.risk.id,
                    "control_links.evidence_reference",
                    reference,
                ));
            }
        }

        for control in &self.risk.current_controls {
            if self.control_link(control).is_none() {
                defects.push(TreatmentDefect::new(
                    &self.risk.id,
                    "control_links",
                    &format!("selected control {control} has no policy/procedure/evidence link"),
                ));
            }
        }
        for link in &self.control_links {
            let selected =
                self.risk.current_controls.iter().any(|control| {
                    normalize_control(control) == normalize_control(&link.control_id)
                });
            if !selected {
                defects.push(TreatmentDefect::new(
                    &self.risk.id,
                    "control_links.control_id",
                    &format!(
                        "control {} is linked but not selected by the treatment",
                        link.control_id
                    ),
                ));
            }
        }

        defects
    }

    /// Missing records. Every entry is an evidence request for the assessor,
    /// never a pass and never a sign-off.
    pub fn missing_records(&self) -> Vec<MissingRecord> {
        let risk_id = self.risk.id.as_str();
        let mut missing = Vec::new();
        let mut require = |field: &str, reason: &str| {
            missing.push(MissingRecord::new(risk_id, field, reason));
        };

        if !has_text(self.domain.as_deref()) {
            require(
                "domain",
                "record which business domain the sample covers (software_delivery, data_handling, operations)",
            );
        }
        if !has_text(self.asset_or_process.as_deref()) {
            require(
                "asset_or_process",
                "record the asset or process the risk belongs to",
            );
        }
        if !has_text(self.business_consequence.as_deref()) {
            require(
                "business_consequence",
                "record the business consequence, not only the technical failure",
            );
        }
        if !has_text(self.action.as_deref()) {
            require("action", "record the treatment action");
        }
        if self.risk.due_date.is_none() && self.risk.lifecycle != RiskLifecycle::Closed {
            require("due_date", "record the treatment deadline");
        }
        if self.residual_likelihood_score.is_none() || self.residual_impact_score.is_none() {
            require(
                "residual_risk_score",
                "record residual likelihood and impact; a reduction cannot be claimed without a residual score",
            );
        }
        if self.is_acceptance() {
            if !has_text(self.accepting_authority.as_deref()) {
                require(
                    "accepting_authority",
                    "record the role that accepted the risk (role token, never a person's name)",
                );
            }
            if self.next_review.is_none() {
                require(
                    "next_review",
                    "record when the acceptance decision is reviewed",
                );
            }
        }
        if !has_text(self.evidence_reference.as_deref()) {
            require(
                "evidence_reference",
                "link the treatment to a current restricted evidence reference",
            );
        }

        if self.risk.current_controls.is_empty() && self.risk.lifecycle != RiskLifecycle::Closed {
            require(
                "current_controls",
                "select at least one Annex A or organization-specific control",
            );
        }
        for control in &self.risk.current_controls {
            match self.control_link(control) {
                Some(link) => {
                    if !has_text(link.policy.as_deref()) {
                        require(
                            &format!("control_links.{control}.policy"),
                            "link the control to the approved policy",
                        );
                    }
                    if !has_text(link.procedure.as_deref()) {
                        require(
                            &format!("control_links.{control}.procedure"),
                            "link the control to the operating procedure",
                        );
                    }
                    if !has_text(link.evidence_reference.as_deref()) {
                        require(
                            &format!("control_links.{control}.evidence_reference"),
                            "link the control to current restricted evidence",
                        );
                    }
                }
                None => require(
                    &format!("control_links.{control}"),
                    "the selected control has no policy/procedure/evidence link",
                ),
            }
        }

        missing
    }
}

/// One portable treatment record missing a decision or a reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissingRecord {
    pub risk_id: String,
    pub field: String,
    pub reason: String,
}

impl MissingRecord {
    pub fn new(risk_id: &str, field: &str, reason: &str) -> Self {
        Self {
            risk_id: risk_id.to_string(),
            field: field.to_string(),
            reason: reason.to_string(),
        }
    }
}

/// Invalid value found while validating a treatment decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreatmentDefect {
    pub risk_id: String,
    pub field: String,
    pub message: String,
}

impl TreatmentDefect {
    pub fn new(risk_id: &str, field: &str, message: &str) -> Self {
        Self {
            risk_id: risk_id.to_string(),
            field: field.to_string(),
            message: message.to_string(),
        }
    }

    fn from_register(risk_id: &str, defect: RiskRegisterDefect) -> Self {
        Self::new(risk_id, &defect.field, &defect.message)
    }

    fn from_acceptance(risk_id: &str, defect: AcceptanceDefect) -> Self {
        Self::new(risk_id, &defect.field, &defect.message)
    }
}

/// Portable treatment register: the export an assessor samples.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskTreatmentRegister {
    pub organization: String,
    pub framework: String,
    #[serde(default)]
    pub risks: Vec<RiskTreatment>,
}

impl RiskTreatmentRegister {
    pub fn find(&self, risk_id: &str) -> Option<&RiskTreatment> {
        self.risks.iter().find(|risk| risk.risk.id == risk_id)
    }

    pub fn validate(&self, as_of: NaiveDate) -> Vec<TreatmentDefect> {
        let mut defects = Vec::new();
        if self.organization.trim().is_empty() {
            defects.push(TreatmentDefect::new(
                "",
                "organization",
                "register organization is required",
            ));
        }
        if self.framework.trim().is_empty() {
            defects.push(TreatmentDefect::new(
                "",
                "framework",
                "register framework is required",
            ));
        }
        let mut seen: Vec<&str> = Vec::new();
        for risk in &self.risks {
            if seen.contains(&risk.risk.id.as_str()) {
                defects.push(TreatmentDefect::new(
                    &risk.risk.id,
                    "id",
                    "risk id must be unique in the register",
                ));
            } else {
                seen.push(&risk.risk.id);
            }
            defects.extend(risk.validate(as_of));
        }
        defects
    }

    pub fn missing_records(&self) -> Vec<MissingRecord> {
        self.risks
            .iter()
            .flat_map(RiskTreatment::missing_records)
            .collect()
    }
}

fn reference_defect(risk_id: &str, field: &str, reference: &str) -> Vec<TreatmentDefect> {
    let trimmed = reference.trim();
    if trimmed.is_empty() {
        return vec![TreatmentDefect::new(
            risk_id,
            field,
            "evidence reference must not be blank",
        )];
    }
    if !trimmed.starts_with("evidence://") {
        return vec![TreatmentDefect::new(
            risk_id,
            field,
            "evidence reference must be an opaque evidence:// pointer, not a file, URL or customer record",
        )];
    }
    Vec::new()
}

fn normalize_control(control: &str) -> String {
    control.trim().to_ascii_uppercase()
}

fn has_text(value: Option<&str>) -> bool {
    value.map(str::trim).is_some_and(|text| !text.is_empty())
}

#[cfg(test)]
#[path = "treatment_tests.rs"]
mod tests;
