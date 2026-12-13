//! #3581 — ISO 27001 audit boundary and responsibility per edition.
//!
//! An audit trail is only evidence when its boundary is explicit. The same
//! binary ships as three products with different operators, so "we log
//! everything" is not a true statement for any of them:
//!
//! | Edition | Runs on | Audit owner |
//! |---------|---------|-------------|
//! | `cloud` | a platform operated by General Bots | the platform operator |
//! | `desktop` | one person's machine (Tauri app) | that local operator |
//! | `os` | the appliance image, no login shell | the device owner |
//!
//! This module is the single, machine-readable definition. It deliberately
//! does **not** claim events that the edition cannot observe: the desktop and
//! appliance images have no tenant signup, no cross-tenant admin API and no
//! platform operator to review the trail, so those rows stay outside their
//! boundary instead of being asserted in a customer-facing claim.
//!
//! Every edition also declares the systems inside the boundary, which
//! responsibilities stay internal and which belong to a supplier, and the
//! governance record an assessor asks for: owner role, review period,
//! restricted evidence reference and status. [`AuditBoundary::validate`] fails
//! closed when any of those is missing, and the handler refuses to serve a
//! boundary that has not declared them.
//!
//! The endpoint `GET /api/compliance/audit-boundary` returns this table, and
//! `/api/compliance/audit-boundary?edition=cloud` narrows it to one edition.
//! The portable export contract is `schemas/audit-boundary.schema.json`.

use axum::{extract::Query, Json};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

use crate::ComplianceError;

/// Product edition whose audit boundary is being described.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Edition {
    Cloud,
    Desktop,
    Os,
}

impl Edition {
    pub const ALL: [Self; 3] = [Self::Cloud, Self::Desktop, Self::Os];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cloud => "cloud",
            Self::Desktop => "desktop",
            Self::Os => "os",
        }
    }

    /// Parses the edition names the product configuration uses (`#1889`).
    ///
    /// `.product.gblite` declares `edition=desktop`; the Tauri and appliance
    /// profile `.product.desktop-local` declares `edition=os`. Profile aliases
    /// therefore resolve to the edition that profile declares.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "cloud" => Some(Self::Cloud),
            "desktop" | "gblite" | "gbgov" => Some(Self::Desktop),
            "os" | "appliance" | "desktop-local" => Some(Self::Os),
            _ => None,
        }
    }
}

/// Party accountable for a responsibility inside the boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResponsibilityParty {
    /// The party that runs the deployment.
    Operator,
    /// The organisation whose data or device is being protected.
    Customer,
    /// A third party that provides a service across the boundary.
    Supplier,
}

/// Whether the responsibility stays inside the edition or is delegated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResponsibilityOwner {
    Internal,
    Supplier,
}

impl ResponsibilityOwner {
    #[must_use]
    fn for_party(party: ResponsibilityParty) -> Self {
        match party {
            ResponsibilityParty::Supplier => Self::Supplier,
            ResponsibilityParty::Operator | ResponsibilityParty::Customer => Self::Internal,
        }
    }
}

/// One responsibility and the evidence that proves it is covered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Responsibility {
    /// Control area, for example "tenant isolation and the hosted control plane".
    pub area: &'static str,
    /// Party that carries the responsibility.
    pub party: ResponsibilityParty,
    /// Derived from `party`: operator/customer are internal, supplier is external.
    pub owner: ResponsibilityOwner,
    /// Repository authority or restricted evidence pointer.
    pub evidence: &'static str,
}

const fn responsibility(
    area: &'static str,
    party: ResponsibilityParty,
    evidence: &'static str,
) -> Responsibility {
    Responsibility {
        area,
        party,
        owner: ResponsibilityOwner::for_party(party),
        evidence,
    }
}

/// Review state of the private scope statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BoundaryStatus {
    Draft,
    InReview,
    Approved,
    Expired,
}

/// A declaration defect an assessor would raise before the boundary is used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryDefect {
    pub edition: &'static str,
    pub field: &'static str,
    pub message: String,
}

impl BoundaryDefect {
    fn new(edition: &'static str, field: &'static str, message: impl Into<String>) -> Self {
        Self {
            edition,
            field,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for BoundaryDefect {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} declares no usable {}: {}",
            self.edition, self.field, self.message
        )
    }
}

/// One edition's audit boundary and accountable owner.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AuditBoundary {
    /// Stable edition identifier (`cloud`, `desktop`, `os`).
    pub edition: &'static str,
    /// Product profile that implements the edition.
    pub product_profile: &'static str,
    /// Tier in `botserver/.product.matrix`.
    pub matrix_tier: &'static str,
    /// Release assets that carry this edition.
    pub release_inventory: &'static [&'static str],
    /// Where the deployed product version is resolved.
    pub version_source: &'static str,
    /// Who runs the service and therefore owns the trail.
    pub audit_owner: &'static str,
    /// Who may review and export it.
    pub reviewer: &'static str,
    /// Accountable role for the scope statement; never a person's name.
    pub owner_role: &'static str,
    /// Systems inside the boundary.
    pub systems: &'static [&'static str],
    /// Responsibilities kept internal or delegated to a supplier.
    pub responsibilities: &'static [Responsibility],
    /// Events this edition records and can evidence.
    pub in_scope: &'static [&'static str],
    /// Events this edition explicitly does **not** claim.
    pub out_of_scope: &'static [&'static str],
    /// Minimum retention for the edition's environment.
    pub retention_days: u32,
    /// Maximum days between reviews of this boundary.
    pub review_period_days: u32,
    /// Restricted evidence pointer for the private scope statement.
    pub restricted_evidence_ref: &'static str,
    /// Review state of the scope statement.
    pub status: BoundaryStatus,
    /// One sentence a customer-facing claim may repeat verbatim.
    pub claim: &'static str,
}

const VERSION_SOURCE: &str = "Cargo.toml workspace version and the release MANIFEST.json";

/// Events that require the scope statement to be reviewed again.
pub const REVIEW_TRIGGERS: [&str; 4] = [
    "a release tag that changes the deployed version",
    "a new supplier, data category or processing location",
    "a product-matrix change that moves an app between tiers",
    "a connector or workflow that changes the data flow",
];

mod data;

use data::{CLOUD, DESKTOP, OS};

impl AuditBoundary {
    /// Defects that make the declaration unusable for an assessment.
    #[must_use]
    pub fn validate(&self) -> Vec<BoundaryDefect> {
        let mut defects = Vec::new();
        let edition = self.edition;

        for (field, value) in [
            ("audit_owner", self.audit_owner),
            ("reviewer", self.reviewer),
            ("owner_role", self.owner_role),
            ("product_profile", self.product_profile),
            ("matrix_tier", self.matrix_tier),
            ("version_source", self.version_source),
            ("claim", self.claim),
        ] {
            if value.trim().is_empty() {
                defects.push(BoundaryDefect::new(edition, field, "value is required"));
            }
        }

        if self.systems.is_empty() {
            defects.push(BoundaryDefect::new(
                edition,
                "systems",
                "at least one in-scope system is required",
            ));
        }
        let mut systems = HashSet::new();
        for system in self.systems {
            if system.trim().is_empty() {
                defects.push(BoundaryDefect::new(
                    edition,
                    "systems",
                    "system names must not be blank",
                ));
            } else if !systems.insert(*system) {
                defects.push(BoundaryDefect::new(
                    edition,
                    "systems",
                    format!("duplicate system '{system}'"),
                ));
            }
        }

        if self.responsibilities.is_empty() {
            defects.push(BoundaryDefect::new(
                edition,
                "responsibilities",
                "at least one internal and one supplier responsibility are required",
            ));
        }
        let mut areas = HashSet::new();
        let mut internal = false;
        let mut supplier = false;
        for entry in self.responsibilities {
            if entry.area.trim().is_empty() {
                defects.push(BoundaryDefect::new(
                    edition,
                    "responsibilities.area",
                    "control area is required",
                ));
            } else if !areas.insert(entry.area) {
                defects.push(BoundaryDefect::new(
                    edition,
                    "responsibilities.area",
                    format!("duplicate control area '{}'", entry.area),
                ));
            }
            if entry.evidence.trim().is_empty() {
                defects.push(BoundaryDefect::new(
                    edition,
                    "responsibilities.evidence",
                    format!("evidence is required for '{}'", entry.area),
                ));
            }
            if entry.owner != ResponsibilityOwner::for_party(entry.party) {
                defects.push(BoundaryDefect::new(
                    edition,
                    "responsibilities.owner",
                    format!("owner disagrees with party for '{}'", entry.area),
                ));
            }
            match entry.owner {
                ResponsibilityOwner::Internal => internal = true,
                ResponsibilityOwner::Supplier => supplier = true,
            }
        }
        if !internal {
            defects.push(BoundaryDefect::new(
                edition,
                "responsibilities",
                "no internal responsibility is declared",
            ));
        }
        if !supplier {
            defects.push(BoundaryDefect::new(
                edition,
                "responsibilities",
                "no supplier responsibility is declared",
            ));
        }

        if self.release_inventory.is_empty() {
            defects.push(BoundaryDefect::new(
                edition,
                "release_inventory",
                "at least one release asset is required",
            ));
        }
        if self.release_inventory.iter().any(|asset| asset.trim().is_empty()) {
            defects.push(BoundaryDefect::new(
                edition,
                "release_inventory",
                "release asset names must not be blank",
            ));
        }

        if self.in_scope.is_empty() {
            defects.push(BoundaryDefect::new(
                edition,
                "in_scope",
                "at least one in-scope event is required",
            ));
        }
        if self.out_of_scope.is_empty() {
            defects.push(BoundaryDefect::new(
                edition,
                "out_of_scope",
                "at least one exclusion with a rationale is required",
            ));
        }
        let inside: HashSet<_> = self.in_scope.iter().copied().collect();
        for outside in self.out_of_scope {
            if inside.contains(outside) {
                defects.push(BoundaryDefect::new(
                    edition,
                    "out_of_scope",
                    format!("claims and excludes the same event: {outside}"),
                ));
            }
        }

        if self.retention_days == 0 {
            defects.push(BoundaryDefect::new(
                edition,
                "retention_days",
                "retention must be greater than zero",
            ));
        }
        if !(30..=730).contains(&self.review_period_days) {
            defects.push(BoundaryDefect::new(
                edition,
                "review_period_days",
                "review period must be between 30 and 730 days",
            ));
        }
        if !self.restricted_evidence_ref.starts_with("restricted://") {
            defects.push(BoundaryDefect::new(
                edition,
                "restricted_evidence_ref",
                "a restricted:// evidence pointer is required",
            ));
        }

        defects
    }

    /// `true` when [`Self::validate`] reports no defect.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.validate().is_empty()
    }
}

/// The boundary for one edition.
#[must_use]
pub fn for_edition(edition: Edition) -> &'static AuditBoundary {
    match edition {
        Edition::Cloud => &CLOUD,
        Edition::Desktop => &DESKTOP,
        Edition::Os => &OS,
    }
}

/// Every boundary, in stable edition order.
#[must_use]
pub fn all() -> Vec<&'static AuditBoundary> {
    Edition::ALL.into_iter().map(for_edition).collect()
}

/// Defects across every edition; empty means the table is complete.
#[must_use]
pub fn validate_all() -> Vec<BoundaryDefect> {
    all().into_iter()
        .flat_map(|boundary| boundary.validate())
        .collect()
}

/// Resolves an optional `?edition=` filter. An unknown name is `None` so the
/// handler can refuse it instead of silently returning the wrong boundary.
#[must_use]
pub fn resolve(filter: Option<&str>) -> Option<Vec<&'static AuditBoundary>> {
    match filter {
        None => Some(all()),
        Some(raw) if raw.trim().is_empty() => Some(all()),
        Some(raw) => Edition::parse(raw).map(|edition| vec![for_edition(edition)]),
    }
}

/// `GET /api/compliance/audit-boundary[?edition=cloud|desktop|os]`.
///
/// The table is static and contains no tenant data. An unknown edition is a
/// 400 rather than a silent fallback: a customer claim must never be produced
/// for an edition the product does not ship. A declared edition with a missing
/// system, responsibility or governance field is a 500: the boundary is not
/// usable evidence and must not be served as if it were complete.
pub async fn handle_audit_boundary(
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, ComplianceError> {
    let filter = params.get("edition").map(String::as_str);
    let boundaries = resolve(filter).ok_or_else(|| {
        ComplianceError::Validation(format!("unknown edition '{}'", filter.unwrap_or_default()))
    })?;
    if let Some(defect) = boundaries
        .iter()
        .flat_map(|boundary| boundary.validate())
        .next()
    {
        log::error!("audit boundary declaration rejected: {defect}");
        return Err(ComplianceError::Internal(
            "audit boundary declaration is incomplete".to_string(),
        ));
    }
    Ok(Json(serde_json::json!({
        "editions": boundaries,
        "review_triggers": REVIEW_TRIGGERS,
    })))
}

#[cfg(test)]
#[path = "audit_boundary_tests.rs"]
mod tests;
