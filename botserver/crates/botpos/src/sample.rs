//! Deterministic, idempotent POS sample-tenant fixture (#4768).
//!
//! Every row is scoped to the dedicated sample branch, uses a deterministic
//! UUID derived from the shared `gb-sample` namespace and is inserted with
//! `ON CONFLICT DO NOTHING`. A fresh sample tenant therefore opens with
//! sellable register products, open/closed sessions and completed, pending
//! handoff and failed handoff orders across the cash/card/pix methods, while
//! reruns never duplicate rows. Real tenants never receive these rows and the
//! fixture performs no outbound call, payment capture or VM start.

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Jsonb, Nullable, Numeric, Text, Uuid as SqlUuid};
use rust_decimal::Decimal;
use serde_json::json;
use uuid::Uuid;

use crate::product_map::relation_exists;

/// Dedicated sample branch (mirrors `botsampledata::sample::SAMPLE_BRANCH_ID`).
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
/// Sample bot bound to the sample branch.
pub const SAMPLE_BOT_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004);
/// Primary demo user; used as the sample session operator.
pub const SAMPLE_USER_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010);

/// Deterministic fixture UUID in the same namespace as the botsampledata packs.
pub fn sample_row_id(branch: Uuid, module: &str, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-sample:{branch}:{module}:{key}").as_bytes(),
    )
}

/// One sellable register product in the dedicated sample branch. The SKU is
/// intentionally not `gb-sample-*`: display-only sample rows stay non-sellable
/// (#4633), while this fixture lets the sample cashier complete a real sale.
pub struct SampleProduct {
    pub key: &'static str,
    pub sku: &'static str,
    pub name: &'static str,
    pub cents: i64,
    pub stock: i64,
    pub category: &'static str,
}

pub const SAMPLE_PRODUCTS: [SampleProduct; 2] = [
    SampleProduct {
        key: "demo-latte",
        sku: "POS-DEMO-LATTE",
        name: "Demo Counter Latte",
        cents: 450,
        stock: 25,
        category: "demo",
    },
    SampleProduct {
        key: "demo-croissant",
        sku: "POS-DEMO-CROISSANT",
        name: "Demo Counter Croissant",
        cents: 325,
        stock: 15,
        category: "demo",
    },
];

/// One fixture order shape. `items` holds `(product key, quantity, unit cents)`
/// so the same deterministic definition drives the SQL insert and the tests.
pub struct SampleOrder {
    pub key: &'static str,
    pub status: &'static str,
    pub payment_method: &'static str,
    pub handoff_status: &'static str,
    pub pending_step: Option<&'static str>,
    pub contact_key: Option<&'static str>,
    pub items: &'static [(&'static str, i64, i64)],
    pub client_suffix: &'static str,
    pub minutes_ago: i64,
}

pub const SAMPLE_ORDERS: [SampleOrder; 3] = [
    SampleOrder {
        key: "order-completed-cash",
        status: "completed",
        payment_method: "cash",
        handoff_status: "walk_in",
        pending_step: None,
        contact_key: None,
        items: &[("demo-latte", 1, 450)],
        client_suffix: "completed-cash",
        minutes_ago: 45,
    },
    SampleOrder {
        key: "order-pending-card",
        status: "completed",
        payment_method: "card",
        handoff_status: "pending",
        pending_step: Some("xrm_order"),
        contact_key: Some("customer-1"),
        items: &[("demo-latte", 2, 450)],
        client_suffix: "pending-card",
        minutes_ago: 30,
    },
    SampleOrder {
        key: "order-failed-pix",
        status: "completed",
        payment_method: "pix",
        handoff_status: "failed",
        pending_step: Some("invoice"),
        contact_key: Some("customer-2"),
        items: &[("demo-croissant", 2, 325)],
        client_suffix: "failed-pix",
        minutes_ago: 15,
    },
];

fn sample_branch_exists(conn: &mut PgConnection) -> Result<bool, diesel::result::Error> {
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let row: CountRow = sql_query("SELECT COUNT(*) AS n FROM branches WHERE id = $1")
        .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
        .get_result(conn)?;
    Ok(row.n > 0)
}

fn money(cents: i64) -> Decimal {
    Decimal::new(cents, 2)
}

fn order_total(order: &SampleOrder) -> Decimal {
    let cents: i64 = order
        .items
        .iter()
        .map(|(_, quantity, unit)| (*quantity).saturating_mul(*unit))
        .sum();
    money(cents)
}

fn fixture_client_reference(branch: Uuid, suffix: &str) -> String {
    let short: String = branch.simple().to_string().chars().take(8).collect();
    format!("pos-sample-{short}-{suffix}")
}

fn insert_sellable_products(conn: &mut PgConnection, branch: Uuid) -> Result<(), diesel::result::Error> {
    for product in &SAMPLE_PRODUCTS {
        let id = sample_row_id(branch, "pos", product.key);
        sql_query(
            "INSERT INTO pos_products \
             (id, sku, name, price, stock, category, active, created_at, branch_id, product_id) \
             VALUES ($1, $2, $3, $4, $5, $6, true, NOW(), $7, NULL) \
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<Text, _>(product.sku)
        .bind::<Text, _>(product.name)
        .bind::<Numeric, _>(money(product.cents))
        .bind::<BigInt, _>(product.stock)
        .bind::<Text, _>(product.category)
        .bind::<SqlUuid, _>(branch)
        .execute(conn)?;
    }
    Ok(())
}

fn insert_sessions(conn: &mut PgConnection, branch: Uuid) -> Result<(), diesel::result::Error> {
    if !relation_exists(conn, "pos_sessions")? {
        return Ok(());
    }
    let open_id = sample_row_id(branch, "pos", "session-open");
    let closed_id = sample_row_id(branch, "pos", "session-closed");
    sql_query(
        "INSERT INTO pos_sessions \
         (id, bot_id, branch_id, operator_id, started_at, closed_at, opening_amount, closing_amount, status) \
         VALUES ($1, $2, $3, $4, NOW(), NULL, 0, NULL, 'open') \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(open_id)
    .bind::<SqlUuid, _>(SAMPLE_BOT_ID)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(SAMPLE_USER_ID)
    .execute(conn)?;
    sql_query(
        "INSERT INTO pos_sessions \
         (id, bot_id, branch_id, operator_id, started_at, closed_at, opening_amount, closing_amount, status) \
         VALUES ($1, $2, $3, $4, NOW() - INTERVAL '1 day', NOW() - INTERVAL '20 hours', 0, 120, 'closed') \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(closed_id)
    .bind::<SqlUuid, _>(SAMPLE_BOT_ID)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(SAMPLE_USER_ID)
    .execute(conn)?;
    Ok(())
}

fn insert_xrm_order(
    conn: &mut PgConnection,
    branch: Uuid,
    order: &SampleOrder,
    customer_id: Option<Uuid>,
    total: Decimal,
    xrm_id: Uuid,
) -> Result<(), diesel::result::Error> {
    if !relation_exists(conn, "sales_orders")? {
        return Ok(());
    }
    let first_product = order
        .items
        .first()
        .map(|(key, _, _)| sample_row_id(branch, "pos", *key));
    let units: i64 = order.items.iter().map(|(_, quantity, _)| *quantity).sum();
    let customer = order.contact_key.unwrap_or("Sample customer");
    sql_query(
        "INSERT INTO sales_orders \
         (id, order_number, customer, items, total, currency, tax_rate, product_id, \
          status, delivery, deal_id, contact_id, account_id, created_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, 'USD', 0, $6, 'pending', 'POS sample sale', NULL, $7, NULL, NOW(), $8) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(xrm_id)
    .bind::<Text, _>(format!("POS-SAMPLE-{}", xrm_id.simple()))
    .bind::<Text, _>(customer)
    .bind::<diesel::sql_types::Integer, _>(units.min(i64::from(i32::MAX)) as i32)
    .bind::<Numeric, _>(total)
    .bind::<Nullable<SqlUuid>, _>(first_product)
    .bind::<Nullable<SqlUuid>, _>(customer_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)?;
    Ok(())
}

fn insert_orders(conn: &mut PgConnection, branch: Uuid) -> Result<(), diesel::result::Error> {
    for order in &SAMPLE_ORDERS {
        let id = sample_row_id(branch, "pos", order.key);
        let contact_id = order
            .contact_key
            .map(|key| sample_row_id(branch, "people", key));
        let total = order_total(order);
        let items: Vec<serde_json::Value> = order
            .items
            .iter()
            .map(|(key, quantity, unit)| {
                let cents = *unit;
                json!({
                    "product_id": sample_row_id(branch, "pos", key).to_string(),
                    "quantity": *quantity,
                    "unit_price": format!("{}.{:02}", cents / 100, cents % 100),
                })
            })
            .collect();
        let items_json = serde_json::Value::Array(items);
        let xrm_order_id = if order.pending_step == Some("invoice") {
            let xrm_id = sample_row_id(branch, "pos", "failed-xrm-order");
            insert_xrm_order(conn, branch, order, contact_id, total, xrm_id)?;
            Some(xrm_id)
        } else {
            None
        };
        let payment_reference = if contact_id.is_some() {
            Some(format!("pos:{id}"))
        } else {
            None
        };
        let client_reference = fixture_client_reference(branch, order.client_suffix);
        sql_query(
            "INSERT INTO pos_orders \
             (id, items, tax, total, status, payment_method, created_at, branch_id, \
              client_reference, currency, contact_id, account_id, settlement_status, \
              handoff_status, handoff_pending_step, xrm_order_id, invoice_id, payment_id, \
              payment_reference) \
             VALUES ($1, $2, 0, $3, $4, $5, NOW() - ($6 || ' minutes')::interval, $7, $8, 'USD', \
                     $9, NULL, 'method_recorded', $10, $11, $12, NULL, NULL, $13) \
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<Jsonb, _>(&items_json)
        .bind::<Numeric, _>(total)
        .bind::<Text, _>(order.status)
        .bind::<Text, _>(order.payment_method)
        .bind::<Text, _>(order.minutes_ago.to_string())
        .bind::<SqlUuid, _>(branch)
        .bind::<Text, _>(&client_reference)
        .bind::<Nullable<SqlUuid>, _>(contact_id)
        .bind::<Text, _>(order.handoff_status)
        .bind::<Nullable<Text>, _>(order.pending_step)
        .bind::<Nullable<SqlUuid>, _>(xrm_order_id)
        .bind::<Nullable<Text>, _>(payment_reference.as_deref())
        .execute(conn)?;
    }
    Ok(())
}

/// Seeds the POS fixture when the dedicated sample branch exists. Safe to call
/// on every POS request: it only touches deterministic sample-branch rows.
pub fn ensure_sample_fixture(conn: &mut PgConnection) -> Result<(), diesel::result::Error> {
    if !sample_branch_exists(conn)? {
        return Ok(());
    }
    let branch = SAMPLE_BRANCH_ID;
    insert_sellable_products(conn, branch)?;
    insert_sessions(conn, branch)?;
    insert_orders(conn, branch)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_ids_are_deterministic_and_branch_scoped() {
        let first = sample_row_id(SAMPLE_BRANCH_ID, "pos", "order-completed-cash");
        let again = sample_row_id(SAMPLE_BRANCH_ID, "pos", "order-completed-cash");
        assert_eq!(first, again);
        assert_ne!(first, sample_row_id(SAMPLE_BRANCH_ID, "pos", "order-pending-card"));
        let other = Uuid::from_u128(1);
        assert_ne!(first, sample_row_id(other, "pos", "order-completed-cash"));
        assert_eq!(
            SAMPLE_BRANCH_ID,
            Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003)
        );
    }

    #[test]
    fn fixture_covers_completed_pending_failed_states_and_payment_methods() {
        let statuses: Vec<&str> = SAMPLE_ORDERS.iter().map(|o| o.handoff_status).collect();
        assert!(statuses.contains(&"walk_in"), "completed sale exists");
        assert!(statuses.contains(&"pending"), "pending handoff exists");
        assert!(statuses.contains(&"failed"), "failed handoff exists");
        let methods: Vec<&str> = SAMPLE_ORDERS.iter().map(|o| o.payment_method).collect();
        for method in ["cash", "card", "pix"] {
            assert!(methods.contains(&method), "payment method {method} is covered");
        }
        assert!(SAMPLE_ORDERS
            .iter()
            .any(|o| o.contact_key.is_some() && o.pending_step.is_some()));
        assert!(SAMPLE_ORDERS.iter().all(|o| order_total(o) > Decimal::ZERO));
    }

    #[test]
    fn fixture_products_are_sellable_and_free_of_secrets() {
        assert!(!SAMPLE_PRODUCTS.is_empty());
        for product in &SAMPLE_PRODUCTS {
            assert!(
                !product.sku.to_ascii_lowercase().starts_with("gb-sample-"),
                "fixture product must stay sellable: {}",
                product.sku
            );
            assert!(product.cents > 0 && product.stock > 0);
        }
        let references: Vec<String> = SAMPLE_ORDERS
            .iter()
            .map(|o| fixture_client_reference(SAMPLE_BRANCH_ID, o.client_suffix))
            .collect();
        let mut sorted = references.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), references.len(), "client references are unique");
        for reference in references {
            assert!(reference.len() <= 128);
            assert!(!reference.chars().any(char::is_control));
            assert!(!reference.to_ascii_lowercase().contains("password"));
            assert!(!reference.to_ascii_lowercase().contains("token"));
        }
    }
}
