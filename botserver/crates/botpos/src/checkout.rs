//! Checkout commitment: validate the cart against the authoritative catalog,
//! then commit the order, finite stock change and stock movement in one
//! transaction (#4439).

use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use chrono::Utc;
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Numeric, Text, Timestamptz, Uuid as SqlUuid};
use rust_decimal::{Decimal, RoundingStrategy};
use serde_json::json;
use uuid::Uuid;

use crate::branch_scope::resolve_branch;
use crate::checkout_error::{
    aggregate_items, money_string, snapshot_items, storage_error, CheckoutError, TxError,
};
use crate::db;
use crate::handlers::{
    existing_order_with_snapshot, normalize_reference, order_tax, order_total, NewOrder, Order,
    OrderItem,
};
use crate::product_map::relation_exists;
use crate::storage::ensure_schema_sync;
use crate::validation::{
    branch_bot, branch_org, merge_loaded_lines, parse_optional_total, resolve_line, validate_line,
    ValidatedAuthority,
};

pub(crate) async fn create_order(
    headers: HeaderMap,
    req: NewOrder,
) -> Result<Json<Order>, CheckoutError> {
    ensure_schema_sync().map_err(|(status, message)| {
        CheckoutError::new(status, "pos-storage-unavailable", message)
    })?;
    let branch = resolve_branch(&headers).map_err(|(status, message)| {
        CheckoutError::new(status, "pos-auth-required", message)
    })?;
    let lines = aggregate_items(&req.items)?;
    let tax = order_tax(req.tax).map_err(|(_, message)| {
        CheckoutError::bad_request("pos-invalid-tax", message)
    })?;
    let reference = normalize_reference(req.client_reference)
        .map_err(|(_, message)| CheckoutError::bad_request("pos-invalid-reference", message))?;
    let requested_total = parse_optional_total(req.total)?;
    let snapshot = snapshot_items(&lines);
    let subtotal = order_total(&snapshot).map_err(|(_, message)| {
        CheckoutError::bad_request("pos-invalid-price", message)
    })?;
    let requested_computed_total = subtotal + tax;
    let pool = db::pool().map_err(|(status, message)| {
        CheckoutError::new(status, "pos-storage-unavailable", message)
    })?;
    let mut conn = pool.get().map_err(|error| {
        log::warn!("botpos pool error: {error}");
        CheckoutError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "pos-storage-unavailable",
            "The register storage is unavailable.",
        )
    })?;

    if let Some(reference) = reference.as_deref() {
        if let Some(existing) = lookup_existing(
            &mut conn,
            branch,
            reference,
            &snapshot,
            tax,
            requested_computed_total,
            &req.payment_method,
        )? {
            return Ok(Json(existing));
        }
    }

    let outcome = conn.transaction::<Order, TxError, _>(|tx| {
        let has_products = relation_exists(tx, "products")?;
        let mut loaded = Vec::with_capacity(lines.len());
        for line in &lines {
            loaded.push(resolve_line(tx, branch, has_products, line)?);
        }
        let loaded = merge_loaded_lines(loaded).map_err(TxError::Api)?;
        if let Some(reference) = reference.as_deref() {
            let existing = existing_order_with_snapshot(
                tx,
                branch,
                reference,
                &snapshot,
                tax,
                requested_computed_total,
                &req.payment_method,
            )
            .map_err(|(status, message)| {
                let code = if status == StatusCode::CONFLICT {
                    "pos-reference-conflict"
                } else {
                    "pos-invalid-request"
                };
                TxError::Api(CheckoutError::new(status, code, message))
            })?;
            if let Some(existing) = existing {
                return Ok(existing);
            }
        }

        let mut validated = Vec::with_capacity(loaded.len());
        let mut all_managed = true;
        let mut expected_tax = Decimal::ZERO;
        for line in loaded {
            let (validated_line, line_tax) = validate_line(line).map_err(TxError::Api)?;
            if matches!(&validated_line.authority, ValidatedAuthority::Standalone { .. }) {
                all_managed = false;
            }
            if let Some(line_tax) = line_tax {
                expected_tax += line_tax;
            }
            validated.push(validated_line);
        }
        if all_managed {
            let expected = expected_tax.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
            if tax != expected {
                return Err(TxError::Api(
                    CheckoutError::conflict(
                        "pos-stale-tax",
                        "The tax for this sale changed. Review the cart before confirming again.",
                    )
                    .detail("expected_tax", json!(expected.to_string()))
                    .detail("submitted_tax", json!(tax.to_string())),
                ));
            }
        }
        let authoritative_subtotal: Decimal = validated
            .iter()
            .map(|line| line.unit_price * Decimal::from(line.quantity))
            .sum();
        let total = authoritative_subtotal + tax;
        if let Some(requested_total) = requested_total {
            let rounded_total = total.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
            if requested_total != rounded_total {
                return Err(TxError::Api(
                    CheckoutError::conflict(
                        "pos-stale-total",
                        "The sale total changed. Review the cart before confirming again.",
                    )
                    .detail("current_total", json!(rounded_total.to_string())),
                ));
            }
        }

        let order_id = Uuid::new_v4();
        let now = Utc::now();
        let committed_items: Vec<OrderItem> = validated
            .iter()
            .map(|line| OrderItem {
                product_id: line.product_id,
                quantity: line.quantity,
                unit_price: money_string(line.unit_price),
            })
            .collect();
        let items_json = serde_json::to_value(&committed_items).map_err(|error| {
            TxError::Api(CheckoutError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "pos-storage-unavailable",
                format!("Order serialization failed: {error}"),
            ))
        })?;
        let currency = req
            .currency
            .clone()
            .unwrap_or_else(|| "USD".to_string());
        let named = req.contact_id.is_some() || req.account_id.is_some();
        let handoff_status = if named { "pending" } else { "walk_in" };
        let payment_reference = if named {
            Some(format!("pos:{order_id}"))
        } else {
            None
        };
        diesel::sql_query(
            "INSERT INTO pos_orders (id, items, tax, total, status, payment_method, created_at, \
                    branch_id, client_reference, currency, contact_id, account_id, \
                    settlement_status, handoff_status, payment_reference)
             VALUES ($1, $2, $3, $4, 'completed', $5, $6, $7, $8, $9, $10, $11, \
                     'method_recorded', $12, $13)",
        )
        .bind::<SqlUuid, _>(order_id)
        .bind::<diesel::sql_types::Jsonb, _>(&items_json)
        .bind::<Numeric, _>(tax)
        .bind::<Numeric, _>(total)
        .bind::<Text, _>(&req.payment_method)
        .bind::<Timestamptz, _>(now)
        .bind::<SqlUuid, _>(branch)
        .bind::<Nullable<Text>, _>(reference.as_deref())
        .bind::<Text, _>(&currency)
        .bind::<Nullable<SqlUuid>, _>(req.contact_id)
        .bind::<Nullable<SqlUuid>, _>(req.account_id)
        .bind::<Text, _>(handoff_status)
        .bind::<Nullable<Text>, _>(payment_reference.as_deref())
        .execute(tx)?;

        for line in &validated {
            match &line.authority {
                ValidatedAuthority::Managed {
                    product_id,
                    org_id,
                    bot_id,
                    unlimited,
                    new_stock,
                    qty_i32,
                    pos_row_id,
                } => {
                    if !*unlimited {
                        let updated = diesel::sql_query(
                            "UPDATE products SET stock_quantity = $3, updated_at = $4 \
                             WHERE id = $1 AND branch_id = $2",
                        )
                        .bind::<SqlUuid, _>(*product_id)
                        .bind::<SqlUuid, _>(branch)
                        .bind::<diesel::sql_types::Integer, _>(*new_stock)
                        .bind::<Timestamptz, _>(now)
                        .execute(tx)?;
                        if updated != 1 {
                            return Err(TxError::Api(CheckoutError::conflict(
                                "pos-item-unavailable",
                                format!("{} is no longer available.", line.name),
                            )));
                        }
                    }
                    let movement_org = org_id.unwrap_or_else(|| branch_org(tx, branch));
                    let movement_bot = bot_id.unwrap_or_else(|| branch_bot(tx, branch));
                    diesel::sql_query(
                        "INSERT INTO inventory_movements \
                         (id, org_id, bot_id, product_id, movement_type, quantity, reference_type, reference_id, notes, created_by, created_at, branch_id) \
                         VALUES ($1, $2, $3, $4, 'sale', $5, 'pos_order', $6, $7, NULL, $8, $9)",
                    )
                    .bind::<SqlUuid, _>(Uuid::new_v4())
                    .bind::<SqlUuid, _>(movement_org)
                    .bind::<SqlUuid, _>(movement_bot)
                    .bind::<SqlUuid, _>(*product_id)
                    .bind::<diesel::sql_types::Integer, _>(-*qty_i32)
                    .bind::<Nullable<SqlUuid>, _>(Some(order_id))
                    .bind::<Nullable<Text>, _>(Some("POS sale"))
                    .bind::<Timestamptz, _>(now)
                    .bind::<SqlUuid, _>(branch)
                    .execute(tx)?;
                    if let Some(pos_id) = pos_row_id {
                        let mirror = if *unlimited { -1_i64 } else { i64::from(*new_stock) };
                        diesel::sql_query(
                            "UPDATE pos_products SET stock = $3 \
                             WHERE id = $1 AND branch_id = $2",
                        )
                        .bind::<SqlUuid, _>(*pos_id)
                        .bind::<SqlUuid, _>(branch)
                        .bind::<diesel::sql_types::BigInt, _>(mirror)
                        .execute(tx)?;
                    }
                }
                ValidatedAuthority::Standalone {
                    pos_id,
                    unlimited,
                    new_stock,
                } => {
                    if !*unlimited {
                        diesel::sql_query(
                            "UPDATE pos_products SET stock = $3 \
                             WHERE id = $1 AND branch_id = $2",
                        )
                        .bind::<SqlUuid, _>(*pos_id)
                        .bind::<SqlUuid, _>(branch)
                        .bind::<diesel::sql_types::BigInt, _>(*new_stock)
                        .execute(tx)?;
                    }
                }
            }
        }
        Ok(Order {
            id: order_id,
            items: committed_items,
            tax: money_string(tax),
            total: money_string(total),
            status: "completed".to_string(),
            payment_method: req.payment_method.clone(),
            created_at: now,
            client_reference: reference.clone(),
            currency,
            contact_id: req.contact_id,
            account_id: req.account_id,
            settlement_status: "method_recorded".to_string(),
            handoff_status: handoff_status.to_string(),
            handoff_pending_step: None,
            xrm_order_id: None,
            invoice_id: None,
            payment_id: None,
            payment_reference,
            lifecycle_limitations: crate::handoff::LIFECYCLE_LIMITATIONS
                .iter()
                .map(|value| (*value).to_string())
                .collect(),
        })
    });

    match outcome {
        Ok(order) => Ok(Json(order)),
        Err(TxError::Api(error)) => Err(error),
        Err(TxError::Diesel(error)) => {
            if let Some(reference) = reference.as_deref() {
                if let Some(existing) = lookup_existing(
                    &mut conn,
                    branch,
                    reference,
                    &snapshot,
                    tax,
                    requested_computed_total,
                    &req.payment_method,
                )? {
                    return Ok(Json(existing));
                }
            }
            Err(storage_error(error))
        }
    }
}

fn lookup_existing(
    conn: &mut PgConnection,
    branch: Uuid,
    reference: &str,
    items: &[OrderItem],
    tax: Decimal,
    total: Decimal,
    payment_method: &str,
) -> Result<Option<Order>, CheckoutError> {
    existing_order_with_snapshot(conn, branch, reference, items, tax, total, payment_method)
        .map_err(|(status, message)| {
            let code = if status == StatusCode::CONFLICT {
                "pos-reference-conflict"
            } else {
                "pos-invalid-request"
            };
            CheckoutError::new(status, code, message)
        })
}
