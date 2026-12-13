//! Offline unit tests for the POS order arithmetic (#2075).
//!
//! `create_order` writes a `NUMERIC(18,2)` total and the order readers decode
//! the `items` JSONB column. Both decisions are pure and live in `order_total`
//! and `items_from_json`; the SQL shell around them is integration-tested.

use super::{items_from_json, normalize_reference, order_tax, order_total, OrderItem};
use axum::http::StatusCode;
use rust_decimal::Decimal;
use std::str::FromStr;
use uuid::Uuid;

fn item(price: &str, quantity: i64) -> OrderItem {
    OrderItem {
        product_id: Uuid::nil(),
        quantity,
        unit_price: price.to_string(),
    }
}

#[test]
fn an_empty_order_totals_zero() {
    assert_eq!(order_total(&[]).expect("no lines is valid"), Decimal::ZERO);
}

#[test]
fn the_total_is_the_sum_of_quantity_times_price() {
    let items = [item("10.50", 2), item("0.99", 3), item("100", 1)];
    // 21.00 + 2.97 + 100.00
    assert_eq!(
        order_total(&items).expect("valid"),
        Decimal::from_str("123.97").expect("literal")
    );
}

#[test]
fn fractional_quantities_are_supported() {
    let total = order_total(&[item("12.00", 0), item("2.50", 4)]).expect("valid");
    assert_eq!(total, Decimal::from_str("10.00").expect("literal"));
}

#[test]
fn a_negative_quantity_credits_the_total() {
    let total = order_total(&[item("10.00", 5), item("-2.50", 2)]).expect("valid");
    assert_eq!(total, Decimal::from_str("45.00").expect("literal"));
}

#[test]
fn one_bad_price_rejects_the_whole_order() {
    let err = order_total(&[item("10.00", 1), item("ten", 1)]).expect_err("must reject");
    assert_eq!(err.0, StatusCode::BAD_REQUEST);
    assert!(err.1.contains("ten"), "message quotes the input: {}", err.1);
}

#[test]
fn a_missing_tax_keeps_the_pre_tax_total() {
    assert_eq!(order_tax(None).expect("no tax is valid"), Decimal::ZERO);
}

#[test]
fn the_register_tax_is_added_to_the_order_total() {
    let tax = order_tax(Some(0.75)).expect("valid tax");
    assert_eq!(tax, Decimal::from_str("0.75").expect("literal"));
    let total = order_total(&[item("10.00", 1)]).expect("valid") + tax;
    assert_eq!(total, Decimal::from_str("10.75").expect("literal"));
}

#[test]
fn a_negative_or_non_finite_tax_is_rejected() {
    for value in [-0.01, f64::NAN, f64::INFINITY] {
        let err = order_tax(Some(value)).expect_err("must reject");
        assert_eq!(err.0, StatusCode::BAD_REQUEST);
    }
}

#[test]
fn items_json_is_decoded_and_malformed_lines_are_dropped() {
    let id = Uuid::from_u128(7);
    let value = serde_json::json!([
        {"product_id": id.to_string(), "quantity": 2, "unit_price": "3.50"},
        {"quantity": 4, "unit_price": "1.00"},
        {"product_id": "not-a-uuid", "quantity": 1},
        {"product_id": id.to_string()}
    ]);

    let items = items_from_json(&value);
    assert_eq!(items.len(), 2, "lines without a usable product_id are dropped");
    assert_eq!(items[0].product_id, id);
    assert_eq!(items[0].quantity, 2);
    assert_eq!(items[0].unit_price, "3.50");
    // Missing quantity/price fall back to the column defaults instead of failing.
    assert_eq!(items[1].quantity, 0);
    assert_eq!(items[1].unit_price, "0");
}

#[test]
fn a_non_array_items_column_decodes_to_no_lines() {
    assert!(items_from_json(&serde_json::Value::Null).is_empty());
    assert!(items_from_json(&serde_json::json!({"product_id": "x"})).is_empty());
    assert!(items_from_json(&serde_json::json!([])).is_empty());
}

#[test]
fn a_missing_recovery_key_keeps_the_old_order_contract() {
    assert_eq!(normalize_reference(None), Ok(None));
    assert_eq!(normalize_reference(Some("   ".to_string())), Ok(None));
}

#[test]
fn a_recovery_key_is_trimmed_and_reused_verbatim() {
    assert_eq!(
        normalize_reference(Some("  ref-123  ".to_string())),
        Ok(Some("ref-123".to_string()))
    );
}

#[test]
fn an_unbounded_or_control_recovery_key_is_rejected() {
    let long = "x".repeat(129);
    for value in [long, "ref\n123".to_string(), "ref\u{0}".to_string()] {
        let err = normalize_reference(Some(value)).expect_err("must reject");
        assert_eq!(err.0, StatusCode::BAD_REQUEST);
    }
}
