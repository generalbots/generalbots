//! Serialized processor-reference markers stored on local invoices.
//!
//! Until the dedicated processor mapping table from #4233 is populated, the
//! verified external identifiers live on the local invoice record. Matching
//! still requires the exact `(processor, environment, settlement account,
//! external subscription/invoice)` tuple — never an email or a plan label.

use super::reconciliation::ProcessorIdentity;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const SUBSCRIPTION_MARKER_PREFIX: &str = "[gb-subscription]";
const INVOICE_MARKER_PREFIX: &str = "[gb-invoice]";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubscriptionMarker {
    pub processor: ProcessorIdentity,
    pub local_subscription_id: Uuid,
    pub external_subscription_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvoiceMarker {
    pub processor: ProcessorIdentity,
    pub local_subscription_id: Uuid,
    pub external_invoice_id: String,
    #[serde(default)]
    pub external_payment_id: Option<String>,
}

pub fn current_processor_identity() -> ProcessorIdentity {
    let environment = std::env::var("GB_BILLING_ENVIRONMENT")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "production".to_string());
    let settlement_account = std::env::var("GB_STRIPE_SETTLEMENT_ACCOUNT")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "default".to_string());
    ProcessorIdentity::new("stripe", environment, settlement_account)
}

pub fn encode_subscription_marker(marker: &SubscriptionMarker) -> Result<String, String> {
    if !marker.processor.is_complete()
        || marker.local_subscription_id.is_nil()
        || marker.external_subscription_id.trim().is_empty()
    {
        return Err("invalid subscription marker".to_string());
    }
    let json = serde_json::to_string(marker).map_err(|e| format!("encode subscription marker: {e}"))?;
    Ok(format!("{SUBSCRIPTION_MARKER_PREFIX}{json}"))
}

pub fn encode_invoice_marker(marker: &InvoiceMarker) -> Result<String, String> {
    if !marker.processor.is_complete()
        || marker.local_subscription_id.is_nil()
        || marker.external_invoice_id.trim().is_empty()
    {
        return Err("invalid invoice marker".to_string());
    }
    let json = serde_json::to_string(marker).map_err(|e| format!("encode invoice marker: {e}"))?;
    Ok(format!("{INVOICE_MARKER_PREFIX}{json}"))
}

pub fn append_marker(existing_notes: Option<&str>, marker: &str) -> String {
    if marker.trim().is_empty() {
        return existing_notes.unwrap_or("").to_string();
    }
    match existing_notes.filter(|notes| !notes.trim().is_empty()) {
        Some(existing) if existing.lines().any(|line| line.trim() == marker) => {
            existing.to_string()
        }
        Some(existing) => format!("{existing}\n{marker}"),
        None => marker.to_string(),
    }
}

pub fn find_subscription_marker(notes: &str) -> Option<SubscriptionMarker> {
    notes.lines().rev().find_map(|line| {
        line.trim()
            .strip_prefix(SUBSCRIPTION_MARKER_PREFIX)
            .and_then(|json| serde_json::from_str::<SubscriptionMarker>(json).ok())
    })
}

pub fn find_invoice_marker(notes: &str) -> Option<InvoiceMarker> {
    notes.lines().rev().find_map(|line| {
        line.trim()
            .strip_prefix(INVOICE_MARKER_PREFIX)
            .and_then(|json| serde_json::from_str::<InvoiceMarker>(json).ok())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn processor() -> ProcessorIdentity {
        ProcessorIdentity::new("stripe", "live", "seller-a")
    }

    #[test]
    fn markers_round_trip_and_keep_existing_notes() {
        let sub = SubscriptionMarker {
            processor: processor(),
            local_subscription_id: Uuid::from_bytes([1; 16]),
            external_subscription_id: "sub_123".to_string(),
        };
        let encoded = encode_subscription_marker(&sub).expect("encodes");
        let notes = append_marker(Some("Recurring charge"), &encoded);
        assert!(notes.starts_with("Recurring charge\n"));
        assert_eq!(find_subscription_marker(&notes), Some(sub));

        let inv = InvoiceMarker {
            processor: processor(),
            local_subscription_id: Uuid::from_bytes([1; 16]),
            external_invoice_id: "in_123".to_string(),
            external_payment_id: Some("pay_123".to_string()),
        };
        let inv_encoded = encode_invoice_marker(&inv).expect("encodes");
        let notes = append_marker(Some(&notes), &inv_encoded);
        assert_eq!(find_invoice_marker(&notes), Some(inv));
        // Appending the same marker twice does not duplicate it.
        assert_eq!(append_marker(Some(&notes), &inv_encoded), notes);
    }

    #[test]
    fn malformed_or_incomplete_markers_are_rejected() {
        let invalid = SubscriptionMarker {
            processor: ProcessorIdentity::new("stripe", "", "seller-a"),
            local_subscription_id: Uuid::nil(),
            external_subscription_id: "sub_123".to_string(),
        };
        assert!(encode_subscription_marker(&invalid).is_err());
        assert_eq!(find_subscription_marker("[gb-subscription]{not json"), None);
        assert_eq!(find_invoice_marker("ordinary note"), None);
    }
}
