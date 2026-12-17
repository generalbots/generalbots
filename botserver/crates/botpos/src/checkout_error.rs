//! Typed POS checkout errors and request line aggregation (#4439).

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use rust_decimal::Decimal;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use uuid::Uuid;

use crate::handlers::{parse_decimal, OrderItem};

/// Typed checkout error with a stable machine code plus localized frontend
/// details. The cart stays recoverable; nothing is committed on any error.
#[derive(Debug)]
pub struct CheckoutError {
    status: StatusCode,
    code: &'static str,
    message: String,
    details: Map<String, Value>,
}

impl CheckoutError {
    pub(crate) fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            details: Map::new(),
        }
    }

    pub(crate) fn detail(mut self, key: &str, value: Value) -> Self {
        self.details.insert(key.to_string(), value);
        self
    }

    pub(crate) fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, code, message)
    }

    pub(crate) fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, code, message)
    }
}

impl IntoResponse for CheckoutError {
    fn into_response(self) -> Response {
        let mut body = self.details;
        body.insert("code".to_string(), json!(self.code));
        body.insert("message".to_string(), json!(self.message.clone()));
        body.insert("error".to_string(), json!(self.message));
        (self.status, Json(Value::Object(body))).into_response()
    }
}

pub(crate) enum TxError {
    Api(CheckoutError),
    Diesel(diesel::result::Error),
}

impl From<diesel::result::Error> for TxError {
    fn from(error: diesel::result::Error) -> Self {
        TxError::Diesel(error)
    }
}

pub(crate) fn storage_error(error: diesel::result::Error) -> CheckoutError {
    log::warn!("botpos checkout storage failure: {error}");
    CheckoutError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        "pos-storage-unavailable",
        "The sale could not be saved. No sale or stock change was committed.",
    )
}

#[derive(Debug, Clone)]
pub(crate) struct AggregatedLine {
    pub(crate) product_id: Uuid,
    pub(crate) quantity: i64,
    pub(crate) unit_price: Decimal,
}

pub(crate) fn aggregate_items(items: &[OrderItem]) -> Result<Vec<AggregatedLine>, CheckoutError> {
    if items.is_empty() {
        return Err(CheckoutError::bad_request(
            "pos-invalid-quantity",
            "The order has no items.",
        ));
    }
    let mut by_id: BTreeMap<Uuid, AggregatedLine> = BTreeMap::new();
    for item in items {
        if item.quantity <= 0 {
            return Err(CheckoutError::bad_request(
                "pos-invalid-quantity",
                "Item quantities must be whole positive numbers.",
            )
            .detail("product_id", json!(item.product_id.to_string())));
        }
        let price = parse_decimal(&item.unit_price).map_err(|(_, message)| {
            CheckoutError::bad_request("pos-invalid-price", message)
                .detail("product_id", json!(item.product_id.to_string()))
        })?;
        match by_id.get_mut(&item.product_id) {
            Some(line) => {
                if line.unit_price != price {
                    return Err(CheckoutError::conflict(
                        "pos-stale-price",
                        "The same item was submitted with two different prices.",
                    )
                    .detail("product_id", json!(item.product_id.to_string())));
                }
                line.quantity = line.quantity.checked_add(item.quantity).ok_or_else(|| {
                    CheckoutError::bad_request(
                        "pos-invalid-quantity",
                        "Item quantity is too large.",
                    )
                })?;
            }
            None => {
                by_id.insert(
                    item.product_id,
                    AggregatedLine {
                        product_id: item.product_id,
                        quantity: item.quantity,
                        unit_price: price,
                    },
                );
            }
        }
    }
    Ok(by_id.into_values().collect())
}

pub(crate) fn snapshot_items(lines: &[AggregatedLine]) -> Vec<OrderItem> {
    lines
        .iter()
        .map(|line| OrderItem {
            product_id: line.product_id,
            quantity: line.quantity,
            unit_price: money_string(line.unit_price),
        })
        .collect()
}

pub(crate) fn money_string(value: Decimal) -> String {
    let mut amount = value;
    amount.rescale(2);
    amount.to_string()
}
