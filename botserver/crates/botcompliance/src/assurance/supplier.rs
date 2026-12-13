//! Supplier assurance and data-boundary register.
//!
//! ISO/IEC 27001 Annex A.5.19–A.5.23 asks for more than a dependency list: the
//! organisation must know what each external service is for, which data may
//! cross the boundary, where it is processed, whether subprocessors were
//! reviewed, when assurance was last obtained and how access is removed.
//!
//! The register is deliberately provider-neutral. Records use an internal
//! alias, never a legal name, account identifier or contract number; the
//! restricted evidence reference points at the private repository. The public
//! projection ([`SupplierRegister::summarize`]) exposes counts and the review
//! status only, so a dashboard can show progress without publishing supplier
//! names, purposes, locations or customer data.
//!
//! Offboarding is modelled as a separate synthetic exercise. It records a dated
//! decision to renew, restrict or remove access, the plan for retained copies
//! and the evidence that the provider review happened. Nothing here contacts a
//! provider or changes access.

use std::collections::{BTreeMap, HashSet};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

mod defect;
mod record;

pub use defect::SupplierDefect;
pub use record::{
    ContractCommitments, DataClassification, PermissionMapping, RegisterStatus, SubprocessorReview,
    SupplierAssurance, SupplierCategory, SupplierRecord, SupplierStatus,
};

use defect::require_text;

/// Dated decision taken for a supplier that leaves the boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OffboardingDecision {
    Renew,
    Restrict,
    Remove,
}

impl OffboardingDecision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Renew => "renew",
            Self::Restrict => "restrict",
            Self::Remove => "remove",
        }
    }

    pub fn resulting_status(self) -> SupplierStatus {
        match self {
            Self::Renew => SupplierStatus::Active,
            Self::Restrict => SupplierStatus::Restricted,
            Self::Remove => SupplierStatus::Removed,
        }
    }
}

/// Synthetic offboarding exercise. It never contacts the provider or changes
/// access; it only proves the decision and evidence were recorded.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OffboardingExercise {
    pub supplier_id: String,
    pub synthetic: bool,
    #[serde(default)]
    pub decided_on: Option<NaiveDate>,
    #[serde(default)]
    pub decision: Option<OffboardingDecision>,
    pub retained_copies_plan: String,
    pub provider_review_evidence_ref: String,
    pub reviewer_role: String,
}

impl OffboardingExercise {
    pub fn resulting_status(&self) -> Option<SupplierStatus> {
        self.decision.map(OffboardingDecision::resulting_status)
    }

    pub fn validate(&self) -> Vec<SupplierDefect> {
        let mut defects = Vec::new();

        require_text(
            &mut defects,
            &self.supplier_id,
            "supplier_id",
            &self.supplier_id,
        );
        if !self.synthetic {
            defects.push(SupplierDefect::field(
                &self.supplier_id,
                "synthetic",
                "offboarding exercise must use synthetic information only",
            ));
        }
        if self.decided_on.is_none() {
            defects.push(SupplierDefect::field(
                &self.supplier_id,
                "decided_on",
                "the offboarding decision must be dated",
            ));
        }
        if self.decision.is_none() {
            defects.push(SupplierDefect::field(
                &self.supplier_id,
                "decision",
                "choose renew, restrict or remove",
            ));
        }
        require_text(
            &mut defects,
            &self.supplier_id,
            "retained_copies_plan",
            &self.retained_copies_plan,
        );
        require_text(
            &mut defects,
            &self.supplier_id,
            "provider_review_evidence_ref",
            &self.provider_review_evidence_ref,
        );
        require_text(
            &mut defects,
            &self.supplier_id,
            "reviewer_role",
            &self.reviewer_role,
        );

        defects
    }
}

/// The private register document.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplierRegister {
    pub organization: String,
    pub framework: String,
    pub owner_role: String,
    pub review_period_days: u32,
    pub restricted_evidence_ref: String,
    pub status: RegisterStatus,
    #[serde(default)]
    pub last_reviewed_on: Option<NaiveDate>,
    #[serde(default)]
    pub suppliers: Vec<SupplierRecord>,
    #[serde(default)]
    pub offboarding: Option<OffboardingExercise>,
}

impl SupplierRegister {
    pub fn validate(&self) -> Vec<SupplierDefect> {
        let mut defects = Vec::new();

        require_text(&mut defects, "", "organization", &self.organization);
        require_text(&mut defects, "", "framework", &self.framework);
        require_text(&mut defects, "", "owner_role", &self.owner_role);
        require_text(
            &mut defects,
            "",
            "restricted_evidence_ref",
            &self.restricted_evidence_ref,
        );
        if !(30..=730).contains(&self.review_period_days) {
            defects.push(SupplierDefect::field(
                "",
                "review_period_days",
                "the review period must be between 30 and 730 days",
            ));
        }
        if self.status == RegisterStatus::Approved && self.last_reviewed_on.is_none() {
            defects.push(SupplierDefect::field(
                "",
                "last_reviewed_on",
                "an approved register needs the date of its last review",
            ));
        }

        let mut present: HashSet<SupplierCategory> = HashSet::new();
        let mut seen: HashSet<&str> = HashSet::new();
        for supplier in &self.suppliers {
            present.insert(supplier.category);
            if seen.contains(supplier.id.as_str()) {
                defects.push(SupplierDefect::field(
                    &supplier.id,
                    "id",
                    "supplier aliases must be unique in the register",
                ));
            } else {
                seen.insert(&supplier.id);
            }
            defects.extend(supplier.validate());
        }

        for category in SupplierCategory::REQUIRED {
            if !present.contains(&category) {
                defects.push(SupplierDefect::field(
                    "",
                    "suppliers",
                    &format!(
                        "no representative integration recorded for category '{}'",
                        category.as_str()
                    ),
                ));
            }
        }

        if let Some(exercise) = &self.offboarding {
            defects.extend(exercise.validate());
        }

        defects
    }

    pub fn is_valid(&self) -> bool {
        self.validate().is_empty()
    }

    /// True when the register itself has not been reviewed within its period.
    pub fn is_review_due(&self, as_of: NaiveDate) -> bool {
        self.last_reviewed_on.map_or(true, |last| {
            as_of.signed_duration_since(last).num_days() >= i64::from(self.review_period_days)
        })
    }

    /// Safe projection for dashboards and status pages. It intentionally omits
    /// organisation, supplier aliases, purposes, data, locations, contract
    /// terms and the restricted evidence reference.
    pub fn summarize(&self, as_of: NaiveDate) -> SupplierRegisterSummary {
        let mut by_category: BTreeMap<String, usize> = BTreeMap::new();
        let mut by_status: BTreeMap<String, usize> = BTreeMap::new();
        let mut assurance_due = 0usize;

        for supplier in &self.suppliers {
            *by_category
                .entry(supplier.category.as_str().to_string())
                .or_insert(0) += 1;
            *by_status
                .entry(supplier.status.as_str().to_string())
                .or_insert(0) += 1;
            if supplier.is_renewal_due(as_of) {
                assurance_due += 1;
            }
        }

        SupplierRegisterSummary {
            owner_role: self.owner_role.clone(),
            review_period_days: self.review_period_days,
            status: self.status,
            review_due: self.is_review_due(as_of),
            total_suppliers: self.suppliers.len(),
            by_category,
            by_status,
            assurance_due,
            defect_count: self.validate().len(),
            restricted_evidence_recorded: !self.restricted_evidence_ref.trim().is_empty(),
        }
    }
}

/// Aggregate projection that is safe to show outside the restricted register.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplierRegisterSummary {
    pub owner_role: String,
    pub review_period_days: u32,
    pub status: RegisterStatus,
    pub review_due: bool,
    pub total_suppliers: usize,
    pub by_category: BTreeMap<String, usize>,
    pub by_status: BTreeMap<String, usize>,
    pub assurance_due: usize,
    pub defect_count: usize,
    pub restricted_evidence_recorded: bool,
}

#[cfg(test)]
#[path = "supplier_tests.rs"]
mod tests;
