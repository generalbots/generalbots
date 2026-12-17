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

impl ErpProjectionState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::UnpostedUnmapped => "unposted_unmapped",
            Self::AlreadyPosted { .. } => "already_posted",
            Self::PendingPosting { .. } => "pending_posting",
            Self::Reversed { .. } => "reversed",
        }
    }

    pub fn is_posted(&self) -> bool {
        matches!(self, Self::AlreadyPosted { .. } | Self::Reversed { .. })
    }
}

/// Append-only audit event fields shared with Billing and Analytics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptAuditEvent {
    pub actor: String,
    pub event_time: String,
    pub source: String,
    pub operation_id: String,
    pub reason: Option<String>,
    pub before_amount_minor: Option<i64>,
    pub after_amount_minor: Option<i64>,
}

/// Removes credential markers and long account/card digit runs from a trace
/// reason before it is exposed through ERP responses.
pub fn sanitize_trace_reason(reason: Option<&str>) -> Option<String> {
    let raw = reason?.trim();
    if raw.is_empty() {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    if ["token", "bearer", "password", "secret", "authorization", "api_key", "account_number"]
        .iter()
        .any(|marker| lower.contains(marker))
    {
        return Some("[redacted]".to_string());
    }
    let mut output = String::with_capacity(raw.len());
    let mut digits = String::new();
    let flush = |digits: &mut String, output: &mut String| {
        if digits.len() >= 8 && digits.chars().all(|character| character.is_ascii_digit()) {
            let tail: String = digits.chars().skip(digits.len().saturating_sub(2)).collect();
            output.push_str("••••");
            output.push_str(&tail);
        } else {
            output.push_str(digits);
        }
        digits.clear();
    };
    for character in raw.chars() {
        if character.is_ascii_digit() {
            digits.push(character);
        } else {
            flush(&mut digits, &mut output);
            if character != '\r' && character != '\n' {
                output.push(character);
            } else {
                output.push(' ');
            }
        }
    }
    flush(&mut digits, &mut output);
    Some(output.chars().take(240).collect())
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
