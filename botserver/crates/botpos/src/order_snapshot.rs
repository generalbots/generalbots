//! Immutable POS purchase snapshot comparison for idempotent replay (#4422).

use axum::http::StatusCode;
use rust_decimal::Decimal;
use std::str::FromStr;
use uuid::Uuid;

use crate::handlers::{parse_decimal, Order, OrderItem};

/// Normalizes requested or stored lines into one canonical purchase snapshot:
/// duplicate product ids are merged only when their unit price agrees, then
/// lines are ordered by product, quantity and price for exact comparison.
pub(crate) fn normalized_items(
    items: &[OrderItem],
) -> Result<Vec<(Uuid, i64, Decimal)>, (StatusCode, String)> {
    let mut aggregated: std::collections::BTreeMap<Uuid, (i64, Decimal)> =
        std::collections::BTreeMap::new();
    for item in items {
        let price = parse_decimal(&item.unit_price)?;
        match aggregated.get_mut(&item.product_id) {
            Some((quantity, existing_price)) => {
                if *existing_price != price {
                    return Err((
                        StatusCode::CONFLICT,
                        "Conflicting prices for the same item".to_string(),
                    ));
                }
                *quantity = quantity.checked_add(item.quantity).ok_or_else(|| {
                    (StatusCode::BAD_REQUEST, "Quantity overflow".to_string())
                })?;
            }
            None => {
                aggregated.insert(item.product_id, (item.quantity, price));
            }
        }
    }
    Ok(aggregated
        .into_iter()
        .map(|(product_id, (quantity, price))| (product_id, quantity, price))
        .collect())
}

fn stored_decimal(value: &str, label: &str) -> Result<Decimal, (StatusCode, String)> {
    Decimal::from_str(value).map_err(|error| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Stored order {label} is invalid: {error}"),
        )
    })
}

/// Accepts a replay only when every part of the purchase snapshot matches the
/// actual stored sale: monetary values, tax, payment method, product ids,
/// quantities and unit prices under the existing decimal precision rules.
/// A matching total alone is never enough.
pub(crate) fn order_snapshot_matches(
    existing: &Order,
    items: &[OrderItem],
    tax: Decimal,
    total: Decimal,
    payment_method: &str,
) -> Result<bool, (StatusCode, String)> {
    let stored_total = stored_decimal(&existing.total, "total")?;
    let stored_tax = stored_decimal(&existing.tax, "tax")?;
    let requested_items = normalized_items(items)?;
    let stored_items = normalized_items(&existing.items)?;
    Ok(stored_total == total
        && stored_tax == tax
        && existing.payment_method == payment_method
        && stored_items == requested_items)
}
