//! Pure timeline summarization, dedupe and server-resolved deep links (#4238).

use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

use super::auth::{Grant, Scope};

#[derive(Debug, Clone, Copy)]
pub struct LinkPermissions {
    pub quote: bool,
    pub invoice: bool,
    pub service: bool,
}

impl LinkPermissions {
    #[must_use]
    pub fn for_grant(grant: &Grant) -> Self {
        Self {
            quote: grant.allows(Scope::BillingRead),
            invoice: grant.allows(Scope::BillingRead),
            service: grant.allows(Scope::WorkspaceRead) && grant.operating_branch_id.is_some(),
        }
    }
}

fn encode_component(raw: &str) -> String {
    let mut out = String::new();
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Resolves same-origin Suite deep links on the server. Permission-denied
/// links are omitted instead of being rendered redacted on the client.
#[must_use]
pub fn resolve_links(
    provider_slug: &str,
    provider_org_id: Uuid,
    quote_id: Option<Uuid>,
    invoice_id: Option<Uuid>,
    operating_branch_id: Option<Uuid>,
    permissions: LinkPermissions,
) -> Value {
    let org = encode_component(provider_slug);
    let Some(branch_id) = operating_branch_id else {
        return json!({ "quote": null, "invoice": null, "service": null });
    };
    let scoped = format!("org={org}&org_id={provider_org_id}&branch_id={branch_id}");
    let quote = quote_id
        .filter(|_| permissions.quote)
        .map(|id| format!(
            "/suite/billing/billing.html?{scoped}&document={id}&document_kind=quote&view=quotes"
        ));
    let invoice = invoice_id
        .filter(|_| permissions.invoice)
        .map(|id| format!(
            "/suite/billing/billing.html?{scoped}&document={id}&document_kind=invoice&view=invoices"
        ));
    let service = permissions.service.then(|| {
        format!("/suite/xrm/xrm.html?{scoped}&view=accounts")
    });
    json!({ "quote": quote, "invoice": invoice, "service": service })
}

#[derive(Debug, Clone)]
pub struct TimelineEventView {
    pub id: Uuid,
    pub source_event_id: String,
    pub source: String,
    pub kind: String,
    pub customer_org_id: Uuid,
    pub customer_name: String,
    pub customer_email: String,
    pub quote_id: Option<Uuid>,
    pub invoice_id: Option<Uuid>,
    pub order_id: Option<Uuid>,
    pub offer_revision: Option<String>,
    pub amount: Option<f64>,
    pub currency: Option<String>,
    pub owner_id: Option<Uuid>,
    pub owner_email: Option<String>,
    pub occurred_at: DateTime<Utc>,
    pub status: String,
    pub last_error: Option<String>,
    pub processed_at: Option<DateTime<Utc>>,
    pub purchase_intent_key: Option<String>,
}

/// Keeps the first (newest) occurrence of each provider/source event pair.
#[must_use]
pub fn dedupe_by_source(events: Vec<TimelineEventView>) -> Vec<TimelineEventView> {
    let mut seen = HashSet::new();
    events
        .into_iter()
        .filter(|event| {
            let key = if event.source_event_id.trim().is_empty() {
                event.id.to_string()
            } else {
                event.source_event_id.clone()
            };
            seen.insert(key)
        })
        .collect()
}

fn round_money(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// Exact event counts, one bucket per commercial lifecycle event plus the
/// compact totals shown in the seller timeline header.
#[must_use]
pub fn counts_json(events: &[TimelineEventView]) -> Value {
    let mut counts: BTreeMap<&'static str, i64> = BTreeMap::new();
    for event in events {
        let slot = match event.kind.as_str() {
            "signup" => "signup",
            "quote_requested" => "quote_requested",
            "quote_accepted" => "quote_accepted",
            "quote_declined" => "quote_declined",
            "order_created" => "order_created",
            "payment_settled" => "payment_settled",
            "payment_failed" => "payment_failed",
            "renewal_charged" => "renewal_charged",
            "refunded" => "refunded",
            "order_cancelled" => "order_cancelled",
            "provisioning_started" => "provisioning_started",
            "provisioning_failed" => "provisioning_failed",
            "subscription_ended" => "subscription_ended",
            _ => "other",
        };
        *counts.entry(slot).or_insert(0) += 1;
    }
    let get = |key: &str| counts.get(key).copied().unwrap_or(0);
    let quotes = get("quote_requested") + get("quote_accepted") + get("quote_declined");
    let invoices = get("payment_settled") + get("payment_failed");
    json!({
        "total": events.len() as i64,
        "signup": get("signup"),
        "signups": get("signup"),
        "quote": quotes,
        "quotes": quotes,
        "quote_requested": get("quote_requested"),
        "quote_accepted": get("quote_accepted"),
        "quote_declined": get("quote_declined"),
        "invoice": get("payment_settled"),
        "invoices": get("payment_settled"),
        "invoice_events": invoices,
        "payment_settled": get("payment_settled"),
        "payment_failed": get("payment_failed"),
        "renewal": get("renewal_charged"),
        "renewals": get("renewal_charged"),
        "renewal_charged": get("renewal_charged"),
        "refund": get("refunded"),
        "refunds": get("refunded"),
        "refunded": get("refunded"),
        "order_created": get("order_created"),
        "order_cancelled": get("order_cancelled"),
        "provisioning_started": get("provisioning_started"),
        "provisioning_failed": get("provisioning_failed"),
        "subscription_ended": get("subscription_ended"),
        "other": get("other"),
    })
}

/// Money is grouped by currency. Renewal charges are reported separately and
/// never added to new business pipeline revenue; refunds reduce net revenue.
#[must_use]
pub fn amounts_json(events: &[TimelineEventView], default_currency: &str) -> Value {
    let mut totals: BTreeMap<String, [f64; 3]> = BTreeMap::new();
    for event in events {
        let Some(amount) = event.amount else { continue };
        let currency = event
            .currency
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| default_currency.to_string());
        let bucket = totals.entry(currency).or_insert([0.0, 0.0, 0.0]);
        match event.kind.as_str() {
            "payment_settled" => bucket[0] += amount,
            "renewal_charged" => bucket[1] += amount,
            "refunded" => bucket[2] += amount.abs(),
            _ => {}
        }
    }
    let mut out = serde_json::Map::new();
    for (currency, values) in totals {
        out.insert(
            currency,
            json!({
                "new_business": round_money(values[0]),
                "renewal": round_money(values[1]),
                "refunded": round_money(values[2]),
                "net": round_money(values[0] - values[2]),
            }),
        );
    }
    Value::Object(out)
}

#[must_use]
pub fn sync_health_json(events: &[TimelineEventView]) -> Value {
    let mut pending = 0_i64;
    let mut failed = 0_i64;
    let mut review = 0_i64;
    let mut processed = 0_i64;
    for event in events {
        match event.status.as_str() {
            "pending" => pending += 1,
            "failed" => failed += 1,
            "review" => review += 1,
            "processed" => processed += 1,
            _ => {}
        }
    }
    json!({
        "pending": pending,
        "failed": failed,
        "review": review,
        "processed": processed,
    })
}
