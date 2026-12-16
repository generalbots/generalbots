//! Pure receipt reporting rules (#4390).
//!
//! A bank statement line, an allocated billing receipt and earned revenue are
//! different facts. This module sums only the authoritative confirmed billing
//! payment, keeps original currencies and branches separate, ignores bank
//! deposits/pending/dismissed candidates for collection totals and deduplicates
//! replayed events by stable identifiers.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Source of one reporting fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactKind {
    /// Authoritative confirmed billing payment (manually entered, checkout or
    /// confirmed credit review).
    ConfirmedPayment,
    /// Statement line or imported credit not yet confirmed as a billing
    /// payment. Never counted as revenue.
    BankDeposit,
    /// Pending bank movement. Contributes nothing.
    PendingCredit,
    /// Reviewer dismissed the candidate. Contributes nothing.
    DismissedCandidate,
    /// Linked reversal of an earlier payment. Kept separate so closed-period
    /// evidence stays explainable.
    Reversal,
    /// Invoice open balance snapshot.
    OutstandingInvoice,
    /// Unresolved credit correction discrepancy.
    UnresolvedDiscrepancy,
}

impl FactKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ConfirmedPayment => "confirmed_payment",
            Self::BankDeposit => "bank_deposit",
            Self::PendingCredit => "pending_credit",
            Self::DismissedCandidate => "dismissed_candidate",
            Self::Reversal => "reversal",
            Self::OutstandingInvoice => "outstanding_invoice",
            Self::UnresolvedDiscrepancy => "unresolved_discrepancy",
        }
    }
}

/// Ledger fact used to derive reporting totals. Amounts are minor units in
/// `currency`; `booking_date`, `payment_date` and `invoice_date` are kept
/// distinct so month-end boundaries stay explainable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportingFact {
    pub id: String,
    pub org_id: String,
    pub branch_id: String,
    pub currency: String,
    pub amount_minor: i64,
    pub kind: FactKind,
    pub payment_id: Option<String>,
    pub reversal_of_payment_id: Option<String>,
    pub booking_date: Option<String>,
    pub payment_date: Option<String>,
    pub invoice_date: Option<String>,
}

/// Per organization + branch + original currency summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionSummary {
    pub org_id: String,
    pub branch_id: String,
    pub currency: String,
    /// Gross confirmed billing receipts (never bank deposits or pending).
    pub received_minor: i64,
    /// Linked reversals only; gross received plus reversed are both explicit.
    pub reversed_minor: i64,
    /// Net applied collection = received - reversed.
    pub applied_minor: i64,
    /// Open invoice balance.
    pub outstanding_minor: i64,
    /// Unresolved correction discrepancies.
    pub unresolved_minor: i64,
    /// Imported/statement bank deposits, explicitly excluded from revenue.
    pub bank_deposit_minor: i64,
    pub confirmed_payment_count: usize,
    pub ignored_fact_count: usize,
    pub earliest_booking_date: Option<String>,
    pub latest_booking_date: Option<String>,
    pub reversal_links: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportError {
    EmptyCurrency,
    EmptyBranch,
    EmptyIdentifier,
}

impl fmt::Display for ReportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyCurrency => formatter.write_str("fact currency is required"),
            Self::EmptyBranch => formatter.write_str("fact branch is required"),
            Self::EmptyIdentifier => formatter.write_str("fact identifier is required"),
        }
    }
}

impl std::error::Error for ReportError {}

fn validate(fact: &ReportingFact) -> Result<(), ReportError> {
    if fact.id.trim().is_empty() {
        return Err(ReportError::EmptyIdentifier);
    }
    if fact.branch_id.trim().is_empty() {
        return Err(ReportError::EmptyBranch);
    }
    if fact.currency.trim().is_empty() {
        return Err(ReportError::EmptyCurrency);
    }
    Ok(())
}

fn normalize_currency(currency: &str) -> String {
    currency.trim().to_ascii_uppercase()
}

/// Aggregates facts by organization, branch and original currency. Never
/// combines currencies into one nominal total.
pub fn summarize_facts(facts: &[ReportingFact]) -> Result<Vec<CollectionSummary>, ReportError> {
    let mut summaries: BTreeMap<(String, String, String), CollectionSummary> = BTreeMap::new();
    let mut seen_fact_ids: BTreeSet<String> = BTreeSet::new();
    let mut seen_payment_ids: BTreeSet<String> = BTreeSet::new();

    for fact in facts {
        validate(fact)?;
        if !seen_fact_ids.insert(fact.id.clone()) {
            continue;
        }
        let currency = normalize_currency(&fact.currency);
        let key = (fact.org_id.clone(), fact.branch_id.clone(), currency.clone());
        let summary = summaries.entry(key).or_insert_with(|| CollectionSummary {
            org_id: fact.org_id.clone(),
            branch_id: fact.branch_id.clone(),
            currency: currency.clone(),
            received_minor: 0,
            reversed_minor: 0,
            applied_minor: 0,
            outstanding_minor: 0,
            unresolved_minor: 0,
            bank_deposit_minor: 0,
            confirmed_payment_count: 0,
            ignored_fact_count: 0,
            earliest_booking_date: None,
            latest_booking_date: None,
            reversal_links: Vec::new(),
        });

        if let Some(date) = fact
            .booking_date
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            if summary
                .earliest_booking_date
                .as_deref()
                .is_none_or(|current| date < current)
            {
                summary.earliest_booking_date = Some(date.to_string());
            }
            if summary
                .latest_booking_date
                .as_deref()
                .is_none_or(|current| date > current)
            {
                summary.latest_booking_date = Some(date.to_string());
            }
        }

        match fact.kind {
            FactKind::ConfirmedPayment => {
                // Replayed delivery uses the same payment id and must not add
                // a second financial effect.
                let payment_key = fact
                    .payment_id
                    .clone()
                    .unwrap_or_else(|| fact.id.clone());
                if !seen_payment_ids.insert(payment_key) {
                    summary.ignored_fact_count += 1;
                    continue;
                }
                summary.received_minor += fact.amount_minor;
                summary.confirmed_payment_count += 1;
            }
            FactKind::Reversal => {
                summary.reversed_minor += fact.amount_minor.abs();
                if let Some(original) = fact.reversal_of_payment_id.clone() {
                    summary.reversal_links.push((fact.id.clone(), original));
                }
            }
            FactKind::OutstandingInvoice => {
                summary.outstanding_minor += fact.amount_minor;
            }
            FactKind::UnresolvedDiscrepancy => {
                summary.unresolved_minor += fact.amount_minor.abs();
            }
            FactKind::BankDeposit => {
                summary.bank_deposit_minor += fact.amount_minor;
                summary.ignored_fact_count += 1;
            }
            FactKind::PendingCredit | FactKind::DismissedCandidate => {
                summary.ignored_fact_count += 1;
            }
        }
    }

    Ok(summaries
        .into_values()
        .map(|mut summary| {
            summary.applied_minor = summary.received_minor - summary.reversed_minor;
            summary
        })
        .collect())
}

/// Convenience helper: collected amount for one branch/currency, or zero.
pub fn collected_for(
    summary: &[CollectionSummary],
    branch_id: &str,
    currency: &str,
) -> i64 {
    summary
        .iter()
        .find(|item| item.branch_id == branch_id && item.currency.eq_ignore_ascii_case(currency))
        .map(|item| item.applied_minor)
        .unwrap_or(0)
}
