//! Pure ERP receipt mapping rules (#4390).
//!
//! No synthetic ERP entries are created from a bank deposit or a receipt.
//! A projection is posted only through an explicitly supported account/journal
//! mapping and only when the receipt is not already linked to an ERP entry.

use std::fmt;

/// Explicit supported mapping to an existing ERP account/journal path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErpMapping {
    pub account_code: String,
    pub journal_id: String,
    pub posting_path: String,
}

/// Whether the receipt can be projected into the existing ERP surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErpProjectionState {
    UnpostedUnmapped,
    AlreadyPosted { erp_entry_id: String },
    PendingPosting { mapping: ErpMapping },
    Reversed { erp_entry_id: String },
}

/// Sanitized end-to-end receipt reference used by Billing, ERP and Analytics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptTrace {
    pub org_id: String,
    pub branch_id: String,
    pub receipt_id: String,
    pub payment_id: Option<String>,
    pub invoice_id: Option<String>,
    pub source_entry_id: Option<String>,
    pub import_run_id: Option<String>,
    pub consent_connection_id: Option<String>,
    pub account_masked: Option<String>,
    pub reviewer_id: Option<String>,
    pub reviewer_decision: Option<String>,
    pub reviewed_at: Option<i64>,
    pub amount_minor: i64,
    pub currency: String,
    pub booking_date: Option<String>,
    pub payment_date: Option<String>,
    pub invoice_date: Option<String>,
    pub reversal_of_payment_id: Option<String>,
    pub erp_entry_id: Option<String>,
    pub mapping: Option<ErpMapping>,
}

impl ReceiptTrace {
    /// Computes the honest ERP projection state without mutating or inventing
    /// an entry. An unmapped receipt is explicitly left unposted.
    pub fn projection_state(&self) -> ErpProjectionState {
        if let Some(entry_id) = &self.erp_entry_id {
            if self.reversal_of_payment_id.is_some() {
                return ErpProjectionState::Reversed {
                    erp_entry_id: entry_id.clone(),
                };
            }
            return ErpProjectionState::AlreadyPosted {
                erp_entry_id: entry_id.clone(),
            };
        }
        match &self.mapping {
            Some(mapping)
                if !mapping.account_code.trim().is_empty()
                    && !mapping.journal_id.trim().is_empty()
                    && !mapping.posting_path.trim().is_empty() =>
            {
                ErpProjectionState::PendingPosting {
                    mapping: mapping.clone(),
                }
            }
            _ => ErpProjectionState::UnpostedUnmapped,
        }
    }

    pub fn is_unposted(&self) -> bool {
        matches!(
            self.projection_state(),
            ErpProjectionState::UnpostedUnmapped
        )
    }
}

/// A failed or incomplete trace cannot be projected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MappingError {
    MissingWorkspace,
    MissingAmount,
    UnsupportedCurrency,
}

impl fmt::Display for MappingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingWorkspace => formatter.write_str("organization and branch are required"),
            Self::MissingAmount => formatter.write_str("receipt amount must be non-zero"),
            Self::UnsupportedCurrency => formatter.write_str("currency must be an ISO code"),
        }
    }
}

impl std::error::Error for MappingError {}

/// Validates the minimum trace needed before an existing supported posting
/// path could be considered. It never creates a mapping.
pub fn validate_trace(trace: &ReceiptTrace) -> Result<(), MappingError> {
    if trace.org_id.trim().is_empty() || trace.branch_id.trim().is_empty() {
        return Err(MappingError::MissingWorkspace);
    }
    if trace.amount_minor == 0 {
        return Err(MappingError::MissingAmount);
    }
    let currency = trace.currency.trim();
    if currency.len() != 3 || !currency.chars().all(|character| character.is_ascii_alphabetic()) {
        return Err(MappingError::UnsupportedCurrency);
    }
    Ok(())
}
