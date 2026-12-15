use std::collections::HashSet;

use axum::{extract::rejection::JsonRejection, Extension};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use chrono::{DateTime, Datelike, Months, NaiveDate};
use diesel::pg::PgConnection;
use diesel::result::QueryResult;
use diesel::sql_types::{Jsonb, Numeric, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};

use super::*;

type HistoryError = (StatusCode, &'static str);

pub(super) const NO_HISTORY: HistoryError = (
    StatusCode::CONFLICT,
    "banking-statement-missing-history",
);
pub(super) const NO_ACCOUNT: HistoryError = (
    StatusCode::NOT_FOUND,
    "banking-statement-missing-account",
);
const INVALID_PERIOD: HistoryError = (
    StatusCode::BAD_REQUEST,
    "banking-statement-invalid-period",
);
const INVALID_EVIDENCE: HistoryError = (
    StatusCode::UNPROCESSABLE_ENTITY,
    "banking-statement-invalid-evidence",
);

#[derive(Debug, PartialEq, Eq)]
pub(super) struct StatementPeriod {
    pub(super) start: DateTime<Utc>,
    pub(super) end: DateTime<Utc>,
}

impl StatementPeriod {
    pub(super) fn closed(value: &str, now: DateTime<Utc>) -> Result<Self, HistoryError> {
        if value.len() != 7 || value.as_bytes()[4] != b'-' {
            return Err(INVALID_PERIOD);
        }
        let (year, month) = value.split_once('-').ok_or(INVALID_PERIOD)?;
        if !year.bytes().chain(month.bytes()).all(|ch| ch.is_ascii_digit()) {
            return Err(INVALID_PERIOD);
        }
        let year = year.parse::<i32>().map_err(|_| INVALID_PERIOD)?;
        let month = month.parse::<u32>().map_err(|_| INVALID_PERIOD)?;
        let date = NaiveDate::from_ymd_opt(year, month, 1).ok_or(INVALID_PERIOD)?;
        let start = date.and_hms_opt(0, 0, 0).ok_or(INVALID_PERIOD)?.and_utc();
        let end = date
            .checked_add_months(Months::new(1))
            .and_then(|next| next.and_hms_opt(0, 0, 0))
            .ok_or(INVALID_PERIOD)?
            .and_utc();
        if start.year() < 1 || end > now {
            return Err(INVALID_PERIOD);
        }
        Ok(Self { start, end })
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct PostedEntry {
    reference: String,
    booked_at: DateTime<Utc>,
    /// Signed in the account currency. A reversal has the opposite sign of
    /// the original transaction and is booked at its own posting timestamp.
    #[serde(with = "rust_decimal::serde::str")]
    amount: Decimal,
}

#[derive(Debug, Deserialize)]
pub struct StatementHistoryUpload {
    account_id: Uuid,
    period: String,
    currency: String,
    source_reference: String,
    #[serde(with = "rust_decimal::serde::str")]
    opening: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    closing: Decimal,
    posted_entries: Vec<PostedEntry>,
}

impl StatementHistoryUpload {
    fn validate(&mut self, period: &StatementPeriod) -> Result<(), HistoryError> {
        self.source_reference = self.source_reference.trim().to_owned();
        if self.source_reference.is_empty()
            || self.source_reference.len() > 200
            || self.source_reference.chars().any(char::is_control)
            || self.currency.len() != 3
            || !self.currency.bytes().all(|byte| byte.is_ascii_uppercase())
            || !fits_storage(self.opening)
            || !fits_storage(self.closing)
        {
            return Err(INVALID_EVIDENCE);
        }
        let mut net = Decimal::ZERO;
        let mut seen = HashSet::new();
        for entry in &mut self.posted_entries {
            entry.reference = entry.reference.trim().to_owned();
            entry.amount = entry.amount.normalize();
            if entry.booked_at < period.start
                || entry.booked_at >= period.end
                || entry.reference.is_empty()
                || entry.reference.len() > 200
                || entry.reference.chars().any(char::is_control)
                || !fits_storage(entry.amount)
                || !seen.insert(entry.reference.as_str())
            {
                return Err(INVALID_EVIDENCE);
            }
            net = net.checked_add(entry.amount).ok_or(INVALID_EVIDENCE)?;
        }
        drop(seen);
        if self.opening.checked_add(net) != Some(self.closing) {
            return Err(INVALID_EVIDENCE);
        }
        self.posted_entries.sort_by(|a, b| {
            a.booked_at.cmp(&b.booked_at).then_with(|| a.reference.cmp(&b.reference))
        });
        Ok(())
    }
}

fn fits_storage(amount: Decimal) -> bool {
    amount.scale() <= 4 && amount.abs() < Decimal::from(100_000_000_000_000_i64)
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct StatementAccount {
    #[diesel(sql_type = Text)]
    bank: String,
    #[diesel(sql_type = Text)]
    account_number: String,
    #[diesel(sql_type = Text)]
    pub(super) currency: String,
}

impl StatementAccount {
    pub(super) fn label(&self) -> String {
        format!("{} {}", self.bank, self.account_number).trim_end().to_owned()
    }
}

pub(super) fn statement_account(
    conn: &mut PgConnection,
    branch: Uuid,
    account_id: Uuid,
) -> QueryResult<Option<StatementAccount>> {
    diesel::sql_query(
        "SELECT bank, account_number, currency FROM banking_accounts
         WHERE id = $1 AND branch_id = $2",
    )
    .bind::<SqlUuid, _>(account_id)
    .bind::<SqlUuid, _>(branch)
    .get_result(conn)
    .optional()
}

#[derive(diesel::QueryableByName)]
pub(super) struct StoredHistory {
    #[diesel(sql_type = SqlUuid)]
    pub(super) id: Uuid,
    #[diesel(sql_type = Text)]
    pub(super) currency: String,
    #[diesel(sql_type = Text)]
    source_reference: String,
    #[diesel(sql_type = Numeric)]
    pub(super) opening: Decimal,
    #[diesel(sql_type = Numeric)]
    pub(super) closing: Decimal,
    #[diesel(sql_type = Jsonb)]
    posted_entries: Value,
}

pub(super) fn statement_history(
    conn: &mut PgConnection,
    branch: Uuid,
    account_id: Uuid,
    month: &StatementPeriod,
) -> QueryResult<Option<StoredHistory>> {
    diesel::sql_query(
        "SELECT id, currency, source_reference, opening, closing, posted_entries
         FROM banking_statement_history
         WHERE branch_id = $1 AND account_id = $2 AND period_start = $3 AND period_end = $4",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(account_id)
    .bind::<Timestamptz, _>(month.start)
    .bind::<Timestamptz, _>(month.end)
    .get_result(conn)
    .optional()
}

pub async fn import_statement_history(
    user: Option<Extension<AuthenticatedUser>>,
    headers: HeaderMap,
    request: Result<Json<StatementHistoryUpload>, JsonRejection>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    let Some(Extension(user)) = user.filter(|user| user.is_authenticated() && user.is_admin()) else {
        return Err(localized_error(
            &headers,
            (StatusCode::FORBIDDEN, "banking-statement-admin-required"),
        ));
    };
    let Json(mut request) = request.map_err(|_| localized_error(&headers, INVALID_EVIDENCE))?;
    let period = StatementPeriod::closed(&request.period, Utc::now())
        .map_err(|error| localized_error(&headers, error))?;
    request.validate(&period).map_err(|error| localized_error(&headers, error))?;
    crate::storage::ensure_schema_sync()?;
    let mut conn = db::pool()?.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}"))
    })?;
    let account = statement_account(&mut conn, branch, request.account_id)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| localized_error(&headers, NO_ACCOUNT))?;
    if !request.currency.eq_ignore_ascii_case(&account.currency) {
        return Err(localized_error(&headers, INVALID_EVIDENCE));
    }
    let evidence = serde_json::to_value(&request.posted_entries)
        .map_err(|_| localized_error(&headers, INVALID_EVIDENCE))?;
    let id = store_history(&mut conn, branch, user.user_id, &period, request, evidence)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| localized_error(
            &headers,
            (StatusCode::CONFLICT, "banking-statement-history-conflict"),
        ))?;
    ok(json!({ "history_id": id }))
}

fn store_history(
    conn: &mut PgConnection,
    branch: Uuid,
    actor: Uuid,
    period: &StatementPeriod,
    request: StatementHistoryUpload,
    evidence: Value,
) -> QueryResult<Option<Uuid>> {
    diesel::sql_query(
        "INSERT INTO banking_statement_history
           (id, branch_id, account_id, period_start, period_end, currency,
            source_reference, attested_by, opening, closing, posted_entries)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
         ON CONFLICT (branch_id, account_id, period_start) DO NOTHING",
    )
    .bind::<SqlUuid, _>(Uuid::new_v4())
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(request.account_id)
    .bind::<Timestamptz, _>(period.start)
    .bind::<Timestamptz, _>(period.end)
    .bind::<Text, _>(&request.currency)
    .bind::<Text, _>(&request.source_reference)
    .bind::<SqlUuid, _>(actor)
    .bind::<Numeric, _>(request.opening)
    .bind::<Numeric, _>(request.closing)
    .bind::<Jsonb, _>(&evidence)
    .execute(conn)?;
    Ok(statement_history(conn, branch, request.account_id, period)?
        .filter(|stored| {
            stored.currency == request.currency
                && stored.source_reference == request.source_reference
                && stored.opening == request.opening
                && stored.closing == request.closing
                && stored.posted_entries == evidence
        })
        .map(|stored| stored.id))
}

pub(super) fn localized_error(headers: &HeaderMap, (status, key): HistoryError) -> (StatusCode, String) {
    let locale = botcore::i18n::locale_from_headers(headers);
    (status, botcore::i18n::translate(&locale, key, &[]))
}

#[cfg(test)]
#[path = "statement_history_tests.rs"]
mod tests;
