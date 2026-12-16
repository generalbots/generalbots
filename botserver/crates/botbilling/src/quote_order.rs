//! Typed Billing quote lifecycle used by the quote API (#4236).
//!
//! A quote is a versioned commercial document. Acceptance is always explicit:
//! an expired quote is moved to `expired` instead of accepted, and a revised
//! quote can only move to `accepted` through an explicit accept call.

use chrono::NaiveDate;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteStatus {
    Draft,
    Sent,
    Revised,
    Accepted,
    Rejected,
    Expired,
    Converted,
}

impl QuoteStatus {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Sent => "sent",
            Self::Revised => "revised",
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::Expired => "expired",
            Self::Converted => "converted",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "draft" => Some(Self::Draft),
            "sent" => Some(Self::Sent),
            "revised" => Some(Self::Revised),
            "accepted" => Some(Self::Accepted),
            "rejected" => Some(Self::Rejected),
            "expired" => Some(Self::Expired),
            "converted" => Some(Self::Converted),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Accepted | Self::Rejected | Self::Expired | Self::Converted)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuoteTransitionError {
    UnknownStatus(String),
    Expired { valid_until: NaiveDate },
    InvalidState { current: QuoteStatus, action: &'static str },
}

impl fmt::Display for QuoteTransitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownStatus(status) => write!(f, "unknown quote status `{status}`"),
            Self::Expired { valid_until } => write!(
                f,
                "quote expired on {valid_until}; a revised quote must be explicitly accepted"
            ),
            Self::InvalidState { current, action } => write!(
                f,
                "cannot {action} a quote in status `{}`",
                current.as_str()
            ),
        }
    }
}

impl std::error::Error for QuoteTransitionError {}

/// Result of evaluating an explicit acceptance call. The caller persists the
/// returned status; an expired quote returns an error instead of `Accepted`.
pub fn evaluate_acceptance(
    current_status: &str,
    valid_until: NaiveDate,
    today: NaiveDate,
) -> Result<QuoteStatus, QuoteTransitionError> {
    let current = QuoteStatus::parse(current_status)
        .ok_or_else(|| QuoteTransitionError::UnknownStatus(current_status.to_string()))?;
    match current {
        QuoteStatus::Draft | QuoteStatus::Sent | QuoteStatus::Revised => {
            if today > valid_until {
                Err(QuoteTransitionError::Expired { valid_until })
            } else {
                Ok(QuoteStatus::Accepted)
            }
        }
        QuoteStatus::Expired => Err(QuoteTransitionError::Expired { valid_until }),
        other => Err(QuoteTransitionError::InvalidState {
            current: other,
            action: "accept",
        }),
    }
}

/// Evaluates an explicit rejection. Accepted or converted quotes cannot be
/// rejected; expired quotes can still be closed as rejected for audit.
pub fn evaluate_rejection(
    current_status: &str,
) -> Result<QuoteStatus, QuoteTransitionError> {
    let current = QuoteStatus::parse(current_status)
        .ok_or_else(|| QuoteTransitionError::UnknownStatus(current_status.to_string()))?;
    match current {
        QuoteStatus::Draft
        | QuoteStatus::Sent
        | QuoteStatus::Revised
        | QuoteStatus::Expired => Ok(QuoteStatus::Rejected),
        other => Err(QuoteTransitionError::InvalidState {
            current: other,
            action: "reject",
        }),
    }
}

/// Status to persist when an accept call discovers an expired quote.
#[must_use]
pub fn status_after_expired_accept(current_status: &str) -> Option<&'static str> {
    match QuoteStatus::parse(current_status) {
        Some(QuoteStatus::Expired) => Some(QuoteStatus::Expired.as_str()),
        Some(QuoteStatus::Draft | QuoteStatus::Sent | QuoteStatus::Revised) => {
            Some(QuoteStatus::Expired.as_str())
        }
        _ => None,
    }
}

/// A revised quote is explicitly acceptable; this predicate documents that the
/// automatic conversion path must never treat revised or expired as accepted.
#[must_use]
pub fn requires_explicit_acceptance(status: &str) -> bool {
    matches!(
        QuoteStatus::parse(status),
        Some(QuoteStatus::Revised | QuoteStatus::Expired)
    )
}

#[cfg(test)]
#[path = "quote_order_tests.rs"]
mod tests;
