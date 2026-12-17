//! Branch-scoped storage helpers for verified banking reconciliation.

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use diesel::prelude::*;
use diesel::OptionalExtension;
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::db;
use crate::reconcile_evidence::{
    reporting_window, status_is_eligible, suggest_matches, summarize_verified, EligibleEntry,
};

#[derive(diesel::QueryableByName, Clone)]
pub(crate) struct EntryRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub(crate) id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub(crate) branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub(crate) account_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(crate) currency: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub(crate) amount: Decimal,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub(crate) booked_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(crate) status: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(crate) side: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub(crate) external_reference: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub(crate) counterparty: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(crate) description: String,
}

impl EntryRow {
    pub(crate) fn eligible_entry(&self) -> EligibleEntry {
        EligibleEntry {
            id: self.id,
            branch_id: self.branch_id,
            currency: self.currency.clone(),
            amount: self.amount,
            booked_at: self.booked_at,
            status: self.status.clone(),
            side: self.side.clone(),
            external_reference: self.external_reference.clone(),
            counterparty: self.counterparty.clone(),
        }
    }
}

#[derive(diesel::QueryableByName)]
pub(crate) struct AccountRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(crate) currency: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(crate) timezone: String,
}

#[derive(diesel::QueryableByName)]
struct SettingsRow {
    #[diesel(sql_type = diesel::sql_types::Integer)]
    tolerance_cents: i32,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    date_window_days: i32,
}

#[derive(diesel::QueryableByName)]
pub(crate) struct LinkRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub(crate) id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub(crate) bank_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub(crate) platform_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(crate) status: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub(crate) reason: Option<String>,
}

pub(crate) fn parse_boundary(
    value: &str,
    label: &str,
) -> Result<NaiveDate, (axum::http::StatusCode, String)> {
    NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").map_err(|e| {
        (
            axum::http::StatusCode::BAD_REQUEST,
            format!("Invalid {label} date '{value}': {e}"),
        )
    })
}

fn period_bounds(
    period: &str,
) -> Result<(NaiveDate, NaiveDate), (axum::http::StatusCode, String)> {
    let invalid = || {
        (
            axum::http::StatusCode::BAD_REQUEST,
            "Period must use YYYY-MM".to_string(),
        )
    };
    let mut parts = period.trim().split('-');
    let year = parts.next().and_then(|v| v.parse::<i32>().ok()).ok_or_else(invalid)?;
    let month = parts
        .next()
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|m| (1..=12).contains(m))
        .ok_or_else(invalid)?;
    if parts.next().is_some() {
        return Err(invalid());
    }
    let out_of_range = || {
        (
            axum::http::StatusCode::BAD_REQUEST,
            "Period is out of range".to_string(),
        )
    };
    let start = NaiveDate::from_ymd_opt(year, month, 1).ok_or_else(out_of_range)?;
    let next_year = if month == 12 {
        year.checked_add(1).ok_or_else(out_of_range)?
    } else {
        year
    };
    let next_month = if month == 12 { 1 } else { month + 1 };
    let end = NaiveDate::from_ymd_opt(next_year, next_month, 1).ok_or_else(out_of_range)?;
    Ok((start, end))
}

pub(crate) fn resolve_period_and_window(
    request: &crate::handlers::ReconcileRequest,
    timezone: &str,
) -> Result<(String, DateTime<Utc>, DateTime<Utc>), (axum::http::StatusCode, String)> {
    let (start, end, period) = match (request.from.as_deref(), request.to.as_deref()) {
        (Some(from), Some(to)) => {
            let start = parse_boundary(from, "start")?;
            let end = parse_boundary(to, "end")?;
            let same_month = start.year() == end.year() && start.month() == end.month();
            let period = if start <= end && same_month {
                start.format("%Y-%m").to_string()
            } else {
                format!("{}..{}", start, end)
            };
            (start, end, period)
        }
        (None, None) => {
            let period = request
                .period
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(String::from)
                .unwrap_or_else(|| Utc::now().format("%Y-%m").to_string());
            let (start, end) = period_bounds(&period)?;
            (start, end, period)
        }
        _ => {
            return Err((
                axum::http::StatusCode::BAD_REQUEST,
                "Both from and to booking boundaries are required".to_string(),
            ));
        }
    };
    let (window_start, window_end) = reporting_window(start, end, timezone).map_err(|reason| {
        (
            axum::http::StatusCode::BAD_REQUEST,
            format!("Invalid booking interval: {reason}"),
        )
    })?;
    Ok((period, window_start, window_end))
}

pub(crate) fn load_account(
    conn: &mut PgConnection,
    branch: Uuid,
    account_id: Option<Uuid>,
) -> Result<Option<AccountRow>, diesel::result::Error> {
    diesel::sql_query(
        "SELECT currency, timezone
         FROM banking_accounts
         WHERE branch_id = $1 AND ($2::uuid IS NULL OR id = $2)
         ORDER BY id ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(account_id)
    .get_result(conn)
    .optional()
}

pub(crate) fn load_match_rules(
    conn: &mut PgConnection,
    branch: Uuid,
) -> Result<(Decimal, Duration), diesel::result::Error> {
    let row: Option<SettingsRow> = diesel::sql_query(
        "SELECT tolerance_cents, date_window_days FROM banking_settings WHERE branch_id = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result(conn)
    .optional()?;
    let (cents, days) = match row {
        Some(settings) => (settings.tolerance_cents, settings.date_window_days),
        None => (1, 3),
    };
    Ok((
        Decimal::new(i64::from(cents.clamp(0, 100)), 2),
        Duration::days(i64::from(days.clamp(0, 30))),
    ))
}

pub(crate) fn load_entries(
    conn: &mut PgConnection,
    branch: Uuid,
    account_id: Option<Uuid>,
    currency: Option<&str>,
    window_start: Option<DateTime<Utc>>,
    window_end: Option<DateTime<Utc>>,
) -> Result<Vec<EntryRow>, diesel::result::Error> {
    diesel::sql_query(
        "SELECT id, branch_id, account_id, currency, amount, booked_at, status, side,
                external_reference, counterparty, description
         FROM banking_transactions
         WHERE branch_id = $1
           AND ($2::uuid IS NULL OR account_id = $2)
           AND ($3::text IS NULL OR UPPER(TRIM(currency)) = $3)
           AND ($4::timestamptz IS NULL OR booked_at >= $4)
           AND ($5::timestamptz IS NULL OR booked_at < $5)
           AND LOWER(TRIM(side)) IN ('bank', 'platform')
         ORDER BY booked_at ASC, id ASC
         LIMIT 10000",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(account_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(currency)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(window_start)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(window_end)
    .load(conn)
}

pub(crate) fn load_links(
    conn: &mut PgConnection,
    branch: Uuid,
) -> Result<Vec<LinkRow>, diesel::result::Error> {
    diesel::sql_query(
        "SELECT id, bank_id, platform_id, status, reason
         FROM banking_reconcile_matches
         WHERE branch_id = $1 AND status IN ('confirmed', 'suggested')
         ORDER BY created_at ASC, id ASC
         LIMIT 10000",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(conn)
}

pub(crate) fn split_links(rows: &[LinkRow]) -> (Vec<(Uuid, Uuid)>, Vec<(Uuid, Uuid)>) {
    let mut confirmed = Vec::new();
    let mut suggested = Vec::new();
    for link in rows {
        if link.status.eq_ignore_ascii_case("confirmed") {
            confirmed.push((link.bank_id, link.platform_id));
        } else if link.status.eq_ignore_ascii_case("suggested") {
            suggested.push((link.bank_id, link.platform_id));
        }
    }
    (confirmed, suggested)
}

pub(crate) fn execute_reconcile(
    conn: &mut PgConnection,
    branch: Uuid,
    request: &crate::handlers::ReconcileRequest,
    now: DateTime<Utc>,
) -> Result<crate::handlers::ReconcileResult, (axum::http::StatusCode, String)> {
    let account = load_account(conn, branch, request.account_id).map_err(db::map_diesel_err)?;
    if request.account_id.is_some() && account.is_none() {
        return Err((
            axum::http::StatusCode::NOT_FOUND,
            "Selected account was not found".to_string(),
        ));
    }
    let account_currency = account
        .as_ref()
        .map(|row| row.currency.trim().to_ascii_uppercase())
        .filter(|value| !value.is_empty());
    let requested_currency = request
        .currency
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_ascii_uppercase());
    if let (Some(requested), Some(owned)) = (&requested_currency, &account_currency) {
        if requested != owned {
            return Err((
                axum::http::StatusCode::BAD_REQUEST,
                format!("currency_mismatch: requested {requested} does not match account {owned}"),
            ));
        }
    }
    let currency = requested_currency.or(account_currency);
    let timezone = account
        .as_ref()
        .map(|row| row.timezone.trim())
        .filter(|value| !value.is_empty())
        .unwrap_or("UTC");
    let (period, window_start, window_end) = resolve_period_and_window(request, timezone)?;
    let entries = load_entries(
        conn,
        branch,
        request.account_id,
        currency.as_deref(),
        Some(window_start),
        Some(window_end),
    )
    .map_err(db::map_diesel_err)?;
    let eligible: Vec<EligibleEntry> = entries
        .iter()
        .filter(|row| status_is_eligible(&row.status))
        .map(EntryRow::eligible_entry)
        .collect();
    let (tolerance, tolerance_window) = load_match_rules(conn, branch).map_err(db::map_diesel_err)?;
    let link_rows = load_links(conn, branch).map_err(db::map_diesel_err)?;
    let (confirmed, mut suggested) = split_links(&link_rows);
    let computed = suggest_matches(&eligible, &confirmed, tolerance, tolerance_window);
    for item in &computed {
        suggested.push((item.bank_id, item.platform_id));
    }
    let summary = summarize_verified(&eligible, &confirmed, &suggested, tolerance, tolerance_window);
    let total_amount: Decimal = eligible.iter().map(|row| row.amount).sum();
    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO banking_reconcile_results
            (id, period, matched, unmatched, total_amount, status, created_at, branch_id,
             verified, synthetic, run_kind, account_id, currency, window_start, window_end,
             confirmed_amount, suggested_amount, unmatched_amount, error_reason)
         VALUES ($1, $2, $3, $4, $5, 'completed', $6, $7, TRUE, FALSE, 'verified',
                 $8, $9, $10, $11, $12, $13, $14, NULL)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(&period)
    .bind::<diesel::sql_types::BigInt, _>(summary.matched)
    .bind::<diesel::sql_types::BigInt, _>(summary.unmatched)
    .bind::<diesel::sql_types::Numeric, _>(total_amount)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(request.account_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(currency.as_deref())
    .bind::<diesel::sql_types::Timestamptz, _>(window_start)
    .bind::<diesel::sql_types::Timestamptz, _>(window_end)
    .bind::<diesel::sql_types::Numeric, _>(summary.confirmed_amount)
    .bind::<diesel::sql_types::Numeric, _>(summary.suggested_amount)
    .bind::<diesel::sql_types::Numeric, _>(summary.unmatched_amount)
    .execute(conn)
    .map_err(db::map_diesel_err)?;
    Ok(crate::handlers::ReconcileResult {
        id,
        period,
        matched: summary.matched,
        unmatched: summary.unmatched,
        total_amount: total_amount.to_string(),
        status: "completed".to_string(),
        created_at: now,
        verified: true,
        synthetic: false,
        run_kind: "verified".to_string(),
        account_id: request.account_id,
        currency,
        window_start: Some(window_start),
        window_end: Some(window_end),
        confirmed_amount: summary.confirmed_amount.to_string(),
        suggested_amount: summary.suggested_amount.to_string(),
        unmatched_amount: summary.unmatched_amount.to_string(),
        error_reason: None,
    })
}
