//! Supplier record types and per-record validation.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::defect::{SupplierDefect, has_text, require_text};

/// External service categories that must have a representative in the register.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupplierCategory {
    Identity,
    Model,
    Mail,
    Storage,
    Payment,
    Telemetry,
}

impl SupplierCategory {
    /// One representative integration per category is required by the review.
    pub const REQUIRED: [Self; 6] = [
        Self::Identity,
        Self::Model,
        Self::Mail,
        Self::Storage,
        Self::Payment,
        Self::Telemetry,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Identity => "identity",
            Self::Model => "model",
            Self::Mail => "mail",
            Self::Storage => "storage",
            Self::Payment => "payment",
            Self::Telemetry => "telemetry",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "identity" | "idp" => Some(Self::Identity),
            "model" | "llm" => Some(Self::Model),
            "mail" | "email" => Some(Self::Mail),
            "storage" | "drive" => Some(Self::Storage),
            "payment" | "billing" => Some(Self::Payment),
            "telemetry" | "monitoring" => Some(Self::Telemetry),
            _ => None,
        }
    }
}

/// Highest sensitivity of the data allowed to cross the boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataClassification {
    Public,
    Internal,
    Confidential,
    Restricted,
}

impl DataClassification {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Internal => "internal",
            Self::Confidential => "confidential",
            Self::Restricted => "restricted",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "public" => Some(Self::Public),
            "internal" => Some(Self::Internal),
            "confidential" => Some(Self::Confidential),
            "restricted" => Some(Self::Restricted),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupplierStatus {
    Active,
    UnderReview,
    Restricted,
    Removed,
}

impl SupplierStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::UnderReview => "under_review",
            Self::Restricted => "restricted",
            Self::Removed => "removed",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "active" => Some(Self::Active),
            "under_review" | "under review" => Some(Self::UnderReview),
            "restricted" => Some(Self::Restricted),
            "removed" | "offboarded" => Some(Self::Removed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegisterStatus {
    Draft,
    InReview,
    Approved,
    Expired,
}

impl RegisterStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::InReview => "in_review",
            Self::Approved => "approved",
            Self::Expired => "expired",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "draft" => Some(Self::Draft),
            "in_review" | "in review" => Some(Self::InReview),
            "approved" => Some(Self::Approved),
            "expired" => Some(Self::Expired),
            _ => None,
        }
    }
}

/// Whether subprocessors were reviewed before the service was approved.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubprocessorReview {
    pub reviewed: bool,
    #[serde(default)]
    pub reviewed_on: Option<NaiveDate>,
    #[serde(default)]
    pub evidence_ref: Option<String>,
}

/// Last assurance review and its renewal date. `evidence_ref` is a pointer to
/// the restricted repository, never a copy of the provider's report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplierAssurance {
    #[serde(default)]
    pub assured_on: Option<NaiveDate>,
    #[serde(default)]
    pub expires_on: Option<NaiveDate>,
    pub reviewer_role: String,
    pub evidence_ref: String,
}

/// The permission the integration asks for, mapped to the business purpose it
/// actually serves. Both sides are required: a scope without a purpose is not
/// an approval.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionMapping {
    pub permission_requested: String,
    pub business_purpose: String,
}

/// Contract commitments that shape the data boundary and the exit path.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractCommitments {
    pub retention: String,
    pub deletion: String,
    pub incident_notice: String,
    pub service_continuity: String,
}

/// One external integration in the private register.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplierRecord {
    /// Internal alias, not the provider's legal name.
    pub id: String,
    pub category: SupplierCategory,
    pub purpose: String,
    pub classification: DataClassification,
    pub allowed_data: Vec<String>,
    #[serde(default)]
    pub processing_location: Option<String>,
    pub subprocessor_review: SubprocessorReview,
    pub assurance: SupplierAssurance,
    pub contract_owner_role: String,
    pub accountable_reviewer_role: String,
    pub exit_process: String,
    pub permission: PermissionMapping,
    pub commitments: ContractCommitments,
    pub status: SupplierStatus,
}

impl SupplierRecord {
    /// Assurance is due when the recorded expiry has been reached.
    pub fn is_renewal_due(&self, as_of: NaiveDate) -> bool {
        self.is_expiring_within(as_of, 0)
    }

    /// True when assurance expires within `days` (already-expired records also
    /// count, so a negative window is never silently ignored).
    pub fn is_expiring_within(&self, as_of: NaiveDate, days: i64) -> bool {
        self.assurance
            .expires_on
            .is_some_and(|expires| expires.signed_duration_since(as_of).num_days() <= days)
    }

    pub fn validate(&self) -> Vec<SupplierDefect> {
        let mut defects = Vec::new();

        require_text(&mut defects, &self.id, "id", &self.id);
        if !self.id.trim().is_empty()
            && !self
                .id
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_')
        {
            defects.push(SupplierDefect::field(
                &self.id,
                "id",
                "supplier id must be a lower-case internal alias, not a provider name",
            ));
        }
        require_text(&mut defects, &self.id, "purpose", &self.purpose);
        require_text(
            &mut defects,
            &self.id,
            "contract_owner_role",
            &self.contract_owner_role,
        );
        require_text(
            &mut defects,
            &self.id,
            "accountable_reviewer_role",
            &self.accountable_reviewer_role,
        );
        require_text(&mut defects, &self.id, "exit_process", &self.exit_process);
        require_text(
            &mut defects,
            &self.id,
            "permission.permission_requested",
            &self.permission.permission_requested,
        );
        require_text(
            &mut defects,
            &self.id,
            "permission.business_purpose",
            &self.permission.business_purpose,
        );
        require_text(
            &mut defects,
            &self.id,
            "commitments.retention",
            &self.commitments.retention,
        );
        require_text(
            &mut defects,
            &self.id,
            "commitments.deletion",
            &self.commitments.deletion,
        );
        require_text(
            &mut defects,
            &self.id,
            "commitments.incident_notice",
            &self.commitments.incident_notice,
        );
        require_text(
            &mut defects,
            &self.id,
            "commitments.service_continuity",
            &self.commitments.service_continuity,
        );

        if self.allowed_data.is_empty() {
            defects.push(SupplierDefect::field(
                &self.id,
                "allowed_data",
                "at least one allowed data category must be recorded",
            ));
        }
        if self.allowed_data.iter().any(|item| item.trim().is_empty()) {
            defects.push(SupplierDefect::field(
                &self.id,
                "allowed_data",
                "allowed data entries must not be blank",
            ));
        }
        if self
            .processing_location
            .as_deref()
            .is_some_and(|location| location.trim().is_empty())
        {
            defects.push(SupplierDefect::field(
                &self.id,
                "processing_location",
                "a recorded processing location must not be blank",
            ));
        }

        if !self.subprocessor_review.reviewed {
            defects.push(SupplierDefect::field(
                &self.id,
                "subprocessor_review.reviewed",
                "subprocessors must be reviewed before the service is recorded",
            ));
        }
        if self.subprocessor_review.reviewed && self.subprocessor_review.reviewed_on.is_none() {
            defects.push(SupplierDefect::field(
                &self.id,
                "subprocessor_review.reviewed_on",
                "a completed subprocessor review needs a date",
            ));
        }
        if self.subprocessor_review.reviewed
            && !has_text(self.subprocessor_review.evidence_ref.as_deref())
        {
            defects.push(SupplierDefect::field(
                &self.id,
                "subprocessor_review.evidence_ref",
                "a completed subprocessor review needs a restricted evidence reference",
            ));
        }

        if self.assurance.assured_on.is_none() {
            defects.push(SupplierDefect::field(
                &self.id,
                "assurance.assured_on",
                "the last assurance date is required",
            ));
        }
        if self.assurance.expires_on.is_none() {
            defects.push(SupplierDefect::field(
                &self.id,
                "assurance.expires_on",
                "the assurance renewal date is required",
            ));
        }
        if let (Some(assured), Some(expires)) =
            (self.assurance.assured_on, self.assurance.expires_on)
        {
            if expires < assured {
                defects.push(SupplierDefect::field(
                    &self.id,
                    "assurance.expires_on",
                    "assurance cannot expire before it was obtained",
                ));
            }
        }
        require_text(
            &mut defects,
            &self.id,
            "assurance.reviewer_role",
            &self.assurance.reviewer_role,
        );
        require_text(
            &mut defects,
            &self.id,
            "assurance.evidence_ref",
            &self.assurance.evidence_ref,
        );

        defects
    }
}
