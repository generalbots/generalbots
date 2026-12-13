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

const CLOUD: AuditBoundary = AuditBoundary {
    edition: "cloud",
    product_profile: ".product",
    matrix_tier: "cloud",
    release_inventory: &[
        "botserver-linux-x86_64",
        "generalbots-linux-x86_64.tar.gz",
        "MANIFEST.json",
        "SHA256SUMS",
    ],
    version_source: VERSION_SOURCE,
    audit_owner: "General Bots platform operations for the hosted workspace",
    reviewer: "the customer's compliance administrator, scoped to its own tenant",
    owner_role: "security lead",
    systems: &[
        "botserver API and its handler crates",
        "botui suite, cloud and login surfaces",
        "Drive object storage",
        "PostgreSQL database",
        "Vault secret store",
        "directory identity service",
        "cache service",
        "vector database",
        "mail service when configured",
        "model gateway when configured",
    ],
    responsibilities: &[
        responsibility(
            "tenant isolation and the hosted control plane",
            ResponsibilityParty::Operator,
            "branch scope and the tenant isolation regression suite",
        ),
        responsibility(
            "audit trail storage, review and export",
            ResponsibilityParty::Operator,
            "hash-chained security decision audit store and the compliance review UI",
        ),
        responsibility(
            "authentication, session issue and revocation",
            ResponsibilityParty::Operator,
            "JWT verifier, session store and logout revocation",
        ),
        responsibility(
            "role assignment and user lifecycle inside the tenant",
            ResponsibilityParty::Customer,
            "RBAC route table and the tenant administration screens",
        ),
        responsibility(
            "data classification and retention choices for tenant content",
            ResponsibilityParty::Customer,
            "tenant policy; the product provides no per-data-type retention default",
        ),
        responsibility(
            "identity federation",
            ResponsibilityParty::Supplier,
            "directory supplier assurance record",
        ),
        responsibility(
            "model inference for hosted assistants",
            ResponsibilityParty::Supplier,
            "model supplier assurance record",
        ),
    ],
    in_scope: &[
        "authentication and session revocation",
        "tenant-scoped administrative changes (roles, groups, settings)",
        "credential and webhook lifecycle (create, rotate, revoke)",
        "privileged data access and connector search",
        "security exceptions with an owner and expiry",
        "release provenance for the deployed build",
    ],
    out_of_scope: &[
        "activity on the customer's own devices outside the hosted workspace",
        "content of documents, mail and messages (only the action is recorded)",
        "the cloud provider's hypervisor and network telemetry (contract dependency)",
    ],
    retention_days: 365,
    review_period_days: 365,
    restricted_evidence_ref: "restricted://assurance/scope/cloud",
    status: BoundaryStatus::InReview,
    claim: "The hosted edition records administrative and security events for each tenant; it does not store the content of the records an action touched.",
};

const DESKTOP: AuditBoundary = AuditBoundary {
    edition: "desktop",
    product_profile: ".product.gblite",
    matrix_tier: "gblite",
    release_inventory: &[
        "generalbots.exe",
        "generalbots-<version>-setup.exe",
        "generalbots-<version>.msi",
        "SHA256SUMS-windows.txt",
    ],
    version_source: VERSION_SOURCE,
    audit_owner: "the local operator of the installed application",
    reviewer: "the local operator (single-user installation)",
    owner_role: "desktop release manager",
    systems: &[
        "botserver sidecar and its local API",
        "botui desktop shell",
        "local Drive object storage",
        "local PostgreSQL database",
        "the local model runtime when configured",
    ],
    responsibilities: &[
        responsibility(
            "local database, Drive storage and sidecar lifecycle",
            ResponsibilityParty::Operator,
            "sidecar health checks and the local storage paths",
        ),
        responsibility(
            "local sign-in, password changes and RBAC",
            ResponsibilityParty::Operator,
            "local administrator record and the auth middleware",
        ),
        responsibility(
            "the Windows host, its patches and disk encryption",
            ResponsibilityParty::Customer,
            "deployment policy; the product does not encrypt the disk",
        ),
        responsibility(
            "model inference when a hosted model is configured",
            ResponsibilityParty::Supplier,
            "model supplier assurance record",
        ),
        responsibility(
            "mail delivery when an external mail account is configured",
            ResponsibilityParty::Supplier,
            "mail supplier assurance record",
        ),
    ],
    in_scope: &[
        "local authentication and password changes",
        "local settings and integration changes",
        "document and Drive actions performed on this machine",
        "security exceptions with an owner and expiry",
    ],
    out_of_scope: &[
        "tenant signup, billing and other cloud-only administration",
        "cross-tenant administration (the edition has no tenants)",
        "platform review of the local trail (no platform operator exists in this edition)",
    ],
    retention_days: 180,
    review_period_days: 365,
    restricted_evidence_ref: "restricted://assurance/scope/desktop",
    status: BoundaryStatus::InReview,
    claim: "The desktop edition keeps its audit trail on the machine it runs on; the local operator is the audit owner.",
};

const OS: AuditBoundary = AuditBoundary {
    edition: "os",
    product_profile: ".product.desktop-local",
    matrix_tier: "desktop-local",
    release_inventory: &[
        "generalbots-linux-x86_64",
        "generalbots-<version>-linux-x86_64.deb",
        "generalbots-<version>-macos-<arch>.dmg",
        "generalbots-os.iso.zst.*.part",
        "SHA256SUMS-os",
    ],
    version_source: VERSION_SOURCE,
    audit_owner: "the owner of the appliance image",
    reviewer: "the device owner or the operator who provisioned the image",
    owner_role: "appliance owner",
    systems: &[
        "botserver sidecar on the appliance image",
        "botui suite shell",
        "local Drive object storage",
        "local PostgreSQL database",
        "the signed appliance image and update path",
        "the local model runtime when configured",
    ],
    responsibilities: &[
        responsibility(
            "the appliance image, boot chain and update path",
            ResponsibilityParty::Operator,
            "desktop-os-hardening workflow and the signed release manifest",
        ),
        responsibility(
            "local sign-in, session and device configuration",
            ResponsibilityParty::Operator,
            "auth middleware and the local administrator record",
        ),
        responsibility(
            "physical custody, disk encryption and device disposal",
            ResponsibilityParty::Customer,
            "deployment policy; the product does not encrypt the disk",
        ),
        responsibility(
            "bundled third-party services and their upstream fixes",
            ResponsibilityParty::Supplier,
            "3rdparty.toml pins and LICENSES-desktop.md",
        ),
        responsibility(
            "model inference when a hosted model is configured",
            ResponsibilityParty::Supplier,
            "model supplier assurance record",
        ),
    ],
    in_scope: &[
        "local sign-in and session events",
        "configuration changes made through the shell",
        "security exceptions with an owner and expiry",
    ],
    out_of_scope: &[
        "hosted multi-tenant administration",
        "cloud billing and subscription events",
        "central collection of the local trail (the image has no platform operator)",
    ],
    retention_days: 180,
    review_period_days: 365,
    restricted_evidence_ref: "restricted://assurance/scope/os",
    status: BoundaryStatus::InReview,
    claim: "The appliance edition records local security events for the device owner; it does not provide a hosted, centrally reviewed trail.",
};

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
