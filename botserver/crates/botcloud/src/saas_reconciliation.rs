//! Dry-run legacy ownership reconciliation and backfill planning (#4225).

use std::collections::{BTreeMap, HashMap};

use botbilling::commercial::{CommercialRefusal, CommercialRefusalCode};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
    Subscription,
    Quote,
    Invoice,
    PaymentMapping,
    XrmLink,
}

impl RecordKind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Subscription => "subscription",
            Self::Quote => "quote",
            Self::Invoice => "invoice",
            Self::PaymentMapping => "payment_mapping",
            Self::XrmLink => "xrm_link",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "subscription" => Some(Self::Subscription),
            "quote" => Some(Self::Quote),
            "invoice" => Some(Self::Invoice),
            "payment_mapping" => Some(Self::PaymentMapping),
            "xrm_link" => Some(Self::XrmLink),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MappingConfidence {
    Verified,
    Probable,
    Ambiguous,
}

impl MappingConfidence {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "verified" => Some(Self::Verified),
            "probable" => Some(Self::Probable),
            "ambiguous" => Some(Self::Ambiguous),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Probable => "probable",
            Self::Ambiguous => "ambiguous",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchLink {
    pub branch_id: Uuid,
    pub org_id: Uuid,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderAccountRef {
    pub installation_id: Uuid,
    pub provider_id: Uuid,
    pub customer_account_id: Uuid,
    pub customer_org_id: Uuid,
    pub customer_branch_id: Uuid,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacyCommercialRow {
    pub source_table: String,
    pub source_id: Uuid,
    pub kind: RecordKind,
    pub org_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    /// Contacts/e-mail matches found during discovery. More than one is
    /// ambiguous and must be reviewed, never guessed.
    pub candidate_branch_ids: Vec<Uuid>,
    pub legal_issuer_org_id: Option<Uuid>,
    pub historic_owner_org_id: Option<Uuid>,
    pub amount_minor: i64,
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacyOwnerMapping {
    pub installation_id: Uuid,
    pub source_table: String,
    pub source_id: Uuid,
    pub approved_provider_id: Uuid,
    pub approved_customer_account_id: Uuid,
    pub approved_by: Uuid,
    pub reason: String,
    pub confidence: MappingConfidence,
    pub status: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuarantineReason {
    MissingBranch,
    AmbiguousContact,
    AmbiguousSeller,
    OrphanBranch,
    ConflictingMapping,
    UnapprovedMapping,
    InactiveAccount,
    AmbiguousMappingConfidence,
}

impl QuarantineReason {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MissingBranch => "missing_branch",
            Self::AmbiguousContact => "ambiguous_contact",
            Self::AmbiguousSeller => "ambiguous_seller",
            Self::OrphanBranch => "orphan_branch",
            Self::ConflictingMapping => "conflicting_mapping",
            Self::UnapprovedMapping => "unapproved_mapping",
            Self::InactiveAccount => "inactive_account",
            Self::AmbiguousMappingConfidence => "ambiguous_mapping_confidence",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackfillAssignment {
    pub source_table: String,
    pub source_id: Uuid,
    pub kind: RecordKind,
    pub provider_id: Uuid,
    pub customer_account_id: Uuid,
    pub legal_issuer_org_id: Option<Uuid>,
    pub historic_owner_org_id: Option<Uuid>,
    pub confidence: MappingConfidence,
    pub amount_minor: i64,
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuarantineItem {
    pub source_table: String,
    pub source_id: Uuid,
    pub kind: RecordKind,
    pub reason: QuarantineReason,
    pub amount_minor: i64,
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrencyTotal {
    pub count: usize,
    pub amount_minor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconciliationCounts {
    pub total_rows: usize,
    pub assigned_rows: usize,
    pub quarantined_rows: usize,
    pub verified_rows: usize,
    pub probable_rows: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconciliationCursor {
    pub last_source_table: String,
    pub last_source_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconciliationReport {
    pub installation_id: Uuid,
    pub dry_run: bool,
    pub counts: ReconciliationCounts,
    pub assigned_totals_by_currency: BTreeMap<String, CurrencyTotal>,
    pub quarantined_totals_by_currency: BTreeMap<String, CurrencyTotal>,
    pub assignments: Vec<BackfillAssignment>,
    pub quarantine: Vec<QuarantineItem>,
    pub next_cursor: Option<ReconciliationCursor>,
    pub done: bool,
}

pub use crate::saas_reconciliation_batch::*;

fn mapping_key(table: &str, id: Uuid) -> (String, Uuid) {
    (table.to_string(), id)
}

fn account_for_row<'a>(
    installation_id: Uuid,
    branch_id: Uuid,
    accounts: &'a [ProviderAccountRef],
) -> Vec<&'a ProviderAccountRef> {
    let mut matches: Vec<&ProviderAccountRef> = accounts
        .iter()
        .filter(|a| {
            a.installation_id == installation_id
                && a.customer_branch_id == branch_id
                && a.active
        })
        .collect();
    matches.sort_by_key(|a| (a.provider_id, a.customer_account_id));
    matches
}

fn classify_row(
    installation_id: Uuid,
    row: &LegacyCommercialRow,
    mapping: Option<&LegacyOwnerMapping>,
    branches: &HashMap<Uuid, BranchLink>,
    accounts: &[ProviderAccountRef],
) -> Result<BackfillAssignment, QuarantineReason> {
    if row.candidate_branch_ids.len() > 1 {
        return Err(QuarantineReason::AmbiguousContact);
    }
    let Some(branch_id) = row.branch_id.filter(|id| !id.is_nil()) else {
        return Err(QuarantineReason::MissingBranch);
    };
    let Some(branch) = branches.get(&branch_id) else {
        return Err(QuarantineReason::OrphanBranch);
    };
    if !branch.active {
        return Err(QuarantineReason::OrphanBranch);
    }
    if let Some(org_id) = row.org_id {
        if org_id != branch.org_id {
            return Err(QuarantineReason::ConflictingMapping);
        }
    }

    if let Some(mapping) = mapping {
        if mapping.installation_id != installation_id {
            return Err(QuarantineReason::ConflictingMapping);
        }
        if mapping.approved_by.is_nil() || mapping.reason.trim().is_empty() {
            return Err(QuarantineReason::UnapprovedMapping);
        }
        if mapping.status == "rejected" {
            return Err(QuarantineReason::UnapprovedMapping);
        }
        if mapping.confidence == MappingConfidence::Ambiguous || mapping.status == "ambiguous" {
            return Err(QuarantineReason::AmbiguousMappingConfidence);
        }
        let Some(account) = accounts.iter().find(|a| {
            a.installation_id == installation_id
                && a.customer_account_id == mapping.approved_customer_account_id
        }) else {
            return Err(QuarantineReason::ConflictingMapping);
        };
        if account.provider_id != mapping.approved_provider_id {
            return Err(QuarantineReason::ConflictingMapping);
        }
        if !account.active {
            return Err(QuarantineReason::InactiveAccount);
        }
        if account.customer_branch_id != branch_id || account.customer_org_id != branch.org_id {
            return Err(QuarantineReason::ConflictingMapping);
        }
        return Ok(BackfillAssignment {
            source_table: row.source_table.clone(),
            source_id: row.source_id,
            kind: row.kind,
            provider_id: account.provider_id,
            customer_account_id: account.customer_account_id,
            legal_issuer_org_id: row.legal_issuer_org_id.or(row.org_id),
            historic_owner_org_id: row.historic_owner_org_id.or(row.org_id),
            confidence: mapping.confidence,
            amount_minor: row.amount_minor,
            currency: row.currency.to_ascii_uppercase(),
        });
    }

    let matches = account_for_row(installation_id, branch_id, accounts);
    match matches.len() {
        0 => Err(QuarantineReason::OrphanBranch),
        1 => {
            let account = matches[0];
            Ok(BackfillAssignment {
                source_table: row.source_table.clone(),
                source_id: row.source_id,
                kind: row.kind,
                provider_id: account.provider_id,
                customer_account_id: account.customer_account_id,
                legal_issuer_org_id: row.legal_issuer_org_id.or(row.org_id),
                historic_owner_org_id: row.historic_owner_org_id.or(row.org_id),
                confidence: MappingConfidence::Probable,
                amount_minor: row.amount_minor,
                currency: row.currency.to_ascii_uppercase(),
            })
        }
        _ => Err(QuarantineReason::AmbiguousSeller),
    }
}

/// Builds a deterministic dry-run report; never writes data.
pub fn plan_reconciliation(
    installation_id: Uuid,
    rows: &[LegacyCommercialRow],
    mappings: &[LegacyOwnerMapping],
    branches: &[BranchLink],
    accounts: &[ProviderAccountRef],
    after: Option<&ReconciliationCursor>,
    limit: Option<usize>,
) -> ReconciliationReport {
    let branch_map: HashMap<Uuid, BranchLink> = branches
        .iter()
        .map(|b| (b.branch_id, b.clone()))
        .collect();
    let mapping_map: HashMap<(String, Uuid), &LegacyOwnerMapping> = mappings
        .iter()
        .map(|m| (mapping_key(&m.source_table, m.source_id), m))
        .collect();

    let mut sorted: Vec<LegacyCommercialRow> = rows.to_vec();
    sorted.sort_by(|a, b| {
        a.source_table
            .cmp(&b.source_table)
            .then_with(|| a.source_id.cmp(&b.source_id))
    });
    let total_rows_all = sorted.len();
    let start = match after {
        Some(cursor) => sorted
            .iter()
            .position(|r| {
                (r.source_table.as_str(), r.source_id)
                    > (cursor.last_source_table.as_str(), cursor.last_source_id)
            })
            .unwrap_or(sorted.len()),
        None => 0,
    };
    let bounded = limit.unwrap_or(usize::MAX).max(1);
    let page: Vec<LegacyCommercialRow> = sorted.into_iter().skip(start).take(bounded).collect();
    let done = start + page.len() >= total_rows_all;

    let mut assignments = Vec::new();
    let mut quarantine = Vec::new();
    let mut assigned_totals: BTreeMap<String, CurrencyTotal> = BTreeMap::new();
    let mut quarantined_totals: BTreeMap<String, CurrencyTotal> = BTreeMap::new();
    for row in &page {
        let mapping = mapping_map
            .get(&mapping_key(&row.source_table, row.source_id))
            .copied();
        match classify_row(installation_id, row, mapping, &branch_map, accounts) {
            Ok(assignment) => {
                let entry = assigned_totals
                    .entry(assignment.currency.clone())
                    .or_insert(CurrencyTotal { count: 0, amount_minor: 0 });
                entry.count += 1;
                entry.amount_minor += assignment.amount_minor;
                assignments.push(assignment);
            }
            Err(reason) => {
                let currency = row.currency.to_ascii_uppercase();
                let entry = quarantined_totals
                    .entry(currency.clone())
                    .or_insert(CurrencyTotal { count: 0, amount_minor: 0 });
                entry.count += 1;
                entry.amount_minor += row.amount_minor;
                quarantine.push(QuarantineItem {
                    source_table: row.source_table.clone(),
                    source_id: row.source_id,
                    kind: row.kind,
                    reason,
                    amount_minor: row.amount_minor,
                    currency,
                });
            }
        }
    }
    let verified_rows = assignments
        .iter()
        .filter(|a| a.confidence == MappingConfidence::Verified)
        .count();
    let probable_rows = assignments
        .iter()
        .filter(|a| a.confidence == MappingConfidence::Probable)
        .count();
    let next_cursor = if done {
        None
    } else {
        page.last().map(|row| ReconciliationCursor {
            last_source_table: row.source_table.clone(),
            last_source_id: row.source_id,
        })
    };
    ReconciliationReport {
        installation_id,
        dry_run: true,
        counts: ReconciliationCounts {
            total_rows: total_rows_all,
            assigned_rows: assignments.len(),
            quarantined_rows: quarantine.len(),
            verified_rows,
            probable_rows,
        },
        assigned_totals_by_currency: assigned_totals,
        quarantined_totals_by_currency: quarantined_totals,
        assignments,
        quarantine,
        next_cursor,
        done,
    }
}

/// Multi-seller writes stay disabled until the review queue is clear.
pub fn can_enable_multi_seller(report: &ReconciliationReport) -> Result<(), CommercialRefusal> {
    can_enable_multi_seller_counts(
        report.counts.total_rows,
        report.assignments.len(),
        report.quarantine.len(),
    )
}

/// Count-based gate shared by the dry-run planner and the persisted DB gate.
pub fn can_enable_multi_seller_counts(
    total_rows: usize,
    assigned_rows: usize,
    quarantined_rows: usize,
) -> Result<(), CommercialRefusal> {
    if quarantined_rows > 0 {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::AmbiguousOwnership,
            format!(
                "{quarantined_rows} legacy row(s) remain quarantined for review."
            ),
        ));
    }
    if total_rows != assigned_rows {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "Reconciliation counts do not match assigned rows.",
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "saas_reconciliation_tests.rs"]
mod saas_reconciliation_tests;
