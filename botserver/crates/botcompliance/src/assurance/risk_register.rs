//! Risk register schema and offline validation.
//!
//! The register is the input side of ISO 27001 clause 6.1.2/6.1.3: each risk
//! carries an owner, a treatment option and the Annex A controls selected by
//! that treatment. The Statement of Applicability builder consumes these
//! records; validation surfaces the defects an auditor would raise before the
//! SoA is generated.
//!
//! The shape matches `schemas/risk-register.schema.json` and the columns of
//! `compliance_risks` so a database row can be converted without losing data.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TreatmentStrategy {
    Mitigate,
    Accept,
    Transfer,
    Avoid,
}

impl TreatmentStrategy {
    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "mitigate" | "mitigation" => Some(Self::Mitigate),
            "accept" | "accepted" => Some(Self::Accept),
            "transfer" => Some(Self::Transfer),
            "avoid" => Some(Self::Avoid),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mitigate => "mitigate",
            Self::Accept => "accept",
            Self::Transfer => "transfer",
            Self::Avoid => "avoid",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLifecycle {
    Open,
    InProgress,
    Mitigated,
    Accepted,
    Closed,
}

impl RiskLifecycle {
    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "open" | "identified" => Some(Self::Open),
            "in_progress" | "in progress" | "mitigating" | "assessed" => Some(Self::InProgress),
            "mitigated" => Some(Self::Mitigated),
            "accepted" => Some(Self::Accepted),
            "closed" => Some(Self::Closed),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::InProgress => "in_progress",
            Self::Mitigated => "mitigated",
            Self::Accepted => "accepted",
            Self::Closed => "closed",
        }
    }

    fn is_closed(self) -> bool {
        matches!(self, Self::Closed)
    }

    fn needs_due_date(self) -> bool {
        matches!(self, Self::Open | Self::InProgress)
    }
}

/// A single register row. `risk_score` is optional because it is derived from
/// likelihood × impact; when supplied it must agree with the product.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskRecord {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub category: String,
    pub likelihood_score: u8,
    pub impact_score: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk_score: Option<u8>,
    #[serde(alias = "treatment_strategy")]
    pub treatment: TreatmentStrategy,
    #[serde(alias = "status")]
    pub lifecycle: RiskLifecycle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<NaiveDate>,
    #[serde(default)]
    pub current_controls: Vec<String>,
}

impl RiskRecord {
    pub fn inherent_score(&self) -> u8 {
        self.likelihood_score.saturating_mul(self.impact_score)
    }

    /// ISO 27001 risk bands on the 5×5 matrix used by the rest of the crate.
    pub fn inherent_level(&self) -> &'static str {
        match self.inherent_score() {
            0..=4 => "low",
            5..=9 => "medium",
            10..=16 => "high",
            _ => "critical",
        }
    }

    pub fn validate(&self) -> Vec<RiskRegisterDefect> {
        let mut defects = Vec::new();

        if self.id.trim().is_empty() {
            defects.push(RiskRegisterDefect::field("", "id", "risk id is required"));
        }
        if self.title.trim().is_empty() {
            defects.push(RiskRegisterDefect::field(
                &self.id,
                "title",
                "risk title is required",
            ));
        }
        if self.category.trim().is_empty() {
            defects.push(RiskRegisterDefect::field(
                &self.id,
                "category",
                "risk category is required",
            ));
        }
        if !(1..=5).contains(&self.likelihood_score) {
            defects.push(RiskRegisterDefect::field(
                &self.id,
                "likelihood_score",
                "likelihood must be between 1 and 5",
            ));
        }
        if !(1..=5).contains(&self.impact_score) {
            defects.push(RiskRegisterDefect::field(
                &self.id,
                "impact_score",
                "impact must be between 1 and 5",
            ));
        }
        if let Some(score) = self.risk_score {
            if score != self.inherent_score() {
                defects.push(RiskRegisterDefect::field(
                    &self.id,
                    "risk_score",
                    "risk_score must equal likelihood_score × impact_score",
                ));
            }
        }
        if !self.lifecycle.is_closed() && !has_text(self.owner.as_deref()) {
            defects.push(RiskRegisterDefect::field(
                &self.id,
                "owner",
                "a non-closed risk must have an accountable owner",
            ));
        }
        if self.lifecycle.needs_due_date() && self.due_date.is_none() {
            defects.push(RiskRegisterDefect::field(
                &self.id,
                "due_date",
                "an open or in-progress risk must have a treatment due date",
            ));
        }
        if self.lifecycle == RiskLifecycle::Accepted && !has_text(self.description.as_deref()) {
            defects.push(RiskRegisterDefect::field(
                &self.id,
                "description",
                "an accepted risk must record the acceptance rationale",
            ));
        }
        if self
            .current_controls
            .iter()
            .any(|control| control.trim().is_empty())
        {
            defects.push(RiskRegisterDefect::field(
                &self.id,
                "current_controls",
                "control identifiers must not be blank",
            ));
        }

        defects
    }
}

/// A register document: the unit exported to and imported from customers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskRegister {
    pub organization: String,
    pub framework: String,
    #[serde(default)]
    pub risks: Vec<RiskRecord>,
}

impl RiskRegister {
    pub fn validate(&self) -> Vec<RiskRegisterDefect> {
        let mut defects = Vec::new();

        if self.organization.trim().is_empty() {
            defects.push(RiskRegisterDefect::field(
                "",
                "organization",
                "register organization is required",
            ));
        }
        if self.framework.trim().is_empty() {
            defects.push(RiskRegisterDefect::field(
                "",
                "framework",
                "register framework is required",
            ));
        }

        let mut seen: Vec<&str> = Vec::new();
        for risk in &self.risks {
            if seen.contains(&risk.id.as_str()) {
                defects.push(RiskRegisterDefect::field(
                    &risk.id,
                    "id",
                    "risk id must be unique in the register",
                ));
            } else {
                seen.push(&risk.id);
            }
            defects.extend(risk.validate());
        }

        defects
    }

    pub fn is_valid(&self) -> bool {
        self.validate().is_empty()
    }
}

/// One validation finding. `field` is stable for machine processing; `message`
/// is written for the auditor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RiskRegisterDefect {
    pub risk_id: String,
    pub field: String,
    pub message: String,
}

impl RiskRegisterDefect {
    pub fn field(risk_id: &str, field: &str, message: &str) -> Self {
        Self {
            risk_id: risk_id.to_string(),
            field: field.to_string(),
            message: message.to_string(),
        }
    }
}

fn has_text(value: Option<&str>) -> bool {
    value.map(str::trim).is_some_and(|text| !text.is_empty())
}

#[cfg(test)]
#[path = "risk_register_tests.rs"]
mod tests;
