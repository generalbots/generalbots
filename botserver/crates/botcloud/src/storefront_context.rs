//! #4227 — hoster/seller/offer context carried from a partner link through
//! signup and authentication without silently switching sellers.
//!
//! The module owns four layers:
//!
//! 1. a public read model for active, opted-in providers and their published
//!    offers (never internal org keys, customer lists or unpublished rows);
//! 2. pure entry resolution for a verified branded origin, an explicit public
//!    handle or a neutral multi-seller entry;
//! 3. an expiring, HMAC-signed, opaque server-side selection bound to a
//!    browser flow cookie and rechecked before customer creation;
//! 4. same-origin/auth handoff and return-path validation so no arbitrary
//!    partner redirect target or auth material ever enters a navigable link.
//!
//! HTTP handlers live here; wiring them into the router and into signup/login
//! is intentionally small and listed in the integration notes returned with
//! the change.

use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use botbilling::commerce::BillingPeriod;
use botbilling::commercial::{local_installation_id, ProviderStatus};
use chrono::{DateTime, Duration, Utc};
use diesel::prelude::*;
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

use crate::SaasService;

/// HttpOnly cookie holding the opaque signed selection reference.
pub const STOREFRONT_SELECTION_COOKIE: &str = "gb-storefront-selection";
/// HttpOnly cookie holding the opaque browser-flow binding nonce.
pub const STOREFRONT_FLOW_COOKIE: &str = "gb-storefront-flow";
/// Cookie path shared by the login and cloud surfaces.
pub const STOREFRONT_COOKIE_PATH: &str = "/";
/// Selection lifetime; rechecked before any customer/account creation.
pub const STOREFRONT_SELECTION_TTL_SECONDS: i64 = 1_800;
/// Browser flow binding lifetime.
pub const STOREFRONT_FLOW_TTL_SECONDS: i64 = 86_400;
const STOREFRONT_TOKEN_VERSION: &str = "v1";
const STOREFRONT_SIGNING_DOMAIN: &[u8] = b"gb-storefront-context-v1\0";

/// Query keys that may survive an auth/cloud handoff. Only public handles and
/// continuation metadata; never email, password, token, price or promotion.
pub const PUBLIC_HANDOFF_QUERY_KEYS: &[&str] = &[
    "provider",
    "offer",
    "plan",
    "template",
    "locale",
    "embedded",
    "authRequestID",
    "authRequest",
];

/// Relative destinations approved for a signup/login handoff or return.
pub const APPROVED_HANDOFF_PATHS: &[&str] = &[
    "/signup",
    "/login",
    "/cloud/signup",
    "/cloud/login",
    "/cloud/store",
    "/cloud/offers",
    "/cloud/plans",
    "/store",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StorefrontErrorCode {
    MissingContext,
    InvalidContext,
    ExpiredContext,
    FlowMismatch,
    ProviderUnavailable,
    ProviderConflict,
    OfferUnavailable,
    OfferRevisionStale,
    SelectionMismatch,
    ChoiceRequired,
    InvalidInput,
    UnsupportedOrigin,
    HandoffRejected,
    InternalError,
}

impl StorefrontErrorCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MissingContext => "missing_context",
            Self::InvalidContext => "invalid_context",
            Self::ExpiredContext => "expired_context",
            Self::FlowMismatch => "flow_mismatch",
            Self::ProviderUnavailable => "provider_unavailable",
            Self::ProviderConflict => "provider_conflict",
            Self::OfferUnavailable => "offer_unavailable",
            Self::OfferRevisionStale => "offer_revision_stale",
            Self::SelectionMismatch => "selection_mismatch",
            Self::ChoiceRequired => "choice_required",
            Self::InvalidInput => "invalid_input",
            Self::UnsupportedOrigin => "unsupported_origin",
            Self::HandoffRejected => "handoff_rejected",
            Self::InternalError => "internal_error",
        }
    }

    pub const fn http_status(self) -> StatusCode {
        match self {
            Self::MissingContext | Self::InvalidInput => StatusCode::BAD_REQUEST,
            Self::ExpiredContext => StatusCode::GONE,
            Self::FlowMismatch
            | Self::ProviderConflict
            | Self::ProviderUnavailable
            | Self::OfferUnavailable
            | Self::OfferRevisionStale
            | Self::SelectionMismatch
            | Self::ChoiceRequired => StatusCode::CONFLICT,
            Self::InvalidContext
            | Self::UnsupportedOrigin
            | Self::HandoffRejected => StatusCode::FORBIDDEN,
            Self::InternalError => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

/// Typed refusal carrying enough context for the UI to correct the screen
/// without ever defaulting to another provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorefrontContextError {
    pub code: StorefrontErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_handle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requested_provider_handle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offer_handle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_revision: Option<i64>,
    pub choose_another_offer: bool,
    pub correction_required: bool,
    pub requires_review: bool,
}

impl StorefrontContextError {
    fn new(code: StorefrontErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            provider_handle: None,
            requested_provider_handle: None,
            offer_handle: None,
            current_revision: None,
            choose_another_offer: false,
            correction_required: false,
            requires_review: false,
        }
    }

    fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(StorefrontErrorCode::InvalidInput, message)
    }

    fn internal(message: impl Into<String>) -> Self {
        Self::new(StorefrontErrorCode::InternalError, message)
    }

    fn with_provider(mut self, provider_handle: impl Into<String>) -> Self {
        self.provider_handle = Some(provider_handle.into());
        self
    }

    fn with_requested_provider(mut self, provider_handle: impl Into<String>) -> Self {
        self.requested_provider_handle = Some(provider_handle.into());
        self
    }

    fn with_offer(mut self, offer_handle: Option<&str>) -> Self {
        self.offer_handle = offer_handle.map(str::to_string);
        self
    }

    fn choose_another_offer(mut self) -> Self {
        self.choose_another_offer = true;
        self
    }

    fn correction_required(mut self) -> Self {
        self.correction_required = true;
        self
    }

    fn review(mut self) -> Self {
        self.requires_review = true;
        self
    }

    pub fn http_status(&self) -> StatusCode {
        self.code.http_status()
    }

    pub fn public_json(&self) -> serde_json::Value {
        let message = if self.code == StorefrontErrorCode::InternalError {
            "The storefront service is temporarily unavailable.".to_string()
        } else {
            self.message.clone()
        };
        serde_json::json!({
            "error": self.code.as_str(),
            "message": message,
            "provider_handle": self.provider_handle.clone(),
            "requested_provider_handle": self.requested_provider_handle.clone(),
            "offer_handle": self.offer_handle.clone(),
            "current_revision": self.current_revision,
            "choose_another_offer": self.choose_another_offer,
            "correction_required": self.correction_required,
            "requires_review": self.requires_review,
        })
    }
}

fn typed_error(err: StorefrontContextError) -> (StatusCode, String) {
    (err.http_status(), err.public_json().to_string())
}

/// Public form of [`typed_error`] for thin handler wiring in `api::signup` and
/// the login flow.
pub fn error_response(err: StorefrontContextError) -> (StatusCode, String) {
    typed_error(err)
}

fn err(code: StorefrontErrorCode, message: impl Into<String>) -> StorefrontContextError {
    StorefrontContextError::new(code, message)
}

// ─────────────────────────────────────────────────────────────────────────────
// Public read model / pure resolution
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicProvider {
    pub handle: String,
    pub trading_name: String,
    pub supported_languages: Vec<String>,
    pub region: String,
    pub service_mode: String,
    pub support_channel: String,
    pub seller_terms_url: String,
    pub seller_terms_version: String,
    pub verified_domains: Vec<String>,
    pub price_basis: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicOffer {
    pub provider_handle: String,
    pub offer_handle: String,
    pub display_name: String,
    pub price_cents: i64,
    pub currency: String,
    pub billing_period: String,
    pub price_basis: String,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicCatalog {
    pub providers: Vec<PublicProvider>,
    pub single_provider_handle: Option<String>,
    pub multi_seller: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorefrontProviderRecord {
    pub id: Uuid,
    pub installation_id: Uuid,
    pub handle: String,
    pub display_name: String,
    pub status: ProviderStatus,
    pub opted_in: bool,
    pub trading_name: String,
    pub supported_languages: Vec<String>,
    pub region: String,
    pub service_mode: String,
    pub support_channel: String,
    pub seller_terms_url: String,
    pub seller_terms_version: String,
    pub verified_domains: Vec<String>,
}

impl StorefrontProviderRecord {
    /// Only active, explicitly opted-in providers appear in the public
    /// directory. A maintainer/editorial listing is never a grant.
    pub fn is_public(&self) -> bool {
        self.status == ProviderStatus::Active && self.opted_in
    }

    pub fn public_view(&self, offers: &[StorefrontOfferRecord]) -> PublicProvider {
        let mut price_basis: Vec<String> = offers
            .iter()
            .filter(|offer| offer.provider_id == self.id && offer.is_public())
            .map(|offer| offer.price_basis())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        price_basis.sort();
        PublicProvider {
            handle: self.handle.clone(),
            trading_name: self.trading_name.clone(),
            supported_languages: self.supported_languages.clone(),
            region: self.region.clone(),
            service_mode: self.service_mode.clone(),
            support_channel: self.support_channel.clone(),
            seller_terms_url: self.seller_terms_url.clone(),
            seller_terms_version: self.seller_terms_version.clone(),
            verified_domains: self.verified_domains.clone(),
            price_basis,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorefrontOfferRecord {
    pub id: Uuid,
    pub provider_id: Uuid,
    pub handle: String,
    pub display_name: String,
    pub status: String,
    pub price_cents: i64,
    pub currency: String,
    pub billing_period: String,
    pub revision: i64,
}

impl StorefrontOfferRecord {
    pub fn is_public(&self) -> bool {
        self.status == "published"
    }

    pub fn normalized_period(&self) -> Result<String, StorefrontContextError> {
        BillingPeriod::parse(&self.billing_period)
            .map(|period| period.as_str().to_string())
            .ok_or_else(|| {
                StorefrontContextError::internal(format!(
                    "offer {} has an unsupported billing period",
                    self.handle
                ))
            })
    }

    pub fn price_basis(&self) -> String {
        format!(
            "{}/{}",
            self.currency.trim().to_ascii_uppercase(),
            BillingPeriod::parse(&self.billing_period)
                .map(BillingPeriod::as_str)
                .unwrap_or(self.billing_period.as_str())
        )
    }

    pub fn public_view(&self, provider_handle: &str) -> PublicOffer {
        PublicOffer {
            provider_handle: provider_handle.to_string(),
            offer_handle: self.handle.clone(),
            display_name: self.display_name.clone(),
            price_cents: self.price_cents,
            currency: self.currency.trim().to_ascii_uppercase(),
            billing_period: self.normalized_period().unwrap_or_else(|_| "monthly".to_string()),
            price_basis: self.price_basis(),
            revision: self.revision,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct StorefrontCatalog {
    pub installation_id: Uuid,
    pub providers: Vec<StorefrontProviderRecord>,
    pub offers: Vec<StorefrontOfferRecord>,
}

impl StorefrontCatalog {
    pub fn provider_by_handle(&self, handle: &str) -> Option<&StorefrontProviderRecord> {
        self.providers.iter().find(|provider| provider.handle == handle)
    }

    pub fn provider_by_id(&self, id: Uuid) -> Option<&StorefrontProviderRecord> {
        self.providers.iter().find(|provider| provider.id == id)
    }

    pub fn offers_for(&self, provider_id: Uuid) -> Vec<&StorefrontOfferRecord> {
        let mut rows: Vec<&StorefrontOfferRecord> = self
            .offers
            .iter()
            .filter(|offer| offer.provider_id == provider_id && offer.is_public())
            .collect();
        rows.sort_by(|a, b| {
            a.price_cents
                .cmp(&b.price_cents)
                .then_with(|| a.handle.cmp(&b.handle))
        });
        rows
    }

    pub fn public_provider(&self, provider: &StorefrontProviderRecord) -> PublicProvider {
        provider.public_view(&self.offers)
    }

    pub fn public_catalog(&self) -> PublicCatalog {
        let mut providers: Vec<&StorefrontProviderRecord> =
            self.providers.iter().filter(|provider| provider.is_public()).collect();
        providers.sort_by(|a, b| {
            a.trading_name
                .to_ascii_lowercase()
                .cmp(&b.trading_name.to_ascii_lowercase())
                .then_with(|| a.handle.cmp(&b.handle))
        });
        let views: Vec<PublicProvider> = providers
            .iter()
            .map(|provider| provider.public_view(&self.offers))
            .collect();
        let single_provider_handle = if views.len() == 1 {
            Some(views[0].handle.clone())
        } else {
            None
        };
        PublicCatalog {
            multi_seller: views.len() > 1,
            single_provider_handle,
            providers: views,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntryHint {
    pub host: Option<String>,
    pub provider: Option<String>,
    pub offer: Option<String>,
    pub offer_revision: Option<i64>,
    pub term: Option<String>,
    pub locale: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum EntryResolution {
    Resolved {
        provider_handle: String,
        offer_handle: Option<String>,
        offer_revision: Option<i64>,
        term: String,
        locale: String,
        single_provider: bool,
        requires_review: bool,
    },
    ChoiceRequired {
        providers: Vec<String>,
    },
}

impl EntryResolution {
    pub fn provider_handle(&self) -> Option<&str> {
        match self {
            Self::Resolved { provider_handle, .. } => Some(provider_handle.as_str()),
            Self::ChoiceRequired { .. } => None,
        }
    }
}

pub fn normalize_public_handle(raw: &str) -> Result<String, StorefrontContextError> {
    let handle = raw.trim().to_ascii_lowercase();
    if handle.is_empty()
        || handle.len() > 120
        || handle.starts_with('-')
        || handle.ends_with('-')
        || !handle
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
    {
        return Err(StorefrontContextError::invalid_input(
            "Public provider and offer handles use lowercase letters, digits and hyphens.",
        ));
    }
    Ok(handle)
}

pub fn normalize_locale(raw: Option<&str>) -> Result<String, StorefrontContextError> {
    let locale = raw
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("en")
        .to_ascii_lowercase();
    if locale.len() > 16
        || !locale
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_')
    {
        return Err(StorefrontContextError::invalid_input(
            "The locale must be a short language tag such as en or pt-br.",
        ));
    }
    Ok(locale)
}

pub fn normalize_term(raw: Option<&str>) -> Result<String, StorefrontContextError> {
    let term = raw
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("monthly");
    let parsed = BillingPeriod::parse(term).ok_or_else(|| {
        StorefrontContextError::invalid_input("The term must be monthly, yearly or one_time.")
    })?;
    Ok(parsed.as_str().to_string())
}

fn normalize_host_key(raw: &str) -> Option<String> {
    let host = raw
        .trim()
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty()
        || host.len() > 253
        || host.contains('/')
        || host.contains('@')
        || host.contains(':')
        || host.contains('?')
        || host.contains('#')
        || host.chars().any(|ch| ch.is_whitespace() || ch.is_control())
        || !host
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '.')
    {
        return None;
    }
    Some(host)
}

fn provider_for_verified_host<'a>(
    catalog: &'a StorefrontCatalog,
    host: &str,
) -> Result<Option<&'a StorefrontProviderRecord>, StorefrontContextError> {
    let matches: Vec<&StorefrontProviderRecord> = catalog
        .providers
        .iter()
        .filter(|provider| {
            provider
                .verified_domains
                .iter()
                .any(|domain| domain.eq_ignore_ascii_case(host))
        })
        .collect();
    if matches.len() > 1 {
        return Err(err(
            StorefrontErrorCode::ProviderConflict,
            "This branded origin is configured for more than one seller; ask an administrator to correct the trusted routing configuration.",
        )
        .with_provider(matches[0].handle.clone())
        .correction_required());
    }
    Ok(matches.into_iter().next())
}

fn resolve_provider_for_hint<'a>(
    catalog: &'a StorefrontCatalog,
    host: Option<&str>,
    requested: Option<&str>,
) -> Result<Option<&'a StorefrontProviderRecord>, StorefrontContextError> {
    let host_provider = match host.and_then(normalize_host_key) {
        Some(normalized_host) => provider_for_verified_host(catalog, &normalized_host)?,
        None => None,
    };
    let requested_handle = match requested.map(str::trim).filter(|value| !value.is_empty()) {
        Some(raw) => Some(normalize_public_handle(raw)?),
        None => None,
    };

    if let Some(host_provider) = host_provider {
        if let Some(requested_handle) = requested_handle.as_deref() {
            if requested_handle != host_provider.handle {
                return Err(err(
                    StorefrontErrorCode::ProviderConflict,
                    "This address belongs to a different seller. Review the verified seller for this address or choose explicitly on the neutral signup page.",
                )
                .with_provider(host_provider.handle.clone())
                .with_requested_provider(requested_handle.to_string())
                .correction_required());
            }
        }
        if !host_provider.is_public() {
            return Err(err(
                StorefrontErrorCode::ProviderUnavailable,
                "The seller at this address is not currently accepting new signups.",
            )
            .with_provider(host_provider.handle.clone()));
        }
        return Ok(Some(host_provider));
    }

    if let Some(requested_handle) = requested_handle {
        let provider = catalog.provider_by_handle(&requested_handle).ok_or_else(|| {
            err(
                StorefrontErrorCode::ProviderUnavailable,
                "That seller is not available in this installation.",
            )
            .with_provider(requested_handle.clone())
            .correction_required()
        })?;
        if !provider.is_public() {
            return Err(err(
                StorefrontErrorCode::ProviderUnavailable,
                "That seller is not currently accepting new signups.",
            )
            .with_provider(provider.handle.clone()));
        }
        return Ok(Some(provider));
    }

    Ok(None)
}

fn resolve_entry_with_catalog(
    catalog: &StorefrontCatalog,
    hint: &EntryHint,
) -> Result<EntryResolution, StorefrontContextError> {
    let locale = normalize_locale(hint.locale.as_deref())?;
    let requested_term = normalize_term(hint.term.as_deref())?;
    let term_was_explicit = hint
        .term
        .as_deref()
        .map(str::trim)
        .is_some_and(|value| !value.is_empty());
    let provider = resolve_provider_for_hint(
        catalog,
        hint.host.as_deref(),
        hint.provider.as_deref(),
    )?;
    let (provider, single_provider) = match provider {
        Some(provider) => (provider, false),
        None => {
            let visible: Vec<&StorefrontProviderRecord> = catalog
                .providers
                .iter()
                .filter(|provider| provider.is_public())
                .collect();
            match visible.as_slice() {
                [] => {
                    return Err(err(
                        StorefrontErrorCode::ProviderUnavailable,
                        "No seller is currently accepting signups.",
                    ));
                }
                [only] => (*only, true),
                many => {
                    let mut handles: Vec<String> =
                        many.iter().map(|provider| provider.handle.clone()).collect();
                    handles.sort();
                    return Ok(EntryResolution::ChoiceRequired { providers: handles });
                }
            }
        }
    };

    let offer_hint = hint
        .offer
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(normalize_public_handle)
        .transpose()?;

    let offer = match offer_hint {
        Some(offer_handle) => {
            let offer = catalog
                .offers
                .iter()
                .find(|offer| offer.provider_id == provider.id && offer.handle == offer_handle)
                .ok_or_else(|| {
                    err(
                        StorefrontErrorCode::OfferUnavailable,
                        "That offer is not available from the selected seller. Choose another offer.",
                    )
                    .with_provider(provider.handle.clone())
                    .with_offer(Some(offer_handle.as_str()))
                    .choose_another_offer()
                })?;
            if !offer.is_public() {
                return Err(err(
                    StorefrontErrorCode::OfferUnavailable,
                    "That offer is not currently published by the selected seller. Choose another offer.",
                )
                .with_provider(provider.handle.clone())
                .with_offer(Some(offer.handle.as_str()))
                .choose_another_offer());
            }
            if let Some(requested_revision) = hint.offer_revision {
                if requested_revision != offer.revision {
                    let mut conflict = err(
                        StorefrontErrorCode::OfferRevisionStale,
                        "The offer changed since this link was created. Review the current offer from the same seller.",
                    )
                    .with_provider(provider.handle.clone())
                    .with_offer(Some(offer.handle.as_str()))
                    .review();
                    conflict.current_revision = Some(offer.revision);
                    return Err(conflict);
                }
            }
            let offer_period = offer.normalized_period()?;
            if term_was_explicit && offer_period != requested_term {
                return Err(err(
                    StorefrontErrorCode::OfferUnavailable,
                    "That offer is not available with the selected term. Choose another offer from this seller.",
                )
                .with_provider(provider.handle.clone())
                .with_offer(Some(offer.handle.as_str()))
                .choose_another_offer());
            }
            Some((offer, offer_period))
        }
        None => None,
    };

    let (offer_handle, offer_revision, term) = match offer {
        Some((offer, period)) => (Some(offer.handle.clone()), Some(offer.revision), period),
        None => (None, None, requested_term),
    };

    Ok(EntryResolution::Resolved {
        provider_handle: provider.handle.clone(),
        offer_handle,
        offer_revision,
        term,
        locale,
        single_provider,
        requires_review: false,
    })
}

/// Pure entry resolution shared by the resolver endpoint, selection issue and
/// tests. A previous selection provider can be supplied to flag an explicit
/// seller switch as requiring review.
pub fn resolve_entry_with_previous(
    catalog: &StorefrontCatalog,
    hint: &EntryHint,
    previous_provider: Option<&str>,
) -> Result<EntryResolution, StorefrontContextError> {
    let resolved = resolve_entry_with_catalog(catalog, hint)?;
    match resolved {
        EntryResolution::Resolved {
            provider_handle,
            offer_handle,
            offer_revision,
            term,
            locale,
            single_provider,
            requires_review,
        } => {
            let changed = previous_provider
                .is_some_and(|previous| previous != provider_handle.as_str());
            Ok(EntryResolution::Resolved {
                provider_handle,
                offer_handle,
                offer_revision,
                term,
                locale,
                single_provider,
                requires_review: requires_review || changed,
            })
        }
        other => Ok(other),
    }
}

/// Convenience wrapper used by handlers/tests.
pub fn resolve_entry(
    catalog: &StorefrontCatalog,
    hint: &EntryHint,
) -> Result<EntryResolution, StorefrontContextError> {
    resolve_entry_with_catalog(catalog, hint)
}

/// Changing seller clears price, promotion and offer together and requires
/// explicit review. Kept as a pure helper for the JS/UI contract tests.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SelectionTransition {
    pub provider_changed: bool,
    pub offer_changed: bool,
    pub requires_review: bool,
    pub cleared_offer: bool,
    pub cleared_price: bool,
    pub cleared_promotion: bool,
}

pub fn selection_transition(
    previous_provider: Option<&str>,
    previous_offer: Option<&str>,
    next_provider: &str,
    next_offer: Option<&str>,
) -> SelectionTransition {
    let provider_changed =
        previous_provider.is_some_and(|previous| previous != next_provider);
    if provider_changed {
        return SelectionTransition {
            provider_changed: true,
            offer_changed: true,
            requires_review: true,
            cleared_offer: previous_offer.is_some(),
            cleared_price: true,
            cleared_promotion: true,
        };
    }
    if previous_offer.is_some() && next_offer.is_none() {
        return SelectionTransition {
            provider_changed: false,
            offer_changed: true,
            requires_review: true,
            cleared_offer: true,
            cleared_price: true,
            cleared_promotion: true,
        };
    }
    let offer_changed = previous_offer != next_offer;
    SelectionTransition {
        provider_changed: false,
        offer_changed,
        requires_review: offer_changed,
        cleared_offer: false,
        cleared_price: false,
        cleared_promotion: false,
    }
}

/// Existing account ownership wins over a referral link. A different seller
/// needs an explicit separate purchase flow when eligible.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum ExistingAccountDecision {
    ContinueSelected {
        provider_handle: String,
        offer_handle: Option<String>,
    },
    ExistingOwnershipWins {
        account_provider_handle: String,
        selected_provider_handle: String,
        offer_eligible_for_separate_purchase: bool,
        separate_purchase_flow: bool,
    },
}

pub fn reconcile_existing_account(
    existing_provider_handle: Option<&str>,
    selected_provider_handle: &str,
    selected_offer_available: bool,
) -> ExistingAccountDecision {
    match existing_provider_handle {
        Some(existing) if existing != selected_provider_handle => ExistingAccountDecision::ExistingOwnershipWins {
            account_provider_handle: existing.to_string(),
            selected_provider_handle: selected_provider_handle.to_string(),
            offer_eligible_for_separate_purchase: selected_offer_available,
            separate_purchase_flow: selected_offer_available,
        },
        _ => ExistingAccountDecision::ContinueSelected {
            provider_handle: selected_provider_handle.to_string(),
            offer_handle: None,
        },
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Signed token, cookie and handoff safety
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedSelectionToken {
    pub selection_id: Uuid,
    pub expires_at: DateTime<Utc>,
}

fn hmac_sha256(secret: &[u8], message: &[u8]) -> Result<Vec<u8>, StorefrontContextError> {
    if secret.is_empty() {
        return Err(StorefrontContextError::internal(
            "Storefront selection signing secret is not configured.",
        ));
    }
    let mut mac = Hmac::<Sha256>::new_from_slice(secret)
        .map_err(|_| StorefrontContextError::internal("Storefront signing key is invalid."))?;
    mac.update(message);
    Ok(mac.finalize().into_bytes().to_vec())
}

pub fn signature_bytes(secret: &[u8], message: &[u8]) -> Result<Vec<u8>, StorefrontContextError> {
    hmac_sha256(secret, message)
}

/// Derives a domain-separated key so the selection token never reuses the JWT
/// signing key directly.
pub fn derive_signing_secret(base: &[u8]) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(STOREFRONT_SIGNING_DOMAIN);
    hasher.update(base);
    hasher.finalize().to_vec()
}

pub fn sign_selection_token(
    selection_id: Uuid,
    expires_at: DateTime<Utc>,
    secret: &[u8],
) -> Result<String, StorefrontContextError> {
    if selection_id.is_nil() {
        return Err(StorefrontContextError::invalid_input(
            "A selection id is required.",
        ));
    }
    let expires_unix = expires_at.timestamp();
    if expires_unix <= 0 {
        return Err(StorefrontContextError::invalid_input(
            "The selection expiry is invalid.",
        ));
    }
    let signed_part = format!(
        "{}.{}.{}",
        STOREFRONT_TOKEN_VERSION,
        selection_id.simple(),
        expires_unix
    );
    let mac = hmac_sha256(secret, signed_part.as_bytes())?;
    Ok(format!("{}.{}", signed_part, URL_SAFE_NO_PAD.encode(mac)))
}

pub fn verify_selection_token(
    token: &str,
    secret: &[u8],
    now: DateTime<Utc>,
) -> Result<VerifiedSelectionToken, StorefrontContextError> {
    if token.is_empty() || token.len() > 512 || token.trim() != token {
        return Err(err(
            StorefrontErrorCode::InvalidContext,
            "The storefront selection token is malformed.",
        ));
    }
    let mut parts = token.split('.');
    let (Some(version), Some(id_part), Some(exp_part), Some(sig_part), None) =
        (parts.next(), parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(err(
            StorefrontErrorCode::InvalidContext,
            "The storefront selection token is malformed.",
        ));
    };
    if version != STOREFRONT_TOKEN_VERSION {
        return Err(err(
            StorefrontErrorCode::InvalidContext,
            "The storefront selection token version is not supported.",
        ));
    }
    let selection_id = Uuid::parse_str(id_part).map_err(|_| {
        err(
            StorefrontErrorCode::InvalidContext,
            "The storefront selection token is malformed.",
        )
    })?;
    if id_part != selection_id.simple().encode_lower(&mut Uuid::encode_buffer()) {
        return Err(err(
            StorefrontErrorCode::InvalidContext,
            "The storefront selection token is malformed.",
        ));
    }
    let expires_unix: i64 = exp_part.parse().map_err(|_| {
        err(
            StorefrontErrorCode::InvalidContext,
            "The storefront selection token is malformed.",
        )
    })?;
    if expires_unix <= 0 || exp_part != expires_unix.to_string() {
        return Err(err(
            StorefrontErrorCode::InvalidContext,
            "The storefront selection token is malformed.",
        ));
    }
    let signed_part = format!(
        "{}.{}.{}",
        STOREFRONT_TOKEN_VERSION,
        selection_id.simple(),
        expires_unix
    );
    let expected = hmac_sha256(secret, signed_part.as_bytes())?;
    let expected_sig = URL_SAFE_NO_PAD.encode(expected);
    if expected_sig.is_empty() || !botsecurity::constant_time::eq_str(sig_part, &expected_sig) {
        return Err(err(
            StorefrontErrorCode::InvalidContext,
            "The storefront selection token signature is invalid.",
        ));
    }
    let expires_at = DateTime::<Utc>::from_timestamp(expires_unix, 0).ok_or_else(|| {
        err(
            StorefrontErrorCode::InvalidContext,
            "The storefront selection token expiry is invalid.",
        )
    })?;
    if now >= expires_at {
        return Err(err(
            StorefrontErrorCode::ExpiredContext,
            "The storefront selection expired. Choose the seller and offer again.",
        )
        .review());
    }
    Ok(VerifiedSelectionToken {
        selection_id,
        expires_at,
    })
}

pub fn new_opaque_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn is_valid_opaque_token(raw: &str) -> bool {
    let token = raw.trim();
    (16..=128).contains(&token.len())
        && token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub fn sha256_hex(input: &[u8]) -> String {
    format!("{:x}", Sha256::digest(input))
}

pub fn hash_selection_token(token: &str) -> String {
    sha256_hex(token.as_bytes())
}

pub fn hash_flow_token(token: &str) -> String {
    sha256_hex(format!("gb-storefront-flow:{token}").as_bytes())
}

fn selection_cookie_attributes(max_age_secs: i64, host: Option<&str>) -> String {
    let mut value = format!(
        "Path={STOREFRONT_COOKIE_PATH}; Max-Age={}; HttpOnly; Secure; SameSite=Lax",
        max_age_secs.max(0)
    );
    if let Some(domain) = botsecurity_auth::sso_cookie::sso_cookie_domain_for_host(host) {
        value.push_str(&format!("; Domain={domain}"));
    }
    value
}

pub fn selection_cookie_header(
    token: &str,
    expires_at: DateTime<Utc>,
    host: Option<&str>,
    now: DateTime<Utc>,
) -> Option<HeaderValue> {
    let max_age = (expires_at - now).num_seconds().max(0);
    let value = format!(
        "{STOREFRONT_SELECTION_COOKIE}={token}; {}",
        selection_cookie_attributes(max_age, host)
    );
    HeaderValue::from_str(&value).ok()
}

pub fn flow_cookie_header(token: &str, host: Option<&str>) -> Option<HeaderValue> {
    let value = format!(
        "{STOREFRONT_FLOW_COOKIE}={token}; {}",
        selection_cookie_attributes(STOREFRONT_FLOW_TTL_SECONDS, host)
    );
    HeaderValue::from_str(&value).ok()
}

/// Clears the selection cookie in both host-only and configured parent-domain
/// scopes, matching the SSO cookie clearing contract.
pub fn clearing_selection_cookie_headers(host: Option<&str>) -> Vec<HeaderValue> {
    let host_only = format!(
        "{STOREFRONT_SELECTION_COOKIE}=; Path={STOREFRONT_COOKIE_PATH}; Max-Age=0; HttpOnly; Secure; SameSite=Lax"
    );
    let mut values: Vec<HeaderValue> = HeaderValue::from_str(&host_only)
        .ok()
        .into_iter()
        .collect();
    if let Some(domain) = botsecurity_auth::sso_cookie::sso_cookie_domain_for_host(host) {
        if let Ok(scoped) =
            HeaderValue::from_str(&format!("{host_only}; Domain={domain}"))
        {
            values.push(scoped);
        }
    }
    values
}

pub fn clearing_flow_cookie_headers(host: Option<&str>) -> Vec<HeaderValue> {
    let host_only = format!(
        "{STOREFRONT_FLOW_COOKIE}=; Path={STOREFRONT_COOKIE_PATH}; Max-Age=0; HttpOnly; Secure; SameSite=Lax"
    );
    let mut values: Vec<HeaderValue> = HeaderValue::from_str(&host_only)
        .ok()
        .into_iter()
        .collect();
    if let Some(domain) = botsecurity_auth::sso_cookie::sso_cookie_domain_for_host(host) {
        if let Ok(scoped) =
            HeaderValue::from_str(&format!("{host_only}; Domain={domain}"))
        {
            values.push(scoped);
        }
    }
    values
}

pub fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    for value in headers.get_all(header::COOKIE) {
        let Ok(raw) = value.to_str() else {
            continue;
        };
        for pair in raw.split(';') {
            let Some((key, value)) = pair.split_once('=') else {
                continue;
            };
            if key.trim() == name {
                let value = value.trim();
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
    }
    None
}

fn normalize_origin(raw: &str) -> Result<String, StorefrontContextError> {
    let parsed = url::Url::parse(raw.trim()).map_err(|_| {
        err(
            StorefrontErrorCode::UnsupportedOrigin,
            "The origin is not a valid URL origin.",
        )
    })?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(err(
            StorefrontErrorCode::UnsupportedOrigin,
            "Origins cannot include user info.",
        ));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(err(
            StorefrontErrorCode::UnsupportedOrigin,
            "Origins cannot include a query or fragment.",
        ));
    }
    if parsed.path() != "/" && !parsed.path().is_empty() {
        return Err(err(
            StorefrontErrorCode::UnsupportedOrigin,
            "Origins cannot include a path.",
        ));
    }
    let scheme = parsed.scheme();
    let host = parsed.host_str().unwrap_or_default();
    let local = host == "localhost"
        || host == "127.0.0.1"
        || host == "[::1]"
        || host == "::1";
    if scheme != "https" && !(scheme == "http" && local) {
        return Err(err(
            StorefrontErrorCode::UnsupportedOrigin,
            "Only HTTPS origins are accepted (HTTP is limited to local development).",
        ));
    }
    Ok(parsed.origin().ascii_serialization())
}

pub fn same_origin(left: &str, right: &str) -> Result<bool, StorefrontContextError> {
    Ok(normalize_origin(left)? == normalize_origin(right)?)
}

fn valid_public_query_value(key: &str, value: &str) -> bool {
    if value.is_empty() || value.len() > 512 {
        return false;
    }
    if value.chars().any(|ch| ch.is_control() || ch == '\\' || ch == '@') {
        return false;
    }
    match key {
        "provider" | "offer" | "plan" | "locale" => value.len() <= 80
            && value
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.')),
        "template" | "authRequestID" | "authRequest" => value.len() <= 160
            && value
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '/')),
        "embedded" => value == "1" || value == "true",
        _ => false,
    }
}

pub fn safe_return_path(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty()
        || raw.len() > 512
        || !raw.starts_with('/')
        || raw.starts_with("//")
        || raw.contains('\\')
        || raw.contains('#')
        || raw.chars().any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return None;
    }
    let (path, raw_query) = match raw.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (raw, None),
    };
    let path_allowed = APPROVED_HANDOFF_PATHS.iter().any(|allowed| {
        path == *allowed
            || (path.starts_with(allowed)
                && path.as_bytes().get(allowed.len()).copied() == Some(b'/'))
    });
    if !path_allowed || path.contains("//") || path.contains("..") || path.contains('%') {
        return None;
    }
    let mut pairs: Vec<(String, String)> = Vec::new();
    if let Some(query) = raw_query {
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            if !PUBLIC_HANDOFF_QUERY_KEYS.contains(&key.as_ref()) {
                continue;
            }
            if !valid_public_query_value(key.as_ref(), value.as_ref()) {
                continue;
            }
            if !pairs.iter().any(|(existing, _)| existing == key.as_ref()) {
                pairs.push((key.as_ref().to_string(), value.as_ref().to_string()));
            }
        }
    }
    if pairs.is_empty() {
        return Some(path.to_string());
    }
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for (key, value) in pairs {
        serializer.append_pair(&key, &value);
    }
    Some(format!("{}?{}", path, serializer.finish()))
}

fn filter_public_query(raw: Option<&str>) -> Vec<(String, String)> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (key, value) in url::form_urlencoded::parse(raw.as_bytes()) {
        if !PUBLIC_HANDOFF_QUERY_KEYS.contains(&key.as_ref()) {
            continue;
        }
        if !valid_public_query_value(key.as_ref(), value.as_ref()) {
            continue;
        }
        if !pairs.iter().any(|(existing, _)| existing == key.as_ref()) {
            pairs.push((key.as_ref().to_string(), value.as_ref().to_string()));
        }
    }
    pairs
}

/// Builds a shareable HTTPS signup link on the configured login origin. Only
/// public handles and locale are put in the URL; prices, identity and auth
/// material are never encoded here.
pub fn build_share_link(
    login_origin: &str,
    provider_handle: &str,
    offer_handle: Option<&str>,
    locale: Option<&str>,
) -> Result<String, StorefrontContextError> {
    let origin = normalize_origin(login_origin)?;
    let provider = normalize_public_handle(provider_handle)?;
    let offer = offer_handle.map(normalize_public_handle).transpose()?;
    let locale = locale.map(|raw| normalize_locale(Some(raw))).transpose()?;
    let mut url = url::Url::parse(&origin).map_err(|_| {
        err(
            StorefrontErrorCode::UnsupportedOrigin,
            "The login origin is not a valid URL origin.",
        )
    })?;
    url.set_path("/signup");
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("provider", &provider);
        if let Some(offer) = offer.as_deref() {
            query.append_pair("offer", offer);
        }
        if let Some(locale) = locale.as_deref() {
            query.append_pair("locale", locale);
        }
    }
    Ok(url.to_string())
}

/// Builds the server-approved destination inside the signup/login surface.
/// Stale provider/offer query keys from the caller are replaced by the
/// resolved selection; non-public/auth/price keys are dropped.
pub fn approved_destination_for(
    requested: Option<&str>,
    provider_handle: &str,
    offer_handle: Option<&str>,
    locale: &str,
) -> Result<String, StorefrontContextError> {
    let provider = normalize_public_handle(provider_handle)?;
    let offer = offer_handle.map(normalize_public_handle).transpose()?;
    let locale = normalize_locale(Some(locale))?;
    let base = match requested {
        Some(raw) => safe_return_path(raw).ok_or_else(|| {
            err(
                StorefrontErrorCode::HandoffRejected,
                "The requested return destination is not an approved local path.",
            )
        })?,
        None => "/signup".to_string(),
    };
    let (path, raw_query) = match base.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (base.as_str(), None),
    };
    let mut pairs = filter_public_query(raw_query);
    pairs.retain(|(key, _)| key != "provider" && key != "offer" && key != "locale");
    pairs.push(("provider".to_string(), provider));
    if let Some(offer) = offer {
        pairs.push(("offer".to_string(), offer));
    }
    pairs.push(("locale".to_string(), locale));
    // Stable order makes tests and caches deterministic.
    pairs.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for (key, value) in pairs {
        serializer.append_pair(&key, &value);
    }
    Ok(format!("{}?{}", path, serializer.finish()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandoffOriginRelationship {
    SameOrigin,
    TrustedLoginOrigin,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthHandoff {
    pub url: String,
    pub relationship: HandoffOriginRelationship,
    pub cookies_shared: bool,
}

/// Validates a handoff target against the configured login origin. The target
/// path must be a safe relative path; an absolute URL, protocol-relative path
/// or foreign origin is refused. Cross-origin handoff only carries public
/// handles in the URL, never the selection token.
pub fn build_auth_handoff(
    current_origin: &str,
    trusted_login_origin: &str,
    requested_path: &str,
) -> Result<AuthHandoff, StorefrontContextError> {
    let current = normalize_origin(current_origin)?;
    let login = normalize_origin(trusted_login_origin)?;
    let safe_path = safe_return_path(requested_path).ok_or_else(|| {
        err(
            StorefrontErrorCode::HandoffRejected,
            "Only approved relative signup or login destinations can be used.",
        )
    })?;
    let relationship = if current == login {
        HandoffOriginRelationship::SameOrigin
    } else {
        HandoffOriginRelationship::TrustedLoginOrigin
    };
    Ok(AuthHandoff {
        url: format!("{}{}", login, safe_path),
        relationship,
        cookies_shared: handoff_cookies_shared(current_origin, trusted_login_origin),
    })
}

/// True when the two origins are the same host or both are under the configured
/// SSO parent domain, so the HttpOnly selection cookie can cross the hop. A
/// partner origin outside that parent never shares the cookie.
pub fn handoff_cookies_shared(current_origin: &str, login_origin: &str) -> bool {
    let (Ok(current), Ok(login)) = (normalize_origin(current_origin), normalize_origin(login_origin))
    else {
        return false;
    };
    let (Ok(current), Ok(login)) = (url::Url::parse(&current), url::Url::parse(&login)) else {
        return false;
    };
    if current.origin().ascii_serialization() == login.origin().ascii_serialization() {
        return true;
    }
    let current_host = current.host_str().map(str::to_ascii_lowercase);
    let login_host = login.host_str().map(str::to_ascii_lowercase);
    let current_domain =
        botsecurity_auth::sso_cookie::sso_cookie_domain_for_host(current_host.as_deref());
    let login_domain =
        botsecurity_auth::sso_cookie::sso_cookie_domain_for_host(login_host.as_deref());
    current_domain.is_some() && current_domain == login_domain
}

// ─────────────────────────────────────────────────────────────────────────────
// DB loaders and selection persistence
// ─────────────────────────────────────────────────────────────────────────────

#[derive(diesel::QueryableByName)]
struct ProviderRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    installation_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    commercial_branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    slug: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    opted_in: bool,
    #[diesel(sql_type = diesel::sql_types::Text)]
    trading_name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    supported_languages: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    region: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    service_mode: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    support_channel: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    seller_terms_url: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    seller_terms_version: String,
}

#[derive(diesel::QueryableByName)]
struct DomainRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    provider_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    normalized_host: String,
}

/// Stable public offer handle derived from a Products offer code. Valid
/// lowercase codes stay unchanged; other codes become a URL-safe slug with a
/// short deterministic hash suffix so two codes cannot silently collide.
pub fn storefront_offer_handle(offer_code: &str) -> String {
    let lowered = offer_code.trim().to_ascii_lowercase();
    let valid = !lowered.is_empty()
        && lowered.len() <= 120
        && !lowered.starts_with('-')
        && !lowered.ends_with('-')
        && lowered
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-');
    if valid {
        return lowered;
    }
    let mut base = String::new();
    let mut previous_dash = false;
    for ch in lowered.chars() {
        let mapped = if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            Some(ch)
        } else if matches!(ch, '-' | '_' | ' ' | '.' | '/') {
            Some('-')
        } else {
            None
        };
        if let Some(ch) = mapped {
            if ch == '-' {
                if !base.is_empty() && !previous_dash {
                    base.push('-');
                    previous_dash = true;
                }
            } else {
                base.push(ch);
                previous_dash = false;
            }
        }
    }
    let base = base.trim_matches('-');
    let suffix = format!("{:x}", Sha256::digest(offer_code.trim().as_bytes()));
    let suffix = &suffix[..8];
    let keep = 120usize.saturating_sub(suffix.len() + 1);
    let truncated: String = base.chars().take(keep).collect();
    let truncated = truncated.trim_end_matches('-');
    if truncated.is_empty() {
        format!("offer-{suffix}")
    } else {
        format!("{truncated}-{suffix}")
    }
}

fn public_offer_to_storefront(
    provider_id: Uuid,
    offer_id: Uuid,
    offer: botbilling::commerce::PublicOffer,
) -> StorefrontOfferRecord {
    StorefrontOfferRecord {
        id: offer_id,
        provider_id,
        handle: storefront_offer_handle(&offer.offer_code),
        display_name: offer.public_name,
        status: "published".to_string(),
        price_cents: offer.unit_amount_minor,
        currency: offer.currency.trim().to_ascii_uppercase(),
        billing_period: offer.interval.as_str().to_string(),
        revision: offer.revision.min(i64::MAX as u64) as i64,
    }
}

#[cfg(feature = "saas")]
fn load_storefront_offers(
    conn: &mut PgConnection,
    provider_branches: &HashMap<Uuid, Vec<Uuid>>,
    now: DateTime<Utc>,
) -> Result<Vec<StorefrontOfferRecord>, StorefrontContextError> {
    let published = botproducts::cloud_offers::CloudOfferStore::published_catalog_offers(conn, now)
        .map_err(|error| StorefrontContextError::internal(format!("storefront offers: {error}")))?;
    let mut offers = Vec::new();
    for (seller_branch_id, offer_id, offer) in published {
        let Some(provider_ids) = provider_branches.get(&seller_branch_id) else {
            continue;
        };
        for provider_id in provider_ids {
            offers.push(public_offer_to_storefront(*provider_id, offer_id, offer.clone()));
        }
    }
    offers.sort_by(|a, b| {
        a.provider_id
            .cmp(&b.provider_id)
            .then_with(|| a.price_cents.cmp(&b.price_cents))
            .then_with(|| a.handle.cmp(&b.handle))
            .then_with(|| a.revision.cmp(&b.revision))
    });
    Ok(offers)
}

#[cfg(not(feature = "saas"))]
fn load_storefront_offers(
    conn: &mut PgConnection,
    provider_branches: &HashMap<Uuid, Vec<Uuid>>,
    now: DateTime<Utc>,
) -> Result<Vec<StorefrontOfferRecord>, StorefrontContextError> {
    let _ = (conn, provider_branches, now);
    Ok(Vec::new())
}

pub fn load_storefront_catalog(
    conn: &mut PgConnection,
    installation_id: Uuid,
) -> Result<StorefrontCatalog, StorefrontContextError> {
    let provider_rows = diesel::sql_query(
        "SELECT p.id, p.installation_id, p.commercial_branch_id, p.slug, p.status, \
                COALESCE(pr.opted_in, FALSE) AS opted_in, \
                COALESCE(NULLIF(pr.trading_name, ''), p.display_name) AS trading_name, \
                COALESCE(array_to_string(pr.supported_languages, ','), 'en') AS supported_languages, \
                COALESCE(pr.region, '') AS region, \
                COALESCE(pr.service_mode, 'managed') AS service_mode, \
                COALESCE(pr.support_channel, '') AS support_channel, \
                COALESCE(pr.seller_terms_url, '') AS seller_terms_url, \
                COALESCE(pr.seller_terms_version, '') AS seller_terms_version \
           FROM saas_providers p \
           LEFT JOIN storefront_provider_profiles pr \
                  ON pr.provider_id = p.id AND pr.installation_id = p.installation_id \
          WHERE p.installation_id = $1 \
          ORDER BY p.slug, p.id",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .load::<ProviderRow>(conn)
    .map_err(|error| StorefrontContextError::internal(format!("storefront providers: {error}")))?;

    let domain_rows = diesel::sql_query(
        "SELECT d.provider_id, d.normalized_host \
           FROM saas_provider_domains d \
           JOIN saas_providers p ON p.id = d.provider_id \
          WHERE p.installation_id = $1 \
            AND d.verified_at IS NOT NULL AND d.revoked_at IS NULL \
          ORDER BY d.normalized_host",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .load::<DomainRow>(conn)
    .map_err(|error| StorefrontContextError::internal(format!("storefront domains: {error}")))?;

    let mut provider_branches: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for row in &provider_rows {
        provider_branches
            .entry(row.commercial_branch_id)
            .or_default()
            .push(row.id);
    }

    let mut domains: HashMap<Uuid, Vec<String>> = HashMap::new();
    for row in domain_rows {
        domains
            .entry(row.provider_id)
            .or_default()
            .push(row.normalized_host);
    }

    let mut providers = Vec::with_capacity(provider_rows.len());
    for row in provider_rows {
        let status = ProviderStatus::parse(&row.status).ok_or_else(|| {
            StorefrontContextError::internal(format!(
                "storefront provider {} has an unknown status",
                row.slug
            ))
        })?;
        let supported_languages = row
            .supported_languages
            .split(',')
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.to_ascii_lowercase())
            .collect::<Vec<_>>();
        providers.push(StorefrontProviderRecord {
            id: row.id,
            installation_id: row.installation_id,
            handle: row.slug,
            display_name: row.trading_name.clone(),
            status,
            opted_in: row.opted_in,
            trading_name: row.trading_name,
            supported_languages: if supported_languages.is_empty() {
                vec!["en".to_string()]
            } else {
                supported_languages
            },
            region: row.region,
            service_mode: row.service_mode,
            support_channel: row.support_channel,
            seller_terms_url: row.seller_terms_url,
            seller_terms_version: row.seller_terms_version,
            verified_domains: domains.remove(&row.id).unwrap_or_default(),
        });
    }

    let offers = load_storefront_offers(conn, &provider_branches, Utc::now())?;

    Ok(StorefrontCatalog {
        installation_id,
        providers,
        offers,
    })
}

#[derive(diesel::QueryableByName, Clone)]
struct SelectionRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    installation_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    provider_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    provider_handle: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    offer_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    offer_handle: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::BigInt>)]
    offer_revision: Option<i64>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    locale: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    term: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    approved_destination: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    flow_hash: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    token_hash: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidatedSelection {
    #[serde(skip_serializing)]
    pub id: Uuid,
    #[serde(skip_serializing)]
    pub installation_id: Uuid,
    #[serde(skip_serializing)]
    pub provider_id: Uuid,
    #[serde(skip_serializing)]
    pub offer_id: Option<Uuid>,
    pub provider_handle: String,
    pub offer_handle: Option<String>,
    pub offer_revision: Option<i64>,
    pub locale: String,
    pub currency: String,
    pub term: String,
    pub price_basis: String,
    pub approved_destination: String,
    pub expires_at: DateTime<Utc>,
    #[serde(default)]
    pub requires_review: bool,
}

impl ValidatedSelection {
    pub fn public_json(&self) -> serde_json::Value {
        serde_json::json!({
            "provider_handle": self.provider_handle.clone(),
            "offer_handle": self.offer_handle.clone(),
            "offer_revision": self.offer_revision,
            "locale": self.locale.clone(),
            "currency": self.currency.clone(),
            "term": self.term.clone(),
            "price_basis": self.price_basis.clone(),
            "approved_destination": self.approved_destination.clone(),
            "expires_at": self.expires_at,
            "requires_review": self.requires_review,
        })
    }
}

fn load_selection_row(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<SelectionRow>, StorefrontContextError> {
    diesel::sql_query(
        "SELECT id, installation_id, provider_id, provider_handle, offer_id, offer_handle, \
                offer_revision, locale, currency, term, price_basis, approved_destination, \
                flow_hash, token_hash, status, expires_at \
           FROM storefront_selections WHERE id = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .get_result::<SelectionRow>(conn)
    .optional()
    .map_err(|error| StorefrontContextError::internal(format!("storefront selection lookup: {error}")))
}

fn revalidate_selection_against_catalog(
    row: &SelectionRow,
    catalog: &StorefrontCatalog,
) -> Result<ValidatedSelection, StorefrontContextError> {
    if row.installation_id != catalog.installation_id {
        return Err(err(
            StorefrontErrorCode::InvalidContext,
            "The storefront selection is not valid for this installation.",
        ));
    }
    let provider = catalog.provider_by_id(row.provider_id).ok_or_else(|| {
        err(
            StorefrontErrorCode::ProviderUnavailable,
            "The selected seller is no longer available. Choose another seller.",
        )
        .with_provider(row.provider_handle.clone())
    })?;
    if !provider.is_public() {
        return Err(err(
            StorefrontErrorCode::ProviderUnavailable,
            "The selected seller is not currently accepting new signups. Choose another seller.",
        )
        .with_provider(provider.handle.clone()));
    }
    if provider.handle != row.provider_handle {
        return Err(err(
            StorefrontErrorCode::ProviderUnavailable,
            "The selected seller changed its public handle. Review the seller before continuing.",
        )
        .with_provider(provider.handle.clone())
        .correction_required());
    }

    let (offer_handle, offer_revision, currency, term, price_basis) = match row.offer_id {
        Some(offer_id) => {
            let offer = catalog
                .offers
                .iter()
                .find(|offer| offer.id == offer_id && offer.provider_id == provider.id)
                .ok_or_else(|| {
                    err(
                        StorefrontErrorCode::OfferUnavailable,
                        "The selected offer is no longer available from this seller. Choose another offer.",
                    )
                    .with_provider(provider.handle.clone())
                    .with_offer(row.offer_handle.as_deref())
                    .choose_another_offer()
                })?;
            if !offer.is_public() {
                return Err(err(
                    StorefrontErrorCode::OfferUnavailable,
                    "The selected offer was paused or retired by this seller. Choose another offer.",
                )
                .with_provider(provider.handle.clone())
                .with_offer(Some(offer.handle.as_str()))
                .choose_another_offer());
            }
            if row.offer_handle.as_deref() != Some(offer.handle.as_str()) {
                return Err(err(
                    StorefrontErrorCode::OfferUnavailable,
                    "The selected offer changed. Choose another offer from this seller.",
                )
                .with_provider(provider.handle.clone())
                .with_offer(Some(offer.handle.as_str()))
                .choose_another_offer());
            }
            if row.offer_revision != Some(offer.revision) {
                let mut stale = err(
                    StorefrontErrorCode::OfferRevisionStale,
                    "The selected offer changed since it was chosen. Review the current offer from the same seller.",
                )
                .with_provider(provider.handle.clone())
                .with_offer(Some(offer.handle.as_str()))
                .review();
                stale.current_revision = Some(offer.revision);
                return Err(stale);
            }
            let period = offer.normalized_period()?;
            (
                Some(offer.handle.clone()),
                Some(offer.revision),
                offer.currency.trim().to_ascii_uppercase(),
                period,
                offer.price_basis(),
            )
        }
        None => (None, None, String::new(), row.term.clone(), String::new()),
    };

    let locale = normalize_locale(Some(row.locale.as_str())).map_err(|_| {
        err(
            StorefrontErrorCode::InvalidContext,
            "The storefront selection locale is invalid.",
        )
    })?;
    let approved_destination = approved_destination_for(
        Some(row.approved_destination.as_str()),
        &provider.handle,
        offer_handle.as_deref(),
        &locale,
    )?;

    Ok(ValidatedSelection {
        id: row.id,
        installation_id: row.installation_id,
        provider_id: provider.id,
        offer_id: row.offer_id,
        provider_handle: provider.handle.clone(),
        offer_handle,
        offer_revision,
        locale,
        currency,
        term,
        price_basis,
        approved_destination,
        expires_at: row.expires_at,
        requires_review: false,
    })
}

/// Loads and validates the signed selection cookie + browser flow binding and
/// re-resolves the provider/offer server-side. Never substitutes another seller.
pub fn load_validated_selection(
    conn: &mut PgConnection,
    signing_secret: &[u8],
    token: &str,
    flow_token: Option<&str>,
    now: DateTime<Utc>,
) -> Result<ValidatedSelection, StorefrontContextError> {
    let verified = verify_selection_token(token, signing_secret, now)?;
    let flow_token = flow_token
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            err(
                StorefrontErrorCode::FlowMismatch,
                "This browser flow does not hold the selection. Start again from the seller link.",
            )
        })?;
    let row = load_selection_row(conn, verified.selection_id)?.ok_or_else(|| {
        err(
            StorefrontErrorCode::InvalidContext,
            "The storefront selection was not found. Start again from the seller link.",
        )
    })?;
    if row.installation_id != local_installation_id() {
        return Err(err(
            StorefrontErrorCode::InvalidContext,
            "The storefront selection is not valid for this installation.",
        ));
    }
    let expected_hash = hash_selection_token(token);
    if !botsecurity::constant_time::eq_str(&row.token_hash, &expected_hash) {
        return Err(err(
            StorefrontErrorCode::InvalidContext,
            "The storefront selection is invalid.",
        ));
    }
    if row.status != "active" {
        return Err(match row.status.as_str() {
            "consumed" => err(
                StorefrontErrorCode::ExpiredContext,
                "This selection was already used. Choose the seller and offer again.",
            ),
            _ => err(
                StorefrontErrorCode::InvalidContext,
                "This selection was replaced by a newer choice.",
            ),
        });
    }
    if row.expires_at <= now || verified.expires_at <= now {
        return Err(err(
            StorefrontErrorCode::ExpiredContext,
            "The storefront selection expired. Choose the seller and offer again.",
        )
        .with_provider(row.provider_handle.clone())
        .with_offer(row.offer_handle.as_deref())
        .review());
    }
    let flow_hash = hash_flow_token(flow_token);
    if !botsecurity::constant_time::eq_str(&row.flow_hash, &flow_hash) {
        return Err(err(
            StorefrontErrorCode::FlowMismatch,
            "This selection belongs to another browser flow. Start again from the seller link.",
        )
        .with_provider(row.provider_handle.clone())
        .with_offer(row.offer_handle.as_deref()));
    }
    let catalog = load_storefront_catalog(conn, row.installation_id)?;
    revalidate_selection_against_catalog(&row, &catalog)
}

/// Rechecks that the selection agrees with explicit signup fields before any
/// customer/account/invoice is created. A different seller is a typed
/// provider conflict, never a silent switch.
pub fn recheck_selection_for_signup(
    selection: &ValidatedSelection,
    expected_provider: Option<&str>,
    expected_offer: Option<&str>,
) -> Result<(), StorefrontContextError> {
    if let Some(raw_provider) = expected_provider
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let expected = normalize_public_handle(raw_provider)?;
        if expected != selection.provider_handle {
            let mut conflict = err(
                StorefrontErrorCode::ProviderConflict,
                "The signup form names a different seller than the verified selection. Review the seller before creating the account.",
            )
            .with_provider(selection.provider_handle.clone())
            .correction_required()
            .review();
            conflict.requested_provider_handle = Some(expected);
            return Err(conflict);
        }
    }
    if let Some(raw_offer) = expected_offer
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let expected = normalize_public_handle(raw_offer)?;
        if selection.offer_handle.as_deref() != Some(expected.as_str()) {
            return Err(err(
                StorefrontErrorCode::SelectionMismatch,
                "The signup form names a different offer than the verified selection. Review the offer before creating the account.",
            )
            .with_provider(selection.provider_handle.clone())
            .with_offer(selection.offer_handle.as_deref())
            .review());
        }
    }
    Ok(())
}

/// Revalidates a stored selection by its server-side id before deferred
/// allocation creates a customer relationship or invoice. The original
/// selection cookie and browser-flow binding were already verified at signup
/// creation; expiry, revocation, offer revision and seller/offer agreement are
/// checked again here because allocation happens after email verification.
pub fn revalidate_stored_selection(
    conn: &mut PgConnection,
    selection_id: Uuid,
    expected_provider: Option<&str>,
    expected_offer: Option<&str>,
    now: DateTime<Utc>,
) -> Result<ValidatedSelection, StorefrontContextError> {
    let row = load_selection_row(conn, selection_id)?.ok_or_else(|| {
        err(
            StorefrontErrorCode::InvalidContext,
            "The storefront selection was not found. Start again from the seller link.",
        )
    })?;
    if row.installation_id != local_installation_id() {
        return Err(err(
            StorefrontErrorCode::InvalidContext,
            "The storefront selection is not valid for this installation.",
        ));
    }
    if row.status != "active" {
        return Err(match row.status.as_str() {
            "consumed" => err(
                StorefrontErrorCode::ExpiredContext,
                "This selection was already used. Choose the seller and offer again.",
            ),
            _ => err(
                StorefrontErrorCode::InvalidContext,
                "This selection was replaced by a newer choice.",
            ),
        });
    }
    if row.expires_at <= now {
        return Err(err(
            StorefrontErrorCode::ExpiredContext,
            "The storefront selection expired. Choose the seller and offer again.",
        )
        .with_provider(row.provider_handle.clone())
        .with_offer(row.offer_handle.as_deref())
        .review());
    }
    let catalog = load_storefront_catalog(conn, row.installation_id)?;
    let selection = revalidate_selection_against_catalog(&row, &catalog)?;
    recheck_selection_for_signup(&selection, expected_provider, expected_offer)?;
    Ok(selection)
}

/// Reads the HttpOnly selection + flow cookies from a signup request, validates
/// and re-resolves the seller/offer, then rechecks any explicit form fields.
/// Returns `Ok(None)` when the request did not carry a selection. Wiring this
/// before the signup transaction guarantees a stale/conflicting/expired seller
/// can never create a customer account or invoice.
pub fn selection_from_headers_for_signup(
    conn: &mut PgConnection,
    service: &SaasService,
    headers: &HeaderMap,
    expected_provider: Option<&str>,
    expected_offer: Option<&str>,
    now: DateTime<Utc>,
) -> Result<Option<ValidatedSelection>, StorefrontContextError> {
    let Some(token) = cookie_value(headers, STOREFRONT_SELECTION_COOKIE) else {
        return Ok(None);
    };
    let flow_token = cookie_value(headers, STOREFRONT_FLOW_COOKIE);
    let secret = service_signing_secret(service);
    let selection = load_validated_selection(conn, &secret, &token, flow_token.as_deref(), now)?;
    recheck_selection_for_signup(&selection, expected_provider, expected_offer)?;
    Ok(Some(selection))
}

#[derive(Debug, Clone, Default)]
pub struct IssueSelectionInput {
    pub host: Option<String>,
    pub provider: Option<String>,
    pub offer: Option<String>,
    pub offer_revision: Option<i64>,
    pub locale: Option<String>,
    pub term: Option<String>,
    pub return_to: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssuedSelection {
    #[serde(skip_serializing)]
    pub token: String,
    #[serde(skip_serializing)]
    pub flow_token: String,
    #[serde(skip_serializing)]
    pub new_flow_token: bool,
    pub selection: ValidatedSelection,
    pub transition: SelectionTransition,
    pub single_provider: bool,
}

/// Resolves fresh provider/offer data, transitions stale price/offer state out
/// when the seller changes, signs a new opaque token and persists its hash with
/// the browser flow binding. Returns the token only for the HttpOnly cookie.
pub fn issue_selection(
    conn: &mut PgConnection,
    signing_secret: &[u8],
    input: &IssueSelectionInput,
    existing_flow_token: Option<&str>,
    previous: Option<&ValidatedSelection>,
    now: DateTime<Utc>,
) -> Result<IssuedSelection, StorefrontContextError> {
    let installation_id = local_installation_id();
    let catalog = load_storefront_catalog(conn, installation_id)?;
    let hint = EntryHint {
        host: input.host.clone(),
        provider: input.provider.clone(),
        offer: input.offer.clone(),
        offer_revision: input.offer_revision,
        term: input.term.clone(),
        locale: input.locale.clone(),
    };
    let resolution = resolve_entry_with_previous(
        &catalog,
        &hint,
        previous.map(|selection| selection.provider_handle.as_str()),
    )?;
    let EntryResolution::Resolved {
        provider_handle,
        offer_handle,
        offer_revision: _,
        term,
        locale,
        single_provider,
        requires_review,
    } = resolution
    else {
        return Err(err(
            StorefrontErrorCode::ChoiceRequired,
            "Choose a seller before continuing.",
        ));
    };
    let provider = catalog.provider_by_handle(&provider_handle).ok_or_else(|| {
        err(
            StorefrontErrorCode::ProviderUnavailable,
            "The selected seller is not available.",
        )
        .with_provider(provider_handle.clone())
    })?;
    let previous_provider = previous.map(|selection| selection.provider_handle.as_str());
    let provider_changed =
        previous_provider.is_some_and(|old| old != provider.handle.as_str());
    if provider_changed && offer_handle.is_some() {
        return Err(err(
            StorefrontErrorCode::SelectionMismatch,
            "Changing seller clears the previous offer and requires reviewing the new seller's offers first.",
        )
        .with_provider(provider.handle.clone())
        .with_offer(offer_handle.as_deref())
        .review());
    }
    let offer = match offer_handle.as_deref() {
        Some(handle) => Some(
            catalog
                .offers
                .iter()
                .find(|offer| offer.provider_id == provider.id && offer.handle == handle)
                .ok_or_else(|| {
                    err(
                        StorefrontErrorCode::OfferUnavailable,
                        "The selected offer is not available. Choose another offer.",
                    )
                    .with_provider(provider.handle.clone())
                    .with_offer(Some(handle))
                    .choose_another_offer()
                })?,
        ),
        None => None,
    };
    let previous_offer = previous.and_then(|selection| selection.offer_handle.as_deref());
    let transition = selection_transition(
        previous_provider,
        previous_offer,
        &provider.handle,
        offer_handle.as_deref(),
    );
    let approved_destination = approved_destination_for(
        input.return_to.as_deref(),
        &provider.handle,
        offer_handle.as_deref(),
        &locale,
    )?;
    let expires_at = now + Duration::seconds(STOREFRONT_SELECTION_TTL_SECONDS);
    let selection_id = Uuid::new_v4();
    let token = sign_selection_token(selection_id, expires_at, signing_secret)?;
    let token_hash = hash_selection_token(&token);
    let (flow_token, new_flow_token) = match existing_flow_token
        .map(str::trim)
        .filter(|value| is_valid_opaque_token(value))
    {
        Some(token) => (token.to_string(), false),
        None => (new_opaque_token(), true),
    };
    let flow_hash = hash_flow_token(&flow_token);
    let currency = offer
        .map(|offer| offer.currency.trim().to_ascii_uppercase())
        .unwrap_or_default();
    let price_basis = offer.map(StorefrontOfferRecord::price_basis).unwrap_or_default();
    let offer_id = offer.map(|offer| offer.id);
    let offer_handle = offer.map(|offer| offer.handle.clone());
    let offer_revision = offer.map(|offer| offer.revision);

    diesel::sql_query(
        "INSERT INTO storefront_selections \
         (id, installation_id, provider_id, provider_handle, offer_id, offer_handle, \
          offer_revision, locale, currency, term, price_basis, approved_destination, \
          flow_hash, token_hash, status, created_at, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, 'active', $15, $16)",
    )
    .bind::<diesel::sql_types::Uuid, _>(selection_id)
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .bind::<diesel::sql_types::Uuid, _>(provider.id)
    .bind::<diesel::sql_types::Text, _>(&provider.handle)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(offer_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(offer_handle.clone())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::BigInt>, _>(offer_revision)
    .bind::<diesel::sql_types::Text, _>(&locale)
    .bind::<diesel::sql_types::Text, _>(&currency)
    .bind::<diesel::sql_types::Text, _>(&term)
    .bind::<diesel::sql_types::Text, _>(&price_basis)
    .bind::<diesel::sql_types::Text, _>(&approved_destination)
    .bind::<diesel::sql_types::Text, _>(&flow_hash)
    .bind::<diesel::sql_types::Text, _>(&token_hash)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Timestamptz, _>(expires_at)
    .execute(conn)
    .map_err(|error| StorefrontContextError::internal(format!("storefront selection insert: {error}")))?;

    if let Some(previous) = previous {
        diesel::sql_query(
            "UPDATE storefront_selections SET status = 'superseded', superseded_by = $1 \
              WHERE id = $2 AND status = 'active'",
        )
        .bind::<diesel::sql_types::Uuid, _>(selection_id)
        .bind::<diesel::sql_types::Uuid, _>(previous.id)
        .execute(conn)
        .map_err(|error| {
            StorefrontContextError::internal(format!("storefront selection supersede: {error}"))
        })?;
    }

    let validated = ValidatedSelection {
        id: selection_id,
        installation_id,
        provider_id: provider.id,
        offer_id,
        provider_handle: provider.handle.clone(),
        offer_handle,
        offer_revision,
        locale,
        currency,
        term,
        price_basis,
        approved_destination,
        expires_at,
        requires_review: requires_review || transition.requires_review,
    };
    Ok(IssuedSelection {
        token,
        flow_token,
        new_flow_token,
        selection: validated,
        transition,
        single_provider,
    })
}

/// Marks a validated selection consumed once the customer/account/invoice was
/// created in the same signup flow. A repeat signup cannot reuse it.
pub fn consume_selection(
    conn: &mut PgConnection,
    selection_id: Uuid,
    now: DateTime<Utc>,
) -> Result<(), StorefrontContextError> {
    let affected = diesel::sql_query(
        "UPDATE storefront_selections SET status = 'consumed', consumed_at = $1 \
          WHERE id = $2 AND status = 'active'",
    )
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(selection_id)
    .execute(conn)
    .map_err(|error| StorefrontContextError::internal(format!("storefront consume: {error}")))?;
    if affected != 1 {
        return Err(err(
            StorefrontErrorCode::SelectionMismatch,
            "The storefront selection is no longer active. Choose the seller and offer again.",
        )
        .review());
    }
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// HTTP handlers (router wiring is intentionally kept in api/mod.rs)
// ─────────────────────────────────────────────────────────────────────────────

fn signing_secret_from_sources(env_secret: Option<&str>, jwt_secret: &str) -> Vec<u8> {
    if let Some(raw) = env_secret.map(str::trim).filter(|value| !value.is_empty()) {
        return derive_signing_secret(raw.as_bytes());
    }
    if jwt_secret.is_empty() || jwt_secret.trim().is_empty() {
        return Vec::new();
    }
    derive_signing_secret(jwt_secret.as_bytes())
}

pub fn service_signing_secret(service: &SaasService) -> Vec<u8> {
    let env_secret = std::env::var("GB_STOREFRONT_CONTEXT_SECRET").ok();
    signing_secret_from_sources(env_secret.as_deref(), &service.config.jwt_secret)
}

fn request_host(headers: &HeaderMap) -> Option<String> {
    botsecurity_auth::sso_cookie::request_host(headers)
}

fn configured_login_origin() -> String {
    std::env::var("LOGIN_URL").unwrap_or_else(|_| "http://localhost:5000".to_string())
}

fn current_origin(headers: &HeaderMap) -> Option<String> {
    let host = request_host(headers)?;
    let scheme = headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| *value == "http" || *value == "https")
        .unwrap_or("https");
    Some(format!("{scheme}://{host}"))
}

fn selection_response_json(selection: &ValidatedSelection) -> serde_json::Value {
    selection.public_json()
}

/// `GET /api/cloud/storefront/providers` — public active, opted-in directory.
pub async fn list_storefront_providers(
    State(service): State<Arc<SaasService>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|error| typed_error(StorefrontContextError::internal(format!("DB: {error}"))))?;
    let catalog = load_storefront_catalog(&mut conn, local_installation_id())
        .map_err(typed_error)?;
    let public = catalog.public_catalog();
    Ok(Json(serde_json::json!({
        "providers": public.providers,
        "single_provider_handle": public.single_provider_handle,
        "multi_seller": public.multi_seller,
    })))
}

#[derive(Debug, Deserialize, Default)]
pub struct StorefrontOffersQuery {
    pub provider: Option<String>,
    pub offer: Option<String>,
    pub offer_revision: Option<i64>,
    pub term: Option<String>,
    pub locale: Option<String>,
}

/// `GET /api/cloud/storefront/offers?provider=<handle>` — published offers for
/// one explicit seller plus server-side selection validation. An obsolete offer
/// returns typed `offer_unavailable` with `choose_another_offer` inside the
/// chosen seller; it never falls back to a different provider.
pub async fn storefront_offers(
    State(service): State<Arc<SaasService>>,
    Query(query): Query<StorefrontOffersQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let provider_handle = query
        .provider
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| typed_error(StorefrontContextError::invalid_input("provider is required")))?;
    let mut conn = service
        .pool()
        .get()
        .map_err(|error| typed_error(StorefrontContextError::internal(format!("DB: {error}"))))?;
    let catalog = load_storefront_catalog(&mut conn, local_installation_id())
        .map_err(typed_error)?;
    let hint = EntryHint {
        host: None,
        provider: Some(provider_handle.to_string()),
        offer: query.offer.clone(),
        offer_revision: query.offer_revision,
        term: query.term.clone(),
        locale: query.locale.clone(),
    };
    let resolution = resolve_entry(&catalog, &hint).map_err(typed_error)?;
    let EntryResolution::Resolved {
        provider_handle,
        offer_handle,
        offer_revision,
        term,
        locale,
        single_provider,
        ..
    } = resolution
    else {
        return Err(typed_error(err(
            StorefrontErrorCode::ChoiceRequired,
            "Choose a seller before loading offers.",
        )));
    };
    let provider = catalog.provider_by_handle(&provider_handle).ok_or_else(|| {
        typed_error(
            err(
                StorefrontErrorCode::ProviderUnavailable,
                "The selected seller is not available.",
            )
            .with_provider(provider_handle.clone()),
        )
    })?;
    let public_provider = catalog.public_provider(provider);
    let offers: Vec<PublicOffer> = catalog
        .offers_for(provider.id)
        .into_iter()
        .map(|offer| offer.public_view(&provider.handle))
        .collect();
    let selected_offer = offer_handle.as_deref().and_then(|selected| {
        catalog
            .offers
            .iter()
            .find(|offer| {
                offer.provider_id == provider.id
                    && offer.handle == selected
                    && offer.is_public()
                    && (offer_revision.is_none() || Some(offer.revision) == offer_revision)
            })
            .map(|offer| offer.public_view(&provider.handle))
    });
    Ok(Json(serde_json::json!({
        "status": "ok",
        "provider": public_provider,
        "offers": offers,
        "selected_offer": selected_offer,
        "term": term,
        "locale": locale,
        "single_provider": single_provider,
    })))
}

#[derive(Debug, Deserialize, Default)]
pub struct StorefrontResolveQuery {
    pub provider: Option<String>,
    pub offer: Option<String>,
    pub offer_revision: Option<i64>,
    pub term: Option<String>,
    pub locale: Option<String>,
    pub return_to: Option<String>,
}

/// `GET /api/cloud/storefront/resolve` — resolves a partner link/branded origin
/// into a seller/offer without writing state. A conflicting host/provider hint
/// returns typed `provider_conflict` (`correction_required`) and multiple
/// neutral sellers return `choice_required` with the public picker records.
pub async fn resolve_storefront_entry(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Query(query): Query<StorefrontResolveQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|error| typed_error(StorefrontContextError::internal(format!("DB: {error}"))))?;
    let catalog = load_storefront_catalog(&mut conn, local_installation_id())
        .map_err(typed_error)?;
    let hint = EntryHint {
        host: request_host(&headers),
        provider: query.provider.clone(),
        offer: query.offer.clone(),
        offer_revision: query.offer_revision,
        term: query.term.clone(),
        locale: query.locale.clone(),
    };
    let resolution = resolve_entry(&catalog, &hint).map_err(typed_error)?;
    match resolution {
        EntryResolution::ChoiceRequired { providers } => {
            let public = catalog.public_catalog();
            Ok(Json(serde_json::json!({
                "status": "choice_required",
                "providers": public.providers,
                "provider_handles": providers,
            })))
        }
        EntryResolution::Resolved {
            provider_handle,
            offer_handle,
            offer_revision,
            term,
            locale,
            single_provider,
            requires_review,
        } => {
            let provider = catalog.provider_by_handle(&provider_handle).ok_or_else(|| {
                typed_error(
                    err(
                        StorefrontErrorCode::ProviderUnavailable,
                        "The selected seller is not available.",
                    )
                    .with_provider(provider_handle.clone()),
                )
            })?;
            let public_provider = catalog.public_provider(provider);
            let selected_offer = offer_handle.as_deref().and_then(|selected| {
                catalog
                    .offers
                    .iter()
                    .find(|offer| {
                        offer.provider_id == provider.id
                            && offer.handle == selected
                            && offer.is_public()
                    })
                    .map(|offer| offer.public_view(&provider.handle))
            });
            let approved_destination = approved_destination_for(
                query.return_to.as_deref(),
                &provider_handle,
                offer_handle.as_deref(),
                &locale,
            )
            .map_err(typed_error)?;
            Ok(Json(serde_json::json!({
                "status": "resolved",
                "provider": public_provider,
                "selected_offer": selected_offer,
                "offer_handle": offer_handle,
                "offer_revision": offer_revision,
                "term": term,
                "locale": locale,
                "single_provider": single_provider,
                "requires_review": requires_review,
                "approved_destination": approved_destination,
            })))
        }
    }
}

#[derive(Debug, Deserialize, Default)]
pub struct IssueStorefrontContextBody {
    pub provider: Option<String>,
    pub offer: Option<String>,
    pub offer_revision: Option<i64>,
    pub locale: Option<String>,
    pub term: Option<String>,
    pub return_to: Option<String>,
}

/// `POST /api/cloud/storefront/context` — issues a fresh opaque selection
/// cookie bound to the browser flow. Changing seller clears old offer/price
/// state and returns `requires_review: true`.
pub async fn issue_storefront_context(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(body): Json<IssueStorefrontContextBody>,
) -> Result<Response, (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|error| typed_error(StorefrontContextError::internal(format!("DB: {error}"))))?;
    let host = request_host(&headers);
    let secret = service_signing_secret(&service);
    let flow_token = cookie_value(&headers, STOREFRONT_FLOW_COOKIE);
    let now = Utc::now();
    let previous = match (
        cookie_value(&headers, STOREFRONT_SELECTION_COOKIE),
        flow_token.as_deref(),
    ) {
        (Some(token), Some(flow)) => {
            load_validated_selection(&mut conn, &secret, &token, Some(flow), now).ok()
        }
        _ => None,
    };
    let input = IssueSelectionInput {
        host,
        provider: body.provider,
        offer: body.offer,
        offer_revision: body.offer_revision,
        locale: body.locale,
        term: body.term,
        return_to: body.return_to,
    };
    let issued = issue_selection(
        &mut conn,
        &secret,
        &input,
        flow_token.as_deref(),
        previous.as_ref(),
        now,
    )
    .map_err(typed_error)?;

    let mut response = Json(serde_json::json!({
        "status": "ok",
        "selection": selection_response_json(&issued.selection),
        "transition": issued.transition,
        "single_provider": issued.single_provider,
    }))
    .into_response();
    if let Some(cookie) = selection_cookie_header(
        &issued.token,
        issued.selection.expires_at,
        request_host(&headers).as_deref(),
        now,
    ) {
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
    if issued.new_flow_token {
        if let Some(cookie) = flow_cookie_header(&issued.flow_token, request_host(&headers).as_deref()) {
            response.headers_mut().append(header::SET_COOKIE, cookie);
        }
    }
    Ok(response)
}

#[derive(Debug, Deserialize, Default)]
pub struct StorefrontContextQuery {
    pub provider: Option<String>,
    pub offer: Option<String>,
}

/// `GET /api/cloud/storefront/context` — resolves the current browser-bound
/// selection and optionally rechecks explicit provider/offer query fields.
pub async fn get_storefront_context(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Query(query): Query<StorefrontContextQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let token = cookie_value(&headers, STOREFRONT_SELECTION_COOKIE).ok_or_else(|| {
        typed_error(err(
            StorefrontErrorCode::MissingContext,
            "No storefront selection is active in this browser.",
        ))
    })?;
    let flow_token = cookie_value(&headers, STOREFRONT_FLOW_COOKIE);
    let secret = service_signing_secret(&service);
    let mut conn = service
        .pool()
        .get()
        .map_err(|error| typed_error(StorefrontContextError::internal(format!("DB: {error}"))))?;
    let selection = load_validated_selection(
        &mut conn,
        &secret,
        &token,
        flow_token.as_deref(),
        Utc::now(),
    )
    .map_err(typed_error)?;
    recheck_selection_for_signup(
        &selection,
        query.provider.as_deref(),
        query.offer.as_deref(),
    )
    .map_err(typed_error)?;
    Ok(Json(serde_json::json!({
        "status": "ok",
        "selection": selection_response_json(&selection),
    })))
}

/// `POST /api/cloud/storefront/context/clear` — clears the selection and flow
/// cookies in every scope the deployment can have set.
pub async fn clear_storefront_context(headers: HeaderMap) -> Response {
    let host = request_host(&headers);
    let mut response = Json(serde_json::json!({ "status": "cleared" })).into_response();
    for cookie in clearing_selection_cookie_headers(host.as_deref()) {
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
    for cookie in clearing_flow_cookie_headers(host.as_deref()) {
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
    response
}

#[derive(Debug, Deserialize, Default)]
pub struct StorefrontHandoffQuery {
    pub path: Option<String>,
    pub provider: Option<String>,
    pub offer: Option<String>,
    pub locale: Option<String>,
}

/// `GET /api/cloud/storefront/handoff` — returns the approved URL on the
/// configured login origin. Preserves only public handles and calendar-free
/// continuation parameters; refuses foreign/absolute destinations.
pub async fn storefront_auth_handoff(
    headers: HeaderMap,
    Query(query): Query<StorefrontHandoffQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let login_origin = configured_login_origin();
    let current = current_origin(&headers).ok_or_else(|| {
        typed_error(err(
            StorefrontErrorCode::UnsupportedOrigin,
            "The current request origin could not be resolved.",
        ))
    })?;
    let StorefrontHandoffQuery {
        path: requested_path,
        provider,
        offer,
        locale,
    } = query;
    let mut path = requested_path.unwrap_or_else(|| "/signup".to_string());
    if let Some(raw_provider) = provider.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
        let provider = normalize_public_handle(raw_provider).map_err(typed_error)?;
        let locale = normalize_locale(locale.as_deref()).map_err(typed_error)?;
        path = approved_destination_for(
            Some(&path),
            &provider,
            offer.as_deref(),
            &locale,
        )
        .map_err(typed_error)?;
    } else if offer.is_some() {
        return Err(typed_error(StorefrontContextError::invalid_input(
            "provider is required when offer is supplied",
        )));
    }
    let handoff = build_auth_handoff(&current, &login_origin, &path).map_err(typed_error)?;
    Ok(Json(serde_json::json!({
        "status": "ok",
        "handoff_url": handoff.url,
        "relationship": handoff.relationship,
        "cookies_shared": handoff.cookies_shared,
    })))
}

#[cfg(test)]
#[path = "storefront_context_tests.rs"]
mod tests;
