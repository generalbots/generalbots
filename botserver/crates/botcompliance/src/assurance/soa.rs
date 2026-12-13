//! Statement of Applicability (SoA) generated from the risk register.
//!
//! ISO 27001 clause 7.5.3 requires the SoA to list every Annex A control, state
//! whether it is applicable, justify the decision and record its implementation
//! status. The risk register supplies the justification: a control is
//! applicable when it is mandatory or when a risk treatment selects it.
//!
//! The mapping deliberately does **not** invent exclusions. A non-mandatory
//! control that no risk selects is reported as `undetermined`; an explicit
//! exclusion is only accepted when the control's status says so and a reason is
//! recorded. That keeps generated SoAs honest.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::assurance::evidence::{
    classify_control, AssurancePolicy, ControlAssurance, EvidenceItem,
};
use crate::assurance::risk_register::{RiskLifecycle, RiskRecord};

/// One row of the framework control catalog plus its evidence.
#[derive(Debug, Clone)]
pub struct ControlRecord {
    pub control_id: String,
    pub title: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub mandatory: bool,
    pub status: String,
    pub evidence: Vec<EvidenceItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoaApplicability {
    Applicable,
    NotApplicable,
    Undetermined,
}

impl SoaApplicability {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Applicable => "applicable",
            Self::NotApplicable => "not_applicable",
            Self::Undetermined => "undetermined",
        }
    }
}

/// Risk register entry as referenced from a control.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkedRisk {
    pub id: String,
    pub title: String,
    pub risk_level: String,
    pub treatment: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SoaEntry {
    pub control_id: String,
    pub title: String,
    pub category: Option<String>,
    pub mandatory: bool,
    pub applicability: SoaApplicability,
    pub justification: String,
    pub implementation_status: String,
    pub assurance: ControlAssurance,
    pub linked_risks: Vec<LinkedRisk>,
    pub gaps: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SoaSummary {
    pub total_controls: usize,
    pub applicable: usize,
    pub not_applicable: usize,
    pub undetermined: usize,
    /// Applicable controls whose highest evidence stage is documented.
    pub documented: usize,
    /// Applicable controls whose highest evidence stage is tested.
    pub tested: usize,
    /// Applicable controls whose highest evidence stage is operating.
    pub operating: usize,
    /// Applicable controls with no approved evidence at all.
    pub unevidenced: usize,
    pub applicable_operating: usize,
    pub operating_coverage_percent: f64,
    pub controls_with_gaps: usize,
    pub risks_linked: usize,
    pub risks_uncovered: usize,
}

/// A control referenced by a risk but absent from the framework catalog.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissingControl {
    pub risk_id: String,
    pub control_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatementOfApplicability {
    pub framework: String,
    pub organization: String,
    pub generated_at: DateTime<Utc>,
    pub assurance_policy: AssurancePolicy,
    pub entries: Vec<SoaEntry>,
    pub summary: SoaSummary,
    pub missing_controls: Vec<MissingControl>,
}

/// Build the SoA for one framework at `as_of`.
pub fn statement_of_applicability(
    framework: &str,
    organization: &str,
    controls: &[ControlRecord],
    risks: &[RiskRecord],
    as_of: DateTime<Utc>,
    policy: &AssurancePolicy,
) -> StatementOfApplicability {
    let mut by_control: HashMap<String, Vec<&RiskRecord>> = HashMap::new();
    for risk in risks {
        for control in &risk.current_controls {
            by_control
                .entry(control_key(control))
                .or_default()
                .push(risk);
        }
    }

    let mut present: HashSet<String> = HashSet::new();
    let mut entries = Vec::with_capacity(controls.len());
    let mut applicable = 0usize;
    let mut not_applicable = 0usize;
    let mut undetermined = 0usize;
    let mut documented = 0usize;
    let mut tested = 0usize;
    let mut operating = 0usize;
    let mut unevidenced = 0usize;
    let mut controls_with_gaps = 0usize;
    let mut risks_linked: HashSet<&str> = HashSet::new();

    for control in controls {
        let key = control_key(&control.control_id);
        present.insert(key.clone());
        let linked = by_control.get(&key).cloned().unwrap_or_default();
        for risk in &linked {
            risks_linked.insert(risk.id.as_str());
        }

        let excluded = is_excluded_status(&control.status);
        let applicability = if excluded {
            SoaApplicability::NotApplicable
        } else if control.mandatory || !linked.is_empty() {
            SoaApplicability::Applicable
        } else {
            SoaApplicability::Undetermined
        };

        let assurance = classify_control(&control.evidence, as_of, policy);
        let linked_risks: Vec<LinkedRisk> = linked
            .iter()
            .map(|risk| LinkedRisk {
                id: risk.id.clone(),
                title: risk.title.clone(),
                risk_level: risk.inherent_level().to_string(),
                treatment: risk.treatment.as_str().to_string(),
            })
            .collect();

        let justification = justification_for(control, applicability, &linked);
        let mut gaps = gaps_for(control, applicability, &linked, &assurance);

        match applicability {
            SoaApplicability::Applicable => {
                applicable += 1;
                match assurance.stage {
                    crate::assurance::evidence::AssuranceStage::Operating => operating += 1,
                    crate::assurance::evidence::AssuranceStage::Tested => tested += 1,
                    crate::assurance::evidence::AssuranceStage::Documented => documented += 1,
                    crate::assurance::evidence::AssuranceStage::None => unevidenced += 1,
                }
                gaps.extend(assurance.gaps.iter().cloned());
            }
            SoaApplicability::NotApplicable => not_applicable += 1,
            SoaApplicability::Undetermined => undetermined += 1,
        }

        gaps.sort();
        gaps.dedup();
        if !gaps.is_empty() {
            controls_with_gaps += 1;
        }

        entries.push(SoaEntry {
            control_id: control.control_id.clone(),
            title: control.title.clone(),
            category: control.category.clone(),
            mandatory: control.mandatory,
            applicability,
            justification,
            implementation_status: control.status.clone(),
            assurance,
            linked_risks,
            gaps,
        });
    }

    let mut missing_controls = Vec::new();
    for (key, linked) in &by_control {
        if present.contains(key) {
            continue;
        }
        for risk in linked {
            for control_id in &risk.current_controls {
                if control_key(control_id) == key.as_str() {
                    missing_controls.push(MissingControl {
                        risk_id: risk.id.clone(),
                        control_id: control_id.clone(),
                    });
                }
            }
        }
    }
    missing_controls.sort_by(|a, b| {
        a.risk_id
            .cmp(&b.risk_id)
            .then_with(|| a.control_id.cmp(&b.control_id))
    });
    missing_controls.dedup_by(|a, b| a.risk_id == b.risk_id && a.control_id == b.control_id);

    let risks_uncovered = risks
        .iter()
        .filter(|risk| {
            risk.lifecycle != RiskLifecycle::Closed
                && risk.lifecycle != RiskLifecycle::Accepted
                && risk.current_controls.is_empty()
        })
        .count();

    let operating_coverage_percent = if applicable > 0 {
        round2(operating as f64 / applicable as f64 * 100.0)
    } else {
        0.0
    };

    StatementOfApplicability {
        framework: framework.to_string(),
        organization: organization.to_string(),
        generated_at: as_of,
        assurance_policy: *policy,
        entries,
        summary: SoaSummary {
            total_controls: controls.len(),
            applicable,
            not_applicable,
            undetermined,
            documented,
            tested,
            operating,
            unevidenced,
            applicable_operating: operating,
            operating_coverage_percent,
            controls_with_gaps,
            risks_linked: risks_linked.len(),
            risks_uncovered,
        },
        missing_controls,
    }
}

fn justification_for(
    control: &ControlRecord,
    applicability: SoaApplicability,
    linked: &[&RiskRecord],
) -> String {
    match applicability {
        SoaApplicability::NotApplicable => {
            let reason = control
                .description
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty());
            match reason {
                Some(reason) => format!(
                    "Excluded by control status '{}': {reason}",
                    control.status
                ),
                None => format!(
                    "Excluded by control status '{}'; no justification recorded.",
                    control.status
                ),
            }
        }
        SoaApplicability::Applicable => {
            let mut parts = Vec::new();
            if control.mandatory {
                parts.push("Mandatory Annex A control".to_string());
            }
            if !linked.is_empty() {
                let ids: Vec<&str> = linked.iter().map(|risk| risk.id.as_str()).collect();
                parts.push(format!(
                    "selected by risk treatment for {}",
                    ids.join(", ")
                ));
            }
            if parts.is_empty() {
                "Applicable by policy decision.".to_string()
            } else {
                let mut text = parts.join("; ");
                text.push('.');
                text
            }
        }
        SoaApplicability::Undetermined => {
            "Not mandatory and not selected by any risk treatment; applicability requires a decision."
                .to_string()
        }
    }
}

fn gaps_for(
    control: &ControlRecord,
    applicability: SoaApplicability,
    linked: &[&RiskRecord],
    assurance: &ControlAssurance,
) -> Vec<String> {
    let mut gaps = Vec::new();
    match applicability {
        SoaApplicability::NotApplicable => {
            let has_reason = control
                .description
                .as_deref()
                .map(str::trim)
                .is_some_and(|text| !text.is_empty());
            if !has_reason {
                gaps.push("excluded control lacks a recorded justification".to_string());
            }
        }
        SoaApplicability::Undetermined => {
            gaps.push("applicability undecided".to_string());
        }
        SoaApplicability::Applicable => {
            if linked.is_empty() {
                gaps.push("no risk register entry links to this control".to_string());
            }
            if !assurance.operating {
                for risk in linked {
                    if risk.treatment == crate::assurance::risk_register::TreatmentStrategy::Accept
                    {
                        let gap = format!(
                            "risk {} is accepted but the control is not operating",
                            risk.id
                        );
                        if !gaps.contains(&gap) {
                            gaps.push(gap);
                        }
                    }
                }
            }
        }
    }
    gaps
}

fn is_excluded_status(status: &str) -> bool {
    matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "excluded" | "not_applicable" | "not applicable" | "retired"
    )
}

fn control_key(control: &str) -> String {
    control.trim().to_ascii_uppercase()
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

#[cfg(test)]
#[path = "soa_tests.rs"]
mod tests;
