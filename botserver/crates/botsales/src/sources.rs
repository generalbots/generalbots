//! Read-only lookups into the CRM pipeline and the product catalog (#3077).
//!
//! The sales documents only store a `deal_id`/`product_id`; nothing used to
//! check that the referenced row existed in the caller's own workspace, so a
//! quote could point at another tenant's deal and an invoice could be raised
//! from a free-text amount with no catalog price. These helpers resolve the
//! reference inside the caller's branch and hand back the values the document
//! must inherit (contact, account, amount, currency, tax).

use diesel::{OptionalExtension, RunQueryDsl};
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::values::decimal_from_f64;

/// The parts of a won deal a document inherits.
#[derive(Debug, Clone)]
pub(crate) struct DealSnapshot {
    pub contact_id: Option<Uuid>,
    pub account_id: Option<Uuid>,
    pub value: Option<Decimal>,
    pub currency: Option<String>,
}

#[derive(diesel::QueryableByName)]
struct DealRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    contact_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    account_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Double>)]
    value: Option<f64>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    currency: Option<String>,
}

fn deal_row(
    conn: &mut diesel::PgConnection,
    table: &str,
    id: Uuid,
    branch_id: Uuid,
) -> Result<Option<DealRow>, diesel::result::Error> {
    // `table` is one of the two literals below — never caller input.
    let sql = format!(
        "SELECT contact_id, account_id, value, currency \
         FROM {table} \
         WHERE id = $1 AND (branch_id = $2 OR branch_id = $3) \
         ORDER BY (branch_id = $2) DESC LIMIT 1"
    );
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .bind::<diesel::sql_types::Uuid, _>(Uuid::nil())
        .get_result::<DealRow>(conn)
        .optional()
}

/// Resolves a deal inside the caller's branch.
///
/// `crm_deals` is the canonical CRM pipeline; `crm_opportunities` is the older
/// table the pipeline UI still reads, so a document raised from either link
/// stays traceable. A deal that belongs to another branch resolves to `None`
/// and the handler rejects the request instead of storing a cross-tenant id.
pub(crate) fn lookup_deal(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    id: Uuid,
) -> Option<DealSnapshot> {
    let row = match deal_row(conn, "crm_deals", id, branch_id) {
        Ok(Some(row)) => Some(row),
        Ok(None) => match deal_row(conn, "crm_opportunities", id, branch_id) {
            Ok(row) => row,
            Err(e) => {
                log::warn!("crm_opportunities lookup failed for deal {id}: {e}");
                None
            }
        },
        Err(e) => {
            log::warn!("crm_deals lookup failed for deal {id}: {e}");
            None
        }
    }?;
    Some(DealSnapshot {
        contact_id: row.contact_id,
        account_id: row.account_id,
        value: row.value.map(decimal_from_f64),
        currency: row.currency,
    })
}

/// The catalog values a quote/order line inherits from a product or service.
#[derive(Debug, Clone)]
pub(crate) struct ProductSnapshot {
    pub name: String,
    pub price: Decimal,
    pub currency: String,
    pub tax_rate: Decimal,
}

#[derive(diesel::QueryableByName)]
struct ProductRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    price: Decimal,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    tax_rate: Decimal,
}

/// Resolves an active product from the catalog, preferring the caller's branch
/// and falling back to the global (`nil`) catalog the Store shows.
pub(crate) fn lookup_product(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    id: Uuid,
) -> Option<ProductSnapshot> {
    let result = diesel::sql_query(
        "SELECT name, price, currency, tax_rate FROM products \
         WHERE id = $1 AND is_active = TRUE \
           AND (branch_id = $2 OR branch_id = $3) \
         ORDER BY (branch_id = $2) DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(Uuid::nil())
    .get_result::<ProductRow>(conn);
    match result {
        Ok(row) => Some(ProductSnapshot {
            name: row.name,
            price: row.price,
            currency: row.currency,
            tax_rate: row.tax_rate,
        }),
        Err(diesel::result::Error::NotFound) => None,
        Err(e) => {
            log::warn!("product lookup failed for {id}: {e}");
            None
        }
    }
}
