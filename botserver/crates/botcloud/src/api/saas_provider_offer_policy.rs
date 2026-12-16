//! Shared offer field validation and provider readiness lookup (#4224).

use super::*;

use botbilling::commercial::{CommercialRefusal, CommercialRefusalCode};
use crate::saas_provider_policy::{
    normalize_offer_slug, normalize_provider_host, DomainRecord, ProviderRecord,
};
use super::saas_provider_db::{api_error, load_snapshot};

pub(crate) fn validate_offer_fields(
    slug: &str,
    display_name: &str,
    price_cents: i64,
    currency: &str,
    delivery_host: Option<&str>,
) -> Result<(String, String, String, Option<String>), (StatusCode, String)> {
    let slug = normalize_offer_slug(slug).map_err(api_error)?;
    let display_name = display_name.trim().to_string();
    if display_name.is_empty() || display_name.chars().count() > 255 {
        return Err(api_error(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "The offer display name must be 1 to 255 characters.",
        )));
    }
    if price_cents < 0 {
        return Err(api_error(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "The offer price cannot be negative.",
        )));
    }
    let currency = currency.trim().to_ascii_uppercase();
    if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(api_error(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "The currency must be a three-letter ISO code.",
        )));
    }
    let delivery_host = match delivery_host {
        Some(host) if !host.trim().is_empty() => Some(normalize_provider_host(host).map_err(api_error)?),
        _ => None,
    };
    Ok((slug, display_name, currency, delivery_host))
}

pub(crate) fn provider_record_from_snapshot(
    conn: &mut diesel::PgConnection,
    installation_id: Uuid,
    provider_id: Uuid,
) -> Result<(ProviderRecord, Vec<DomainRecord>), (StatusCode, String)> {
    let snapshot = load_snapshot(conn, installation_id)?;
    let provider = snapshot.provider(provider_id).cloned().ok_or_else(|| {
        (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string())
    })?;
    Ok((provider, snapshot.domains))
}
