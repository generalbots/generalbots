//! Offline tests for the POS XRM/Billing handoff contract (#4440, #4768).

use axum::http::StatusCode;
use uuid::Uuid;

use crate::handoff::{existing_matches_intent, normalize_currency, HandoffIntent};
use crate::handlers::Order;

fn intent(contact_id: Option<Uuid>, account_id: Option<Uuid>) -> HandoffIntent {
    HandoffIntent {
        contact_id,
        account_id,
        currency: "USD".to_string(),
        payment_method: "card".to_string(),
        customer_name: "Sample Customer".to_string(),
        customer_email: None,
    }
}

fn order(contact_id: Option<Uuid>, account_id: Option<Uuid>) -> Order {
    Order {
        id: Uuid::from_u128(1),
        items: Vec::new(),
        tax: "0".to_string(),
        total: "10".to_string(),
        status: "completed".to_string(),
        payment_method: "card".to_string(),
        created_at: chrono::Utc::now(),
        client_reference: Some("ref-1".to_string()),
        currency: "USD".to_string(),
        contact_id,
        account_id,
        settlement_status: "method_recorded".to_string(),
        handoff_status: "pending".to_string(),
        handoff_pending_step: Some("xrm_order".to_string()),
        xrm_order_id: None,
        invoice_id: None,
        payment_id: None,
        payment_reference: None,
        lifecycle_limitations: Vec::new(),
    }
}

#[test]
fn currency_defaults_to_usd_and_normalizes_case() {
    assert_eq!(normalize_currency(None), Ok("USD".to_string()));
    assert_eq!(normalize_currency(Some("  ".to_string())), Ok("USD".to_string()));
    assert_eq!(normalize_currency(Some(" brl ".to_string())), Ok("BRL".to_string()));
}

#[test]
fn currency_rejects_non_iso_values() {
    for raw in ["US", "USDT", "U1D", "U$D"] {
        let err = normalize_currency(Some(raw.to_string()))
            .expect_err("invalid currency must be rejected");
        assert_eq!(err.0, StatusCode::BAD_REQUEST);
    }
}

#[test]
fn replay_accepts_the_same_customer_currency_and_method() {
    let contact = Uuid::from_u128(7);
    let saved = order(Some(contact), None);
    let same = intent(Some(contact), None);
    assert_eq!(existing_matches_intent(&saved, &same), Ok(()));
}

#[test]
fn replay_rejects_a_changed_customer_account_currency_or_method() {
    let contact = Uuid::from_u128(7);
    let account = Uuid::from_u128(8);
    let saved = order(Some(contact), None);

    let cases = [
        intent(Some(account), None),
        intent(Some(contact), Some(account)),
        intent(None, None),
        HandoffIntent {
            currency: "EUR".to_string(),
            ..intent(Some(contact), None)
        },
        HandoffIntent {
            payment_method: "cash".to_string(),
            ..intent(Some(contact), None)
        },
    ];
    for case in cases {
        let err = existing_matches_intent(&saved, &case)
            .expect_err("changed handoff snapshot must conflict");
        assert_eq!(err.0, StatusCode::CONFLICT);
        assert!(err.1.contains("client_reference"));
    }
}
