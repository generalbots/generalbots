//! Audit program, plan and independence checks.
//!
//! ISO/IEC 27001 clause 9.2 expects a risk-based audit program with defined
//! scope, criteria, dates and independent reviewers. This module also refuses a
//! program whose evidence sample all comes from a single edition or a single
//! operating period, because that cannot support conclusions across the
//! editions and periods the program claims to cover.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::{has_text, InternalAuditDefect};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditStatus {
    Planned,
    InProgress,
    Completed,
    Cancelled,
}

/// Program-level link from a risk to the audit scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRiskLink {
    pub risk_id: String,
    pub rationale: String,
}

/// One evidence item selected by the sampling rule. The reference must point to
/// a restricted evidence store, never inline customer data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceSample {
    pub reference: String,
    pub edition: String,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
}

/// Sampling rules for one audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditSample {
    pub population: String,
    pub method: String,
    pub sample_size: usize,
    pub evidence: Vec<EvidenceSample>,
}

/// Independence declaration for the audit team.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewerIndependence {
    pub auditor_roles: Vec<String>,
    pub audited_roles: Vec<String>,
    pub independence_confirmed: bool,
    pub conflict_declaration_ref: Option<String>,
}

impl ReviewerIndependence {
    pub fn validate(&self, audit_id: &str) -> Vec<InternalAuditDefect> {
        let mut defects = Vec::new();
        if self.auditor_roles.is_empty() {
            defects.push(InternalAuditDefect::new(
                audit_id,
                "auditor_roles",
                "at least one auditor role is required",
            ));
        }
        if self.audited_roles.is_empty() {
            defects.push(InternalAuditDefect::new(
                audit_id,
                "audited_roles",
                "the audited area must name at least one role",
            ));
        }
        if self.auditor_roles.iter().any(|role| !has_text(role)) {
            defects.push(InternalAuditDefect::new(
                audit_id,
                "auditor_roles",
                "auditor roles must not be blank",
            ));
        }
        if self.audited_roles.iter().any(|role| !has_text(role)) {
            defects.push(InternalAuditDefect::new(
                audit_id,
                "audited_roles",
                "audited roles must not be blank",
            ));
        }

        for auditor in &self.auditor_roles {
            for audited in &self.audited_roles {
                if auditor.trim().eq_ignore_ascii_case(audited.trim()) {
                    defects.push(InternalAuditDefect::new(
                        audit_id,
                        "independence",
                        "auditor roles must not overlap the audited area",
                    ));
                }
            }
        }
        if !self.independence_confirmed {
            defects.push(InternalAuditDefect::new(
                audit_id,
                "independence_confirmed",
                "reviewer independence must be confirmed before the audit starts",
            ));
        }
        defects
    }
}

/// One planned audit inside the program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditPlan {
    pub id: String,
    pub scope: String,
    pub criteria: Vec<String>,
    pub sample: AuditSample,
    pub planned_start: NaiveDate,
    pub planned_end: NaiveDate,
    pub lead_auditor_role: String,
    pub independence: ReviewerIndependence,
    pub status: AuditStatus,
}

impl AuditPlan {
    pub fn validate(&self) -> Vec<InternalAuditDefect> {
        let mut defects = Vec::new();
        if !has_text(&self.id) {
            defects.push(InternalAuditDefect::new(
                "",
                "audit.id",
                "audit id is required",
            ));
        }
        if !has_text(&self.scope) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "audit.scope",
                "audit scope is required",
            ));
        }
        if self.criteria.is_empty() {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "audit.criteria",
                "audit criteria are required",
            ));
        }
        if self.criteria.iter().any(|criterion| !has_text(criterion)) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "audit.criteria",
                "audit criteria must not be blank",
            ));
        }
        if self.planned_start > self.planned_end {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "audit.planned_end",
                "audit end date must not precede its start date",
            ));
        }
        if !has_text(&self.lead_auditor_role) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "audit.lead_auditor_role",
                "a lead auditor role is required",
            ));
        }

        if !has_text(&self.sample.population) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "sample.population",
                "the evidence population is required",
            ));
        }
        if !has_text(&self.sample.method) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "sample.method",
                "the sampling rule is required",
            ));
        }
        if self.sample.sample_size == 0 {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "sample.sample_size",
                "the sample size must be greater than zero",
            ));
        }
        if self.sample.evidence.is_empty() {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "sample.evidence",
                "at least one evidence reference is required",
            ));
        }
        for evidence in &self.sample.evidence {
            if !has_text(&evidence.reference) {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "evidence.reference",
                    "evidence references must not be blank",
                ));
            }
            if !has_text(&evidence.edition) {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "evidence.edition",
                    "every evidence item must name its edition",
                ));
            }
            if evidence.period_start > evidence.period_end {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "evidence.period_end",
                    "evidence period must not end before it starts",
                ));
            }
        }

        defects.extend(self.independence.validate(&self.id));
        defects
    }
}

/// The complete audit program for one review cycle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditProgram {
    pub id: String,
    pub organization: String,
    pub edition_boundary: String,
    pub scope: String,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub criteria: Vec<String>,
    pub risk_links: Vec<AuditRiskLink>,
    pub audits: Vec<AuditPlan>,
    pub minimum_editions: usize,
    pub minimum_periods: usize,
}

impl AuditProgram {
    pub fn validate(&self) -> Vec<InternalAuditDefect> {
        let mut defects = Vec::new();
        if !has_text(&self.id) {
            defects.push(InternalAuditDefect::new(
                "",
                "id",
                "audit program id is required",
            ));
        }
        if !has_text(&self.organization) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "organization",
                "audit program organization is required",
            ));
        }
        if !has_text(&self.edition_boundary) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "edition_boundary",
                "the audited edition boundary is required",
            ));
        }
        if !has_text(&self.scope) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "scope",
                "audit program scope is required",
            ));
        }
        if self.period_start > self.period_end {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "period_end",
                "program end date must not precede its start date",
            ));
        }
        if self.criteria.is_empty() {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "criteria",
                "audit criteria are required",
            ));
        }
        if self.criteria.iter().any(|criterion| !has_text(criterion)) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "criteria",
                "audit criteria must not be blank",
            ));
        }
        if self.risk_links.is_empty() {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "risk_links",
                "a risk-based scope must link at least one risk",
            ));
        }
        for risk in &self.risk_links {
            if !has_text(&risk.risk_id) || !has_text(&risk.rationale) {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "risk_links",
                    "every risk link needs an id and a scope rationale",
                ));
            }
        }
        if self.minimum_editions == 0 {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "minimum_editions",
                "the minimum edition count must be at least one",
            ));
        }
        if self.minimum_periods == 0 {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "minimum_periods",
                "the minimum period count must be at least one",
            ));
        }
        if self.audits.is_empty() {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "audits",
                "the program must contain at least one audit",
            ));
        }

        let mut seen_ids: Vec<&str> = Vec::new();
        let mut editions: Vec<&str> = Vec::new();
        let mut periods: Vec<(NaiveDate, NaiveDate)> = Vec::new();

        for audit in &self.audits {
            if seen_ids.contains(&audit.id.as_str()) {
                defects.push(InternalAuditDefect::new(
                    &audit.id,
                    "audit.id",
                    "audit ids must be unique in the program",
                ));
            } else {
                seen_ids.push(&audit.id);
            }
            if audit.planned_start < self.period_start || audit.planned_end > self.period_end {
                defects.push(InternalAuditDefect::new(
                    &audit.id,
                    "audit.planned_start",
                    "audit dates must fit inside the program period",
                ));
            }
            defects.extend(audit.validate());
            for evidence in &audit.sample.evidence {
                let edition = evidence.edition.trim();
                if !editions.contains(&edition) {
                    editions.push(edition);
                }
                let period = (evidence.period_start, evidence.period_end);
                if !periods.contains(&period) {
                    periods.push(period);
                }
            }
        }

        if editions.len() < self.minimum_editions {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "sample.editions",
                "evidence must cover more than one edition",
            ));
        }
        if periods.len() < self.minimum_periods {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "sample.periods",
                "evidence must cover more than one operating period",
            ));
        }

        defects
    }

    pub fn is_valid(&self) -> bool {
        self.validate().is_empty()
    }
}

#[cfg(test)]
#[path = "audit_program_tests.rs"]
mod tests;
