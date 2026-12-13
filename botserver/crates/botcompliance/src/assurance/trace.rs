//! Bidirectional trace: approved risk decision → selected control → policy,
//! procedure and current evidence, and back.
//!
//! An assessor samples a risk and asks *which controls implement it, under which
//! policy, run by which procedure, with what evidence today*. The same assessor
//! samples a control and asks *which risks justify it*. Those are two directions
//! over one graph, and both must agree. The SoA maps controls to risks; the
//! treatment register maps risks to controls and documentation. This module
//! joins them and reports, for every sampled row, what is present and what is a
//! missing record.
//!
//! The rules are deliberately conservative:
//!
//! * A control that the SoA calls `not_applicable` cannot be selected by a
//!   treatment; that contradiction becomes an evidence request.
//! * A control that the SoA calls `undetermined` is not silently treated as
//!   applicable. It stays an open decision.
//! * A selected control absent from the framework catalog is reported, not
//!   created. The same holds for an organization-specific control: the trace
//!   says it is missing from the catalog and asks for it.
//! * Anything without a policy, procedure or restricted evidence reference is
//!   [`TraceStatus::EvidenceRequested`], never `pass`, never a sign-off.
//!
//! The output carries role tokens and `evidence://` references only. It is
//! safe to export to an assessor; the underlying artifacts stay restricted.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::assurance::criteria::RiskBand;
use crate::assurance::risk_register::{RiskLifecycle, TreatmentStrategy};
use crate::assurance::soa::{SoaApplicability, SoaEntry, StatementOfApplicability};
use crate::assurance::treatment::{
    MissingRecord, RiskTreatment, RiskTreatmentRegister, TreatmentDefect,
};

/// Result of tracing one record. There is intentionally no `passed` or
/// `signed_off` value: an assessment either has the record or asks for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraceStatus {
    /// Every required record is present and both directions agree.
    Traced,
    /// At least one record is missing or invalid; see `evidence_requests`.
    EvidenceRequested,
    /// The SoA records a justified exclusion; nothing to trace.
    NotApplicable,
}

impl TraceStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Traced => "traced",
            Self::EvidenceRequested => "evidence_requested",
            Self::NotApplicable => "not_applicable",
        }
    }
}

/// One record the assessor must obtain before the trace can complete.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceRequest {
    #[serde(default)]
    pub risk_id: Option<String>,
    #[serde(default)]
    pub control_id: Option<String>,
    pub field: String,
    pub reason: String,
}

impl EvidenceRequest {
    fn for_control(control_id: &str, field: &str, reason: &str) -> Self {
        Self {
            risk_id: None,
            control_id: Some(control_id.to_string()),
            field: field.to_string(),
            reason: reason.to_string(),
        }
    }

    fn for_link(risk_id: &str, control_id: &str, field: &str, reason: &str) -> Self {
        Self {
            risk_id: Some(risk_id.to_string()),
            control_id: Some(control_id.to_string()),
            field: field.to_string(),
            reason: reason.to_string(),
        }
    }

    fn from_missing(missing: &MissingRecord, control_id: Option<&str>) -> Self {
        Self {
            risk_id: Some(missing.risk_id.clone()),
            control_id: control_id.map(String::from),
            field: missing.field.clone(),
            reason: missing.reason.clone(),
        }
    }
}

/// Control side of a risk trace.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlTraceLink {
    pub control_id: String,
    pub title: String,
    pub applicability: String,
    pub implementation_status: String,
    pub assurance_stage: String,
    pub organization_specific: bool,
    #[serde(default)]
    pub policy: Option<String>,
    #[serde(default)]
    pub procedure: Option<String>,
    #[serde(default)]
    pub evidence_reference: Option<String>,
    pub gaps: Vec<String>,
}

/// One sampled risk, traced forward to its controls and documentation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskTrace {
    pub risk_id: String,
    pub title: String,
    pub domain: String,
    pub band: RiskBand,
    pub treatment: TreatmentStrategy,
    pub lifecycle: RiskLifecycle,
    #[serde(default)]
    pub residual_band: Option<RiskBand>,
    pub status: TraceStatus,
    pub controls: Vec<ControlTraceLink>,
    pub defects: Vec<TreatmentDefect>,
    pub evidence_requests: Vec<EvidenceRequest>,
}

/// One control, traced back to the risks that justify it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkedRiskTrace {
    pub risk_id: String,
    pub title: String,
    pub band: RiskBand,
    pub treatment: TreatmentStrategy,
    pub status: TraceStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlTrace {
    pub control_id: String,
    pub title: String,
    pub applicability: String,
    pub implementation_status: String,
    pub assurance_stage: String,
    pub organization_specific: bool,
    #[serde(default)]
    pub policy: Option<String>,
    #[serde(default)]
    pub procedure: Option<String>,
    #[serde(default)]
    pub evidence_reference: Option<String>,
    pub status: TraceStatus,
    pub linked_risks: Vec<LinkedRiskTrace>,
    pub evidence_requests: Vec<EvidenceRequest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceSummary {
    pub risks_sampled: usize,
    pub risks_traced: usize,
    pub risks_with_evidence_requests: usize,
    pub controls_total: usize,
    pub controls_traced: usize,
    pub controls_not_applicable: usize,
    pub organization_specific_controls: usize,
    pub evidence_requests: usize,
}

/// The complete bidirectional trace for one framework and register.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskTreatmentTrace {
    pub organization: String,
    pub framework: String,
    pub as_of: DateTime<Utc>,
    pub risks: Vec<RiskTrace>,
    pub controls: Vec<ControlTrace>,
    pub evidence_requests: Vec<EvidenceRequest>,
    pub summary: TraceSummary,
}

impl RiskTreatmentTrace {
    /// Every forward link has a reverse link and vice versa. A caller can use
    /// this in a test or in a dashboard without re-reading the rows.
    pub fn is_consistent(&self) -> bool {
        let forward: Vec<(String, String)> = self
            .risks
            .iter()
            .flat_map(|risk| {
                risk.controls
                    .iter()
                    .map(move |control| (risk.risk_id.clone(), control.control_id.clone()))
            })
            .collect();
        let reverse: Vec<(String, String)> = self
            .controls
            .iter()
            .flat_map(|control| {
                control
                    .linked_risks
                    .iter()
                    .map(move |risk| (risk.risk_id.clone(), control.control_id.clone()))
            })
            .collect();
        forward.len() == reverse.len()
            && forward.iter().all(|pair| reverse.contains(pair))
            && reverse.iter().all(|pair| forward.contains(pair))
    }
}

/// Build the trace for a register and the SoA generated from the same scope.
pub fn trace_register(
    register: &RiskTreatmentRegister,
    statement: &StatementOfApplicability,
    as_of: DateTime<Utc>,
) -> RiskTreatmentTrace {
    let entries: HashMap<String, &SoaEntry> = statement
        .entries
        .iter()
        .map(|entry| (normalize(&entry.control_id), entry))
        .collect();

    let mut risks = Vec::with_capacity(register.risks.len());
    let mut risk_status: HashMap<String, TraceStatus> = HashMap::new();

    for treatment in &register.risks {
        let trace = trace_risk(treatment, &entries, as_of);
        risk_status.insert(trace.risk_id.clone(), trace.status);
        risks.push(trace);
    }

    let mut controls = Vec::with_capacity(statement.entries.len());
    for entry in &statement.entries {
        controls.push(trace_control(entry, register, &risk_status, as_of));
    }

    let mut evidence_requests: Vec<EvidenceRequest> = risks
        .iter()
        .flat_map(|risk| risk.evidence_requests.iter().cloned())
        .chain(
            controls
                .iter()
                .flat_map(|control| control.evidence_requests.iter().cloned()),
        )
        .collect();
    evidence_requests.sort_by(|a, b| {
        a.risk_id
            .cmp(&b.risk_id)
            .then_with(|| a.control_id.cmp(&b.control_id))
            .then_with(|| a.field.cmp(&b.field))
    });
    evidence_requests.dedup();

    let summary = TraceSummary {
        risks_sampled: risks.len(),
        risks_traced: risks
            .iter()
            .filter(|risk| risk.status == TraceStatus::Traced)
            .count(),
        risks_with_evidence_requests: risks
            .iter()
            .filter(|risk| risk.status == TraceStatus::EvidenceRequested)
            .count(),
        controls_total: controls.len(),
        controls_traced: controls
            .iter()
            .filter(|control| control.status != TraceStatus::EvidenceRequested)
            .count(),
        controls_not_applicable: controls
            .iter()
            .filter(|control| control.status == TraceStatus::NotApplicable)
            .count(),
        organization_specific_controls: controls
            .iter()
            .filter(|control| control.organization_specific)
            .count(),
        evidence_requests: evidence_requests.len(),
    };

    RiskTreatmentTrace {
        organization: register.organization.clone(),
        framework: register.framework.clone(),
        as_of,
        risks,
        controls,
        evidence_requests,
        summary,
    }
}

fn trace_risk(
    treatment: &RiskTreatment,
    entries: &HashMap<String, &SoaEntry>,
    as_of: DateTime<Utc>,
) -> RiskTrace {
    let mut evidence_requests: Vec<EvidenceRequest> = treatment
        .missing_records()
        .iter()
        .map(|missing| {
            let control_id = missing
                .field
                .strip_prefix("control_links.")
                .and_then(|rest| rest.split_once('.'))
                .map(|(control, _)| control);
            EvidenceRequest::from_missing(missing, control_id)
        })
        .collect();
    let mut controls = Vec::with_capacity(treatment.risk.current_controls.len());

    for control_id in &treatment.risk.current_controls {
        let key = normalize(control_id);
        let link = treatment.control_link(control_id);
        match entries.get(&key) {
            None => {
                evidence_requests.push(EvidenceRequest::for_link(
                    &treatment.risk.id,
                    control_id,
                    &format!("control_links.{control_id}.catalog"),
                    "the selected control is absent from the framework catalog; add the control or record a justified exclusion",
                ));
            }
            Some(entry) => {
                if entry.applicability == SoaApplicability::NotApplicable {
                    evidence_requests.push(EvidenceRequest::for_link(
                        &treatment.risk.id,
                        control_id,
                        &format!("control_links.{control_id}.applicability"),
                        "the risk treatment selects a control the SoA records as not applicable",
                    ));
                }
                if entry.applicability == SoaApplicability::Undetermined {
                    evidence_requests.push(EvidenceRequest::for_link(
                        &treatment.risk.id,
                        control_id,
                        &format!("control_links.{control_id}.applicability"),
                        "the SoA has not decided whether this control applies",
                    ));
                }
                controls.push(ControlTraceLink {
                    control_id: entry.control_id.clone(),
                    title: entry.title.clone(),
                    applicability: entry.applicability.as_str().to_string(),
                    implementation_status: entry.implementation_status.clone(),
                    assurance_stage: entry.assurance.stage.label().to_string(),
                    organization_specific: link.is_some_and(|link| link.organization_specific),
                    policy: link.and_then(|link| non_empty(link.policy.as_deref())),
                    procedure: link.and_then(|link| non_empty(link.procedure.as_deref())),
                    evidence_reference: link
                        .and_then(|link| non_empty(link.evidence_reference.as_deref())),
                    gaps: entry.gaps.clone(),
                });
            }
        }
    }

    let defects = treatment.validate(as_of.date_naive());
    let status = if evidence_requests.is_empty() && defects.is_empty() {
        TraceStatus::Traced
    } else {
        TraceStatus::EvidenceRequested
    };

    RiskTrace {
        risk_id: treatment.risk.id.clone(),
        title: treatment.risk.title.clone(),
        domain: treatment.domain.clone().unwrap_or_default(),
        band: treatment.band(),
        treatment: treatment.risk.treatment,
        lifecycle: treatment.risk.lifecycle,
        residual_band: treatment.residual_band(),
        status,
        controls,
        defects,
        evidence_requests,
    }
}

fn trace_control(
    entry: &SoaEntry,
    register: &RiskTreatmentRegister,
    risk_status: &HashMap<String, TraceStatus>,
    as_of: DateTime<Utc>,
) -> ControlTrace {
    let key = normalize(&entry.control_id);
    let linked: Vec<&RiskTreatment> = register
        .risks
        .iter()
        .filter(|treatment| {
            treatment
                .risk
                .current_controls
                .iter()
                .any(|control| normalize(control) == key)
        })
        .collect();

    let mut evidence_requests = Vec::new();
    let mut organization_specific = false;
    let mut policy = None;
    let mut procedure = None;
    let mut evidence_reference = None;

    for treatment in &linked {
        if let Some(link) = treatment.control_link(&entry.control_id) {
            organization_specific |= link.organization_specific;
            policy = policy.or_else(|| non_empty(link.policy.as_deref()));
            procedure = procedure.or_else(|| non_empty(link.procedure.as_deref()));
            evidence_reference =
                evidence_reference.or_else(|| non_empty(link.evidence_reference.as_deref()));
            for (field, value, reason) in [
                (
                    "policy",
                    link.policy.as_deref(),
                    "link the control to the approved policy",
                ),
                (
                    "procedure",
                    link.procedure.as_deref(),
                    "link the control to the operating procedure",
                ),
                (
                    "evidence_reference",
                    link.evidence_reference.as_deref(),
                    "link the control to current restricted evidence",
                ),
            ] {
                if !has_text(value) {
                    evidence_requests.push(EvidenceRequest::for_link(
                        &treatment.risk.id,
                        &entry.control_id,
                        &format!("control_links.{}.{field}", entry.control_id),
                        reason,
                    ));
                }
            }
        }
    }

    let linked_risks: Vec<LinkedRiskTrace> = linked
        .iter()
        .map(|treatment| LinkedRiskTrace {
            risk_id: treatment.risk.id.clone(),
            title: treatment.risk.title.clone(),
            band: treatment.band(),
            treatment: treatment.risk.treatment,
            status: risk_status
                .get(&treatment.risk.id)
                .copied()
                .unwrap_or(TraceStatus::EvidenceRequested),
        })
        .collect();

    let mut status = match entry.applicability {
        SoaApplicability::NotApplicable => TraceStatus::NotApplicable,
        SoaApplicability::Undetermined => {
            evidence_requests.push(EvidenceRequest::for_control(
                &entry.control_id,
                &format!("control_links.{}.applicability", entry.control_id),
                "the SoA has not decided whether this control applies",
            ));
            TraceStatus::EvidenceRequested
        }
        SoaApplicability::Applicable if linked.is_empty() => {
            evidence_requests.push(EvidenceRequest::for_control(
                &entry.control_id,
                &format!("control_links.{}.risks", entry.control_id),
                "an applicable control is not linked to any risk treatment; add the risk or justify the applicability",
            ));
            TraceStatus::EvidenceRequested
        }
        SoaApplicability::Applicable => TraceStatus::Traced,
    };

    if entry.applicability == SoaApplicability::NotApplicable
        && entry
            .gaps
            .iter()
            .any(|gap| gap.contains("lacks a recorded justification"))
    {
        evidence_requests.push(EvidenceRequest::for_control(
            &entry.control_id,
            &format!("control_links.{}.justification", entry.control_id),
            "the exclusion has no recorded justification",
        ));
        status = TraceStatus::EvidenceRequested;
    }

    if !linked.is_empty()
        && linked
            .iter()
            .any(|treatment| !treatment.validate(as_of.date_naive()).is_empty())
    {
        status = TraceStatus::EvidenceRequested;
    }
    if !evidence_requests.is_empty() && status != TraceStatus::NotApplicable {
        status = TraceStatus::EvidenceRequested;
    }

    ControlTrace {
        control_id: entry.control_id.clone(),
        title: entry.title.clone(),
        applicability: entry.applicability.as_str().to_string(),
        implementation_status: entry.implementation_status.clone(),
        assurance_stage: entry.assurance.stage.label().to_string(),
        organization_specific,
        policy,
        procedure,
        evidence_reference,
        status,
        linked_risks,
        evidence_requests,
    }
}

fn non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(String::from)
}

fn has_text(value: Option<&str>) -> bool {
    value.map(str::trim).is_some_and(|text| !text.is_empty())
}

fn normalize(control: &str) -> String {
    control.trim().to_ascii_uppercase()
}

#[cfg(test)]
#[path = "trace_tests.rs"]
mod tests;
