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
//! The endpoint `GET /api/compliance/audit-boundary` returns this table, and
//! `/api/compliance/audit-boundary?edition=cloud` narrows it to one edition.

use axum::{extract::Query, Json};
use serde::Serialize;
use std::collections::HashMap;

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
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "cloud" => Some(Self::Cloud),
            "desktop" | "desktop-local" | "gbgov" | "gblite" => Some(Self::Desktop),
            "os" | "appliance" => Some(Self::Os),
            _ => None,
        }
    }
}

/// One edition's audit boundary and accountable owner.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AuditBoundary {
    /// Stable edition identifier (`cloud`, `desktop`, `os`).
    pub edition: &'static str,
    /// Who runs the service and therefore owns the trail.
    pub audit_owner: &'static str,
    /// Who may review and export it.
    pub reviewer: &'static str,
    /// Events this edition records and can evidence.
    pub in_scope: &'static [&'static str],
    /// Events this edition explicitly does **not** claim.
    pub out_of_scope: &'static [&'static str],
    /// Minimum retention for the edition's environment.
    pub retention_days: u32,
    /// One sentence a customer-facing claim may repeat verbatim.
    pub claim: &'static str,
}

const CLOUD: AuditBoundary = AuditBoundary {
    edition: "cloud",
    audit_owner: "General Bots platform operations for the hosted workspace",
    reviewer: "the customer's compliance administrator, scoped to its own tenant",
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
        "the cloud provider's hypervisor and network telemetry",
    ],
    retention_days: 365,
    claim: "The hosted edition records administrative and security events for each tenant; it does not store the content of the records an action touched.",
};

const DESKTOP: AuditBoundary = AuditBoundary {
    edition: "desktop",
    audit_owner: "the local operator of the installed application",
    reviewer: "the local operator (single-user installation)",
    in_scope: &[
        "local authentication and password changes",
        "local settings and integration changes",
        "document and Drive actions performed on this machine",
        "security exceptions with an owner and expiry",
    ],
    out_of_scope: &[
        "tenant signup, billing and other cloud-only administration",
        "cross-tenant administration (the edition has no tenants)",
        "platform review of the local trail",
    ],
    retention_days: 180,
    claim: "The desktop edition keeps its audit trail on the machine it runs on; the local operator is the audit owner.",
};

const OS: AuditBoundary = AuditBoundary {
    edition: "os",
    audit_owner: "the owner of the appliance image",
    reviewer: "the device owner or the operator who provisioned the image",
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
    claim: "The appliance edition records local security events for the device owner; it does not provide a hosted, centrally reviewed trail.",
};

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
/// for an edition the product does not ship.
pub async fn handle_audit_boundary(
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, ComplianceError> {
    let filter = params.get("edition").map(String::as_str);
    let boundaries = resolve(filter).ok_or_else(|| {
        ComplianceError::Validation(format!("unknown edition '{}'", filter.unwrap_or_default()))
    })?;
    Ok(Json(serde_json::json!({ "editions": boundaries })))
}

#[cfg(test)]
#[path = "audit_boundary_tests.rs"]
mod tests;
