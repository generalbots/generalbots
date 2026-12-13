//! Supplier assurance and data-boundary register derived from the connector
//! registry (#3585).
//!
//! ISO/IEC 27001:2022 A.5.19–A.5.23 asks the organisation to know, for every
//! external service, what the service is for, which data may cross the
//! boundary, where the credentials live, which assurance was obtained and when
//! the review is due again.
//!
//! The register is **derived**: [`definitions`] is matched against
//! [`crate::registry::registered_kinds`] when the report is built. A connector
//! that exists without a declared boundary appears as an uncovered supplier,
//! and a boundary whose connector is gone appears as an orphan, so the
//! register can never drift silently from the code that actually syncs data.
//!
//! Privacy boundary: a record carries an internal supplier *class* and a
//! restricted evidence reference, never a legal name, account identifier or
//! contract number. The report exposes counts, references and status only.
//!
//! Nothing here contacts a provider or changes access. It records the
//! assurance evidence an operator obtained and the review date that evidence
//! implies.

use std::collections::HashMap;

use chrono::{Days, NaiveDate};
use serde::Serialize;

use crate::registry::registered_kinds;

/// ISO/IEC 27001:2022 Annex A supplier controls carried by every boundary.
pub const ISO_SUPPLIER_CONTROLS: [&str; 5] = [
    "A.5.19 information security in supplier relationships",
    "A.5.20 addressing information security within supplier agreements",
    "A.5.21 managing information security in the ICT supply chain",
    "A.5.22 monitoring, review and change management of supplier services",
    "A.5.23 information security for use of cloud services",
];

/// Direction of the data flow across the supplier boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BoundaryDirection {
    /// The platform reads from the supplier; it never writes content back.
    Inbound,
    /// The platform reads and writes content at the supplier.
    Bidirectional,
}

impl BoundaryDirection {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Inbound => "inbound",
            Self::Bidirectional => "bidirectional",
        }
    }
}

/// Assurance state of one supplier. `NotAssessed` is the honest default: no
/// record exists until an operator files one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AssuranceStatus {
    NotAssessed,
    Pending,
    Assessed,
    Attested,
    Expired,
}

impl AssuranceStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotAssessed => "not_assessed",
            Self::Pending => "pending",
            Self::Assessed => "assessed",
            Self::Attested => "attested",
            Self::Expired => "expired",
        }
    }

    /// True when the status reflects evidence that is still usable.
    pub const fn is_assured(self) -> bool {
        matches!(self, Self::Assessed | Self::Attested)
    }
}

/// The declared boundary for one connector kind. All values are static
/// control statements; no runtime connection data is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SupplierBoundary {
    /// Connector kind from [`crate::registry`] (`chat`, `mail`, `drive`).
    pub kind: &'static str,
    /// Supplier class, not the provider's legal name.
    pub supplier_class: &'static str,
    /// Service the connector consumes.
    pub service: &'static str,
    /// Business purpose of the connection.
    pub purpose: &'static str,
    pub direction: BoundaryDirection,
    /// Data categories allowed to cross the boundary.
    pub data_categories: &'static [&'static str],
    /// Highest sensitivity of the allowed data.
    pub data_classification: &'static str,
    /// Where the connector credential is stored and when it is resolved.
    pub credential_storage: &'static str,
    /// Processing location. The operator chooses the endpoint, so the register
    /// does not assume a region it cannot verify.
    pub processing_location: &'static str,
    /// Assurance evidence the operator must obtain before approval.
    pub required_assurance: &'static [&'static str],
    pub iso_controls: &'static [&'static str],
    /// Maximum age of the assurance evidence, in days.
    pub review_interval_days: u32,
}

const CHAT_BOUNDARY: SupplierBoundary = SupplierBoundary {
    kind: "chat",
    supplier_class: "external chat platform",
    service: "chat channels and messages",
    purpose: "permissioned search over channels the bot is allowed to read",
    direction: BoundaryDirection::Inbound,
    data_categories: &[
        "channel message content",
        "channel membership",
        "message timestamps",
        "access control entries",
        "sync cursor",
    ],
    data_classification: "confidential",
    credential_storage: "Vault KV v2; resolved immediately before a sync",
    processing_location: "operator-configured endpoint; the register assumes no region",
    required_assurance: &[
        "signed data processing agreement",
        "security questionnaire",
        "subprocessor list review",
        "access-control attestation",
    ],
    iso_controls: &ISO_SUPPLIER_CONTROLS,
    review_interval_days: 365,
};

const MAIL_BOUNDARY: SupplierBoundary = SupplierBoundary {
    kind: "mail",
    supplier_class: "external mail provider",
    service: "mail folders and messages",
    purpose: "permissioned search over mailboxes the bot is allowed to read",
    direction: BoundaryDirection::Inbound,
    data_categories: &[
        "message content",
        "mailbox membership",
        "message timestamps",
        "access control entries",
        "sync cursor",
    ],
    data_classification: "confidential",
    credential_storage: "Vault KV v2; resolved immediately before a sync",
    processing_location: "operator-configured endpoint; the register assumes no region",
    required_assurance: &[
        "signed data processing agreement",
        "security questionnaire",
        "subprocessor list review",
        "message-retention terms",
    ],
    iso_controls: &ISO_SUPPLIER_CONTROLS,
    review_interval_days: 365,
};

const DRIVE_BOUNDARY: SupplierBoundary = SupplierBoundary {
    kind: "drive",
    supplier_class: "external document storage provider",
    service: "drives, folders and files",
    purpose: "permissioned search over documents the bot is allowed to read",
    direction: BoundaryDirection::Inbound,
    data_categories: &[
        "file content",
        "file metadata",
        "sharing permissions",
        "access control entries",
        "sync cursor",
    ],
    data_classification: "confidential",
    credential_storage: "Vault KV v2; resolved immediately before a sync",
    processing_location: "operator-configured endpoint; the register assumes no region",
    required_assurance: &[
        "signed data processing agreement",
        "security questionnaire",
        "subprocessor list review",
        "encryption-at-rest attestation",
    ],
    iso_controls: &ISO_SUPPLIER_CONTROLS,
    review_interval_days: 365,
};

const DEFINITIONS: [SupplierBoundary; 3] = [CHAT_BOUNDARY, MAIL_BOUNDARY, DRIVE_BOUNDARY];

/// Every declared boundary. Callers read it through [`report`] so the result
/// is always reconciled against the connectors actually registered.
pub fn definitions() -> &'static [SupplierBoundary] {
    &DEFINITIONS
}

/// The boundary declared for one connector kind.
pub fn definition_for(kind: &str) -> Option<&'static SupplierBoundary> {
    DEFINITIONS.iter().find(|boundary| boundary.kind == kind)
}

/// One recorded assurance review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AssuranceRecord {
    pub kind: String,
    pub status: AssuranceStatus,
    /// Restricted evidence reference (private repository path or ticket).
    pub evidence_ref: String,
    pub reviewer_role: String,
    pub reviewed_on: NaiveDate,
    pub next_review_on: NaiveDate,
}

/// In-memory assurance ledger used by the report and by offline tests.
#[derive(Debug, Clone, Default)]
pub struct SupplierAssuranceLedger {
    records: HashMap<String, AssuranceRecord>,
}

impl SupplierAssuranceLedger {
    pub fn new() -> Self {
        Self {
            records: HashMap::new(),
        }
    }

    /// File an assurance review for a connector that has a declared boundary.
    /// The next review date is derived from the boundary's interval; the
    /// caller cannot shorten or extend it per record.
    pub fn record(
        &mut self,
        kind: &str,
        status: AssuranceStatus,
        evidence_ref: &str,
        reviewer_role: &str,
        reviewed_on: NaiveDate,
    ) -> Result<AssuranceRecord, String> {
        let boundary = definition_for(kind)
            .ok_or_else(|| format!("No supplier boundary is declared for connector '{kind}'"))?;
        if status == AssuranceStatus::NotAssessed {
            return Err("A recorded assurance cannot be 'not_assessed'".to_string());
        }
        if evidence_ref.trim().is_empty() {
            return Err("Assurance evidence reference cannot be empty".to_string());
        }
        if reviewer_role.trim().is_empty() {
            return Err("The assurance reviewer role cannot be empty".to_string());
        }
        let interval = Days::new(u64::from(boundary.review_interval_days));
        let next_review_on = reviewed_on
            .checked_add_days(interval)
            .ok_or_else(|| "The next review date overflows".to_string())?;

        let record = AssuranceRecord {
            kind: kind.to_string(),
            status,
            evidence_ref: evidence_ref.trim().to_string(),
            reviewer_role: reviewer_role.trim().to_string(),
            reviewed_on,
            next_review_on,
        };
        self.records.insert(kind.to_string(), record.clone());
        Ok(record)
    }

    /// The recorded review, if any.
    pub fn get(&self, kind: &str) -> Option<&AssuranceRecord> {
        self.records.get(kind)
    }

    /// The status an assessor should see on `as_of`.
    pub fn status_for(&self, kind: &str, as_of: NaiveDate) -> AssuranceStatus {
        match self.records.get(kind) {
            None => AssuranceStatus::NotAssessed,
            Some(record) if record.next_review_on <= as_of => AssuranceStatus::Expired,
            Some(record) => record.status,
        }
    }

    /// True when the recorded evidence has reached its review date.
    pub fn is_renewal_due(&self, kind: &str, as_of: NaiveDate) -> bool {
        self.records
            .get(kind)
            .is_some_and(|record| record.next_review_on <= as_of)
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
}

/// One supplier in the report: its declared boundary plus current assurance.
#[derive(Debug, Clone, Serialize)]
pub struct SupplierBoundaryStatus {
    pub boundary: &'static SupplierBoundary,
    pub assurance: AssuranceStatus,
    pub renewal_due: bool,
    pub evidence_recorded: bool,
    pub next_review_on: Option<NaiveDate>,
}

/// Drift between the connector registry and the declared boundaries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BoundaryGaps {
    /// Registered connectors with no declared boundary.
    pub uncovered_kinds: Vec<String>,
    /// Declared boundaries whose connector is no longer registered.
    pub orphan_definitions: Vec<&'static str>,
}

/// Reconcile a caller-supplied connector list against [`definitions`].
///
/// This is pure so the drift rules can be tested with synthetic registries,
/// including connectors that this build does not ship.
pub fn gaps_for(kinds: &[&str]) -> BoundaryGaps {
    let mut uncovered_kinds = Vec::new();
    for kind in kinds {
        if !DEFINITIONS.iter().any(|boundary| boundary.kind == *kind) {
            uncovered_kinds.push((*kind).to_string());
        }
    }
    let mut orphan_definitions = Vec::new();
    for boundary in &DEFINITIONS {
        if !kinds.contains(&boundary.kind) {
            orphan_definitions.push(boundary.kind);
        }
    }
    uncovered_kinds.sort();
    orphan_definitions.sort_unstable();
    BoundaryGaps {
        uncovered_kinds,
        orphan_definitions,
    }
}

/// Coverage of one ISO supplier control across the registered suppliers.
#[derive(Debug, Clone, Serialize)]
pub struct BoundaryControlCoverage {
    pub control: &'static str,
    pub suppliers: usize,
    pub assured: usize,
    pub coverage_percent: f64,
}

/// Offline supplier-boundary and assurance report.
#[derive(Debug, Clone, Serialize)]
pub struct SupplierBoundaryReport {
    pub generated_on: NaiveDate,
    pub registered_kinds: Vec<String>,
    pub suppliers: Vec<SupplierBoundaryStatus>,
    pub uncovered_kinds: Vec<String>,
    pub orphan_definitions: Vec<&'static str>,
    pub not_assessed: usize,
    pub pending: usize,
    pub assured: usize,
    pub expired: usize,
    pub renewal_due: usize,
    pub control_coverage: Vec<BoundaryControlCoverage>,
}

/// Build the report from the connectors actually registered in this build.
pub fn report(ledger: &SupplierAssuranceLedger, as_of: NaiveDate) -> SupplierBoundaryReport {
    let kinds = registered_kinds();
    let gaps = gaps_for(&kinds);

    let suppliers: Vec<SupplierBoundaryStatus> = kinds
        .iter()
        .filter_map(|kind| definition_for(kind))
        .map(|boundary| {
            let assurance = ledger.status_for(boundary.kind, as_of);
            SupplierBoundaryStatus {
                boundary,
                assurance,
                renewal_due: ledger.is_renewal_due(boundary.kind, as_of),
                evidence_recorded: ledger.get(boundary.kind).is_some(),
                next_review_on: ledger
                    .get(boundary.kind)
                    .map(|record| record.next_review_on),
            }
        })
        .collect();

    let not_assessed = suppliers
        .iter()
        .filter(|supplier| supplier.assurance == AssuranceStatus::NotAssessed)
        .count();
    let pending = suppliers
        .iter()
        .filter(|supplier| supplier.assurance == AssuranceStatus::Pending)
        .count();
    let assured = suppliers
        .iter()
        .filter(|supplier| supplier.assurance.is_assured())
        .count();
    let expired = suppliers
        .iter()
        .filter(|supplier| supplier.assurance == AssuranceStatus::Expired)
        .count();
    let renewal_due = suppliers
        .iter()
        .filter(|supplier| supplier.renewal_due)
        .count();

    let control_coverage = ISO_SUPPLIER_CONTROLS
        .iter()
        .map(|control| {
            let carrying: Vec<&SupplierBoundaryStatus> = suppliers
                .iter()
                .filter(|supplier| supplier.boundary.iso_controls.contains(control))
                .collect();
            let assured = carrying
                .iter()
                .filter(|supplier| supplier.assurance.is_assured())
                .count();
            let total = carrying.len();
            BoundaryControlCoverage {
                control: *control,
                suppliers: total,
                assured,
                coverage_percent: if total == 0 {
                    0.0
                } else {
                    (assured as f64 / total as f64) * 100.0
                },
            }
        })
        .collect();

    SupplierBoundaryReport {
        generated_on: as_of,
        registered_kinds: kinds.into_iter().map(str::to_string).collect(),
        suppliers,
        uncovered_kinds: gaps.uncovered_kinds,
        orphan_definitions: gaps.orphan_definitions,
        not_assessed,
        pending,
        assured,
        expired,
        renewal_due,
        control_coverage,
    }
}

#[cfg(test)]
#[path = "supplier_boundary_tests.rs"]
mod tests;
