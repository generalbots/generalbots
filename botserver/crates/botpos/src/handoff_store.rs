//! Stored POS order reads, branch-scoped customer lookups and Billing helpers
//! shared by the #4440 handoff.

use axum::http::StatusCode;
use chrono::Utc;
use diesel::prelude::*;
use diesel::sql_types::{Bool, Jsonb, Nullable, Numeric, Text, Timestamptz, Uuid as SqlUuid};
use rust_decimal::Decimal;
use std::str::FromStr;
use uuid::Uuid;

use crate::db;
use crate::handlers::{items_from_json, Order, OrderItem};
use crate::handoff::{normalize_currency, HandoffIntent, LIFECYCLE_LIMITATIONS};

#[derive(Debug, Clone)]
pub(crate) struct StoredOrder {
    pub(crate) id: Uuid,
    pub(crate) items: Vec<OrderItem>,
    pub(crate) tax: Decimal,
    pub(crate) total: Decimal,
    pub(crate) status: String,
    pub(crate) payment_method: String,
    pub(crate) currency: String,
    pub(crate) contact_id: Option<Uuid>,
    pub(crate) account_id: Option<Uuid>,
    pub(crate) settlement_status: String,
    pub(crate) handoff_status: String,
    pub(crate) handoff_pending_step: Option<String>,
    pub(crate) xrm_order_id: Option<Uuid>,
    pub(crate) invoice_id: Option<Uuid>,
    pub(crate) payment_id: Option<Uuid>,
    pub(crate) payment_reference: Option<String>,
    pub(crate) client_reference: Option<String>,
    pub(crate) created_at: chrono::DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
struct StoredOrderRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Jsonb)]
    items: serde_json::Value,
    #[diesel(sql_type = Numeric)]
    tax: Decimal,
    #[diesel(sql_type = Numeric)]
    total: Decimal,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Text)]
    payment_method: String,
    #[diesel(sql_type = Text)]
    currency: String,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    contact_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    account_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    settlement_status: String,
    #[diesel(sql_type = Text)]
    handoff_status: String,
    #[diesel(sql_type = Nullable<Text>)]
    handoff_pending_step: Option<String>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    xrm_order_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    invoice_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    payment_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    payment_reference: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    client_reference: Option<String>,
    #[diesel(sql_type = Timestamptz)]
    created_at: chrono::DateTime<Utc>,
}

const STORED_COLUMNS: &str = "id, items, tax, total, status, payment_method, currency, \
    contact_id, account_id, settlement_status, handoff_status, handoff_pending_step, \
    xrm_order_id, invoice_id, payment_id, payment_reference, client_reference, created_at";

impl From<StoredOrderRow> for StoredOrder {
    fn from(row: StoredOrderRow) -> Self {
        Self {
            id: row.id,
            items: items_from_json(&row.items),
            tax: row.tax,
            total: row.total,
            status: row.status,
            payment_method: row.payment_method,
            currency: row.currency,
            contact_id: row.contact_id,
            account_id: row.account_id,
            settlement_status: row.settlement_status,
            handoff_status: row.handoff_status,
            handoff_pending_step: row.handoff_pending_step,
            xrm_order_id: row.xrm_order_id,
            invoice_id: row.invoice_id,
            payment_id: row.payment_id,
            payment_reference: row.payment_reference,
            client_reference: row.client_reference,
            created_at: row.created_at,
        }
    }
}

pub(crate) fn order_from_stored(row: StoredOrder) -> Order {
    Order {
        id: row.id,
        items: row.items,
        tax: row.tax.to_string(),
        total: row.total.to_string(),
        status: row.status,
        payment_method: row.payment_method,
        created_at: row.created_at,
        client_reference: row.client_reference,
        currency: row.currency,
        contact_id: row.contact_id,
        account_id: row.account_id,
        settlement_status: row.settlement_status,
        handoff_status: row.handoff_status,
        handoff_pending_step: row.handoff_pending_step,
        xrm_order_id: row.xrm_order_id,
        invoice_id: row.invoice_id,
        payment_id: row.payment_id,
        payment_reference: row.payment_reference,
        lifecycle_limitations: LIFECYCLE_LIMITATIONS
            .iter()
            .map(|value| (*value).to_string())
            .collect(),
    }
}

pub(crate) fn load_stored(
    conn: &mut PgConnection,
    branch: Uuid,
    order_id: Uuid,
    lock: bool,
) -> Result<Option<StoredOrder>, diesel::result::Error> {
    let suffix = if lock { " FOR UPDATE" } else { "" };
    let sql = format!(
        "SELECT {STORED_COLUMNS} FROM pos_orders WHERE id = $1 AND branch_id = $2 LIMIT 1{suffix}"
    );
    let row: Option<StoredOrderRow> = diesel::sql_query(sql)
        .bind::<SqlUuid, _>(order_id)
        .bind::<SqlUuid, _>(branch)
        .get_result(conn)
        .optional()?;
    Ok(row.map(StoredOrder::from))
}

#[derive(diesel::QueryableByName)]
struct ExistsRow {
    #[diesel(sql_type = Bool)]
    present: bool,
}

fn table_exists(conn: &mut PgConnection, table: &str) -> Result<bool, diesel::result::Error> {
    let row: ExistsRow = diesel::sql_query("SELECT to_regclass($1::text) IS NOT NULL AS present")
        .bind::<Text, _>(table)
        .get_result(conn)?;
    Ok(row.present)
}

#[derive(diesel::QueryableByName)]
struct ContactRow {
    #[diesel(sql_type = Nullable<Text>)]
    first_name: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    last_name: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    email: Option<String>,
}

#[derive(diesel::QueryableByName)]
struct AccountRow {
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Nullable<Text>)]
    email: Option<String>,
}

fn lookup_contact(
    conn: &mut PgConnection,
    branch: Uuid,
    id: Uuid,
) -> Result<(String, Option<String>), (StatusCode, String)> {
    let present = table_exists(conn, "xrm_contacts").map_err(db::map_diesel_err)?;
    if !present {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "Customer records are unavailable in this workspace".to_string(),
        ));
    }
    let row: Option<ContactRow> = diesel::sql_query(
        "SELECT first_name, last_name, email FROM xrm_contacts \
         WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(branch)
    .get_result(conn)
    .optional()
    .map_err(db::map_diesel_err)?;
    let row = row.ok_or((
        StatusCode::NOT_FOUND,
        format!("Customer {id} does not exist in this branch"),
    ))?;
    let name_parts: Vec<String> = [row.first_name, row.last_name]
        .into_iter()
        .flatten()
        .map(|part| part.trim().to_string())
        .filter(|part| !part.is_empty())
        .collect();
    let name = if !name_parts.is_empty() {
        name_parts.join(" ")
    } else if let Some(email) = row.email.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
        email.to_string()
    } else {
        id.to_string()
    };
    Ok((name, row.email))
}

fn lookup_account(
    conn: &mut PgConnection,
    branch: Uuid,
    id: Uuid,
) -> Result<(String, Option<String>), (StatusCode, String)> {
    let present = table_exists(conn, "xrm_accounts").map_err(db::map_diesel_err)?;
    if !present {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "Account records are unavailable in this workspace".to_string(),
        ));
    }
    let row: Option<AccountRow> = diesel::sql_query(
        "SELECT name, email FROM xrm_accounts WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(branch)
    .get_result(conn)
    .optional()
    .map_err(db::map_diesel_err)?;
    let row = row.ok_or((
        StatusCode::NOT_FOUND,
        format!("Account {id} does not exist in this branch"),
    ))?;
    let name = if row.name.trim().is_empty() {
        id.to_string()
    } else {
        row.name
    };
    Ok((name, row.email))
}

pub(crate) fn build_intent(
    conn: &mut PgConnection,
    branch: Uuid,
    contact_id: Option<Uuid>,
    account_id: Option<Uuid>,
    currency: String,
    payment_method: String,
) -> Result<HandoffIntent, (StatusCode, String)> {
    if contact_id.is_none() && account_id.is_none() {
        return Ok(HandoffIntent {
            contact_id: None,
            account_id: None,
            currency,
            payment_method,
            customer_name: String::new(),
            customer_email: None,
        });
    }
    let contact = match contact_id {
        Some(id) => Some(lookup_contact(conn, branch, id)?),
        None => None,
    };
    let account = match account_id {
        Some(id) => Some(lookup_account(conn, branch, id)?),
        None => None,
    };
    let (customer_name, customer_email) = match (&contact, &account) {
        (Some((name, email)), _) => (name.clone(), email.clone()),
        (None, Some((name, email))) => (name.clone(), email.clone()),
        (None, None) => (String::new(), None),
    };
    Ok(HandoffIntent {
        contact_id,
        account_id,
        currency,
        payment_method,
        customer_name,
        customer_email,
    })
}

pub(crate) fn intent_from_stored(
    conn: &mut PgConnection,
    branch: Uuid,
    row: &StoredOrder,
) -> Result<HandoffIntent, (StatusCode, String)> {
    let currency = normalize_currency(Some(row.currency.clone()))?;
    build_intent(
        conn,
        branch,
        row.contact_id,
        row.account_id,
        currency,
        row.payment_method.clone(),
    )
}

pub(crate) fn parse_price(raw: &str) -> Decimal {
    Decimal::from_str(raw).unwrap_or(Decimal::ZERO)
}

pub(crate) fn billing_scope(
    conn: &mut PgConnection,
    branch: Uuid,
) -> Result<(Uuid, Uuid, Uuid), diesel::result::Error> {
    #[derive(diesel::QueryableByName)]
    struct IdRow {
        #[diesel(sql_type = SqlUuid)]
        id: Uuid,
    }
    let branch_row: Option<IdRow> =
        diesel::sql_query("SELECT org_id AS id FROM branches WHERE id = $1 LIMIT 1")
            .bind::<SqlUuid, _>(branch)
            .get_result(conn)
            .optional()?;
    let invoice_branch = if branch_row.is_some() {
        branch
    } else {
        log::warn!("branch {branch} is not provisioned; POS invoice uses the nil branch");
        Uuid::nil()
    };
    let bot_row: Option<IdRow> = diesel::sql_query(
        "SELECT id FROM bots WHERE branch_id = $1 \
         ORDER BY is_default_for_branch DESC, created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(invoice_branch)
    .get_result(conn)
    .optional()?;
    let bot_id = bot_row.map(|row| row.id).unwrap_or(Uuid::nil());
    Ok((invoice_branch, invoice_branch, bot_id))
}

pub(crate) fn product_description(
    conn: &mut PgConnection,
    branch: Uuid,
    product_id: Uuid,
) -> String {
    #[derive(diesel::QueryableByName)]
    struct NameRow {
        #[diesel(sql_type = Text)]
        name: String,
    }
    let pos_row: Option<NameRow> = diesel::sql_query(
        "SELECT name FROM pos_products WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(product_id)
    .bind::<SqlUuid, _>(branch)
    .get_result(conn)
    .optional()
    .ok()
    .flatten();
    if let Some(row) = pos_row {
        if !row.name.trim().is_empty() {
            return row.name;
        }
    }
    let catalog_row: Option<NameRow> = diesel::sql_query(
        "SELECT name FROM products WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(product_id)
    .bind::<SqlUuid, _>(branch)
    .get_result(conn)
    .optional()
    .ok()
    .flatten();
    match catalog_row {
        Some(row) if !row.name.trim().is_empty() => row.name,
        _ => format!("Product {product_id}"),
    }
}
