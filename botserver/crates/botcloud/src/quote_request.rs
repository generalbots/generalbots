//! Trackable Private Cloud quote requests (#4236).
//!
//! A quote request is an inquiry only. Submitting one writes one scoped row
//! with an owner, a reference and a status; it never opens a processor session,
//! creates an invoice or subscription, or provisions a server. The provider
//! follows up through XRM and creates a versioned Billing quote.

use botbilling::private_cloud::{
    DeploymentMode, OfferValidationError, PrivateCloudCatalog, PurchaseMode,
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::fmt;
use uuid::Uuid;

pub use crate::quote_request_store::{
    get_quote_request, list_quote_requests, submit_quote_request, transition_quote_request,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuoteRequestStatus {
    Submitted,
    InReview,
    Quoted,
    Closed,
    Withdrawn,
}

impl QuoteRequestStatus {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Submitted => "submitted",
            Self::InReview => "in_review",
            Self::Quoted => "quoted",
            Self::Closed => "closed",
            Self::Withdrawn => "withdrawn",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "submitted" => Some(Self::Submitted),
            "in_review" => Some(Self::InReview),
            "quoted" => Some(Self::Quoted),
            "closed" => Some(Self::Closed),
            "withdrawn" => Some(Self::Withdrawn),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Closed | Self::Withdrawn)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuoteRequestAction {
    StartReview,
    MarkQuoted,
    Close,
    Withdraw,
}

impl QuoteRequestAction {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::StartReview => "start_review",
            Self::MarkQuoted => "mark_quoted",
            Self::Close => "close",
            Self::Withdraw => "withdraw",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "start_review" | "start-review" => Some(Self::StartReview),
            "mark_quoted" | "mark-quoted" => Some(Self::MarkQuoted),
            "close" => Some(Self::Close),
            "withdraw" => Some(Self::Withdraw),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuoteRequestError {
    Validation(String),
    ConsentRequired,
    Offer(OfferValidationError),
    UnknownStatus(String),
    InvalidTransition {
        current: QuoteRequestStatus,
        action: QuoteRequestAction,
    },
    NotFound,
    Db(String),
}

impl fmt::Display for QuoteRequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Validation(message) => write!(f, "{message}"),
            Self::ConsentRequired => write!(f, "contact consent is required to submit a quote request"),
            Self::Offer(err) => write!(f, "{err}"),
            Self::UnknownStatus(status) => write!(f, "unknown quote request status `{status}`"),
            Self::InvalidTransition { current, action } => write!(
                f,
                "cannot {} a quote request in status `{}`",
                action.as_str(),
                current.as_str()
            ),
            Self::NotFound => write!(f, "Quote request not found"),
            Self::Db(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for QuoteRequestError {}

impl From<OfferValidationError> for QuoteRequestError {
    fn from(value: OfferValidationError) -> Self {
        Self::Offer(value)
    }
}

/// Row stored in `private_cloud_quote_requests`.
#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Selectable, Insertable)]
#[diesel(table_name = crate::schema_ext::private_cloud_quote_requests)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct QuoteRequest {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub provider: String,
    pub seller: String,
    pub reference: String,
    pub owner: String,
    pub status: String,
    pub purchase_mode: String,
    pub deployment_mode: String,
    pub offer_id: String,
    pub contact_name: String,
    pub contact_email: String,
    pub company: Option<String>,
    pub region: String,
    pub capacity: Option<String>,
    pub data_residency: Option<String>,
    pub network_requirements: Option<String>,
    pub notes: Option<String>,
    pub contact_consent: bool,
    pub idempotency_key: Option<String>,
    pub billing_quote_id: Option<Uuid>,
    pub xrm_contact_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Minimal requirements submitted by the quote form.
#[derive(Debug, Clone, Deserialize)]
pub struct SubmitQuoteRequest {
    pub offer_id: String,
    pub deployment_mode: DeploymentMode,
    pub contact_name: String,
    pub contact_email: String,
    #[serde(default)]
    pub company: Option<String>,
    pub region: String,
    #[serde(default)]
    pub capacity: Option<String>,
    #[serde(default)]
    pub data_residency: Option<String>,
    #[serde(default)]
    pub network_requirements: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub contact_consent: bool,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

/// Builds a validated quote-request row without touching billing or compute.
pub fn build_quote_request(
    id: Uuid,
    org_id: Uuid,
    branch_id: Uuid,
    input: &SubmitQuoteRequest,
    catalog: &PrivateCloudCatalog,
    now: DateTime<Utc>,
) -> Result<QuoteRequest, QuoteRequestError> {
    let contact_name = required_text("contact_name", &input.contact_name, 255)?;
    let contact_email = required_text("contact_email", &input.contact_email, 255)?;
    if !valid_email(&contact_email) {
        return Err(QuoteRequestError::Validation(
            "contact_email is not a valid e-mail address".to_string(),
        ));
    }
    if !input.contact_consent {
        return Err(QuoteRequestError::ConsentRequired);
    }
    let region = required_text("region", &input.region, 120)?;
    let offer = catalog.validate_quote_mode(&input.offer_id, input.deployment_mode, &region)?;

    let company = optional_text(input.company.as_deref(), 255, "company")?;
    let capacity = optional_text(input.capacity.as_deref(), 120, "capacity")?;
    let data_residency = optional_text(input.data_residency.as_deref(), 120, "data_residency")?;
    let network_requirements = optional_text(input.network_requirements.as_deref(), 4000, "network_requirements")?;
    let notes = optional_text(input.notes.as_deref(), 4000, "notes")?;
    let idempotency_key = match input.idempotency_key.as_deref().map(str::trim) {
        Some("") | None => None,
        Some(key) if key.chars().count() > 128 => {
            return Err(QuoteRequestError::Validation(
                "idempotency_key must be at most 128 characters".to_string(),
            ));
        }
        Some(key) => Some(key.to_string()),
    };

    Ok(QuoteRequest {
        id,
        org_id,
        branch_id,
        provider: offer.provider.clone(),
        seller: offer.seller.clone(),
        reference: quote_reference(id),
        owner: quote_owner(&offer.seller),
        status: QuoteRequestStatus::Submitted.as_str().to_string(),
        purchase_mode: PurchaseMode::RequestQuote.as_str().to_string(),
        deployment_mode: input.deployment_mode.as_str().to_string(),
        offer_id: offer.id.clone(),
        contact_name,
        contact_email,
        company,
        region,
        capacity,
        data_residency,
        network_requirements,
        notes,
        contact_consent: true,
        idempotency_key,
        billing_quote_id: None,
        xrm_contact_id: None,
        created_at: now,
        updated_at: now,
    })
}

/// A quote request creates no charge and no server order.
#[must_use]
pub fn quote_request_creates_charge_or_order() -> bool {
    false
}

#[must_use]
pub fn quote_reference(id: Uuid) -> String {
    format!("PCQ-{}", id.simple().to_string().to_uppercase())
}

/// Owner assigned to the inquiry: the selected provider's commercial queue.
#[must_use]
pub fn quote_owner(seller: &str) -> String {
    let slug: String = seller
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        "provider:unassigned".to_string()
    } else {
        format!("provider:{slug}")
    }
}

fn valid_email(email: &str) -> bool {
    if email.len() > 320
        || email
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    if local.is_empty()
        || local.len() > 64
        || local.contains('@')
        || local.starts_with('.')
        || local.ends_with('.')
        || local.contains("..")
    {
        return false;
    }
    if domain.is_empty() || domain.len() > 255 || domain.contains('@') || !domain.contains('.') {
        return false;
    }
    domain.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
    })
}

fn required_text(field: &str, value: &str, max_chars: usize) -> Result<String, QuoteRequestError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(QuoteRequestError::Validation(format!("{field} is required")));
    }
    if trimmed.chars().count() > max_chars {
        return Err(QuoteRequestError::Validation(format!(
            "{field} exceeds {max_chars} characters"
        )));
    }
    Ok(trimmed.to_string())
}

fn optional_text(
    value: Option<&str>,
    max_chars: usize,
    field: &str,
) -> Result<Option<String>, QuoteRequestError> {
    let Some(trimmed) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if trimmed.chars().count() > max_chars {
        return Err(QuoteRequestError::Validation(format!(
            "{field} exceeds {max_chars} characters"
        )));
    }
    Ok(Some(trimmed.to_string()))
}

/// Typed state machine for a quote request.
pub fn transition_status(
    current: QuoteRequestStatus,
    action: QuoteRequestAction,
) -> Result<QuoteRequestStatus, QuoteRequestError> {
    match (current, action) {
        (QuoteRequestStatus::Submitted, QuoteRequestAction::StartReview) => {
            Ok(QuoteRequestStatus::InReview)
        }
        (QuoteRequestStatus::InReview, QuoteRequestAction::MarkQuoted) => {
            Ok(QuoteRequestStatus::Quoted)
        }
        (
            QuoteRequestStatus::Submitted
            | QuoteRequestStatus::InReview
            | QuoteRequestStatus::Quoted,
            QuoteRequestAction::Close,
        ) => Ok(QuoteRequestStatus::Closed),
        (
            QuoteRequestStatus::Submitted
            | QuoteRequestStatus::InReview
            | QuoteRequestStatus::Quoted,
            QuoteRequestAction::Withdraw,
        ) => Ok(QuoteRequestStatus::Withdrawn),
        _ => Err(QuoteRequestError::InvalidTransition { current, action }),
    }
}

pub fn apply_status_transition(
    request: &mut QuoteRequest,
    action: QuoteRequestAction,
    now: DateTime<Utc>,
) -> Result<QuoteRequestStatus, QuoteRequestError> {
    let current = QuoteRequestStatus::parse(&request.status)
        .ok_or_else(|| QuoteRequestError::UnknownStatus(request.status.clone()))?;
    let next = transition_status(current, action)?;
    request.status = next.as_str().to_string();
    request.updated_at = now;
    Ok(next)
}

#[cfg(test)]
#[path = "quote_request_tests.rs"]
mod tests;
