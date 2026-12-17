//! Small conversion helpers shared by the bank-feed persistence modules.

use chrono::NaiveDate;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;

pub fn minor_from_decimal(amount: Decimal) -> i64 {
    (amount * Decimal::from(100)).round().to_i64().unwrap_or(0)
}

pub fn decimal_from_minor(amount_minor: i64) -> Decimal {
    Decimal::new(amount_minor, 2)
}

pub fn parse_date(raw: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d").ok()
}

pub fn table_exists(
    conn: &mut diesel::PgConnection,
    name: &str,
) -> Result<bool, crate::error::IntegrationError> {
    use diesel::prelude::*;
    #[derive(diesel::QueryableByName)]
    struct RegRow {
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        name: Option<String>,
    }
    let row: RegRow = diesel::sql_query("SELECT to_regclass($1)::text AS name")
        .bind::<diesel::sql_types::Text, _>(name)
        .get_result(conn)?;
    Ok(row.name.is_some())
}
