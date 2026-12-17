use super::*;
use crate::bank_feed::{
    account_sync_decision, summarize_sync_outcomes, SyncDecision, SyncOutcome,
};
use crate::storage;

#[derive(Clone)]
struct AccountSyncRow {
    id: Uuid,
    provider_id: Option<String>,
    status: String,
    last_sync: Option<chrono::DateTime<Utc>>,
    last_verified_success: Option<chrono::DateTime<Utc>>,
    last_imported_rows: i64,
}

#[derive(diesel::QueryableByName)]
struct AccountSyncDbRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    provider_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    last_sync: Option<chrono::DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    last_verified_success: Option<chrono::DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    last_imported_rows: i64,
}

impl From<AccountSyncDbRow> for AccountSyncRow {
    fn from(row: AccountSyncDbRow) -> Self {
        Self {
            id: row.id,
            provider_id: row.provider_id,
            status: row.status,
            last_sync: row.last_sync,
            last_verified_success: row.last_verified_success,
            last_imported_rows: row.last_imported_rows,
        }
    }
}

fn record_attempt(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    account: &AccountSyncRow,
    decision: &SyncDecision,
    now: chrono::DateTime<Utc>,
) -> Result<(), (StatusCode, String)> {
    let outcome = decision.outcome.as_str();
    if decision.advanced_verified_success {
        if let Some(balance) = decision.balance {
            diesel::sql_query(
                "UPDATE banking_accounts
                 SET last_sync_attempt_at = $1, last_sync_outcome = 'succeeded',
                     last_sync_error = NULL, last_verified_sync_at = $1,
                     last_sync = $1, last_imported_rows = $2, balance = $3
                 WHERE id = $4 AND branch_id = $5",
            )
            .bind::<diesel::sql_types::Timestamptz, _>(now)
            .bind::<diesel::sql_types::BigInt, _>(decision.fetched_rows)
            .bind::<diesel::sql_types::Numeric, _>(balance)
            .bind::<diesel::sql_types::Uuid, _>(account.id)
            .bind::<diesel::sql_types::Uuid, _>(branch)
            .execute(conn)
            .map_err(db::map_diesel_err)?;
        } else {
            diesel::sql_query(
                "UPDATE banking_accounts
                 SET last_sync_attempt_at = $1, last_sync_outcome = 'succeeded',
                     last_sync_error = NULL, last_verified_sync_at = $1, last_sync = $1,
                     last_imported_rows = $2
                 WHERE id = $3 AND branch_id = $4",
            )
            .bind::<diesel::sql_types::Timestamptz, _>(now)
            .bind::<diesel::sql_types::BigInt, _>(decision.fetched_rows)
            .bind::<diesel::sql_types::Uuid, _>(account.id)
            .bind::<diesel::sql_types::Uuid, _>(branch)
            .execute(conn)
            .map_err(db::map_diesel_err)?;
        }
    } else {
        // Failed/unsupported/in-progress attempts update only attempt metadata.
        // Last verified time, legacy audit timestamp, imported rows, status and
        // balance stay intact so an error can never zero a known balance.
        diesel::sql_query(
            "UPDATE banking_accounts
             SET last_sync_attempt_at = $1, last_sync_outcome = $2, last_sync_error = $3
             WHERE id = $4 AND branch_id = $5",
        )
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .bind::<diesel::sql_types::Text, _>(outcome)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(decision.reason)
        .bind::<diesel::sql_types::Uuid, _>(account.id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(conn)
        .map_err(db::map_diesel_err)?;
    }
    Ok(())
}

fn load_account(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<AccountSyncRow>, (StatusCode, String)> {
    let rows: Vec<AccountSyncDbRow> = diesel::sql_query(
        "SELECT id, provider_id, status, last_sync,
                last_verified_sync_at AS last_verified_success,
                last_imported_rows
         FROM banking_accounts
         WHERE branch_id = $1 AND ($2::uuid IS NULL OR id = $2)
         ORDER BY id ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(id)
    .load(conn)
    .map_err(db::map_diesel_err)?;
    Ok(rows.into_iter().map(AccountSyncRow::from).collect())
}

pub async fn sync_account(
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    // Ownership is resolved from the verified branch claim on every action.
    let rows = load_account(&mut conn, branch, Some(id))?;
    let account = match rows.into_iter().next() {
        Some(account) => account,
        None => return Err((StatusCode::NOT_FOUND, format!("Account {id} not found"))),
    };
    let now = Utc::now();
    // No provider adapter is registered in this build; an account without a
    // connector, or with an unavailable connector, must report that truthfully.
    let decision = account_sync_decision(account.provider_id.as_deref(), &account.status, false);
    record_attempt(&mut conn, branch, &account, &decision, now)?;
    match decision.outcome {
        SyncOutcome::Succeeded => Ok(Json(serde_json::json!({
            "success": true,
            "account_id": id,
            "outcome": decision.outcome.as_str(),
            "reason": decision.reason,
            "imported_rows": decision.fetched_rows,
            "last_attempt": now,
            "last_verified_success": now,
            "last_imported_rows": decision.fetched_rows,
            "last_sync": now,
        }))),
        _ => Err((
            StatusCode::CONFLICT,
            decision.reason.unwrap_or("sync_unsupported").to_string(),
        )),
    }
}

pub async fn sync_all_accounts(
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let accounts = load_account(&mut conn, branch, None)?;
    let now = Utc::now();
    let mut results = Vec::with_capacity(accounts.len());
    let mut outcomes = Vec::with_capacity(accounts.len());
    for account in &accounts {
        let decision = account_sync_decision(account.provider_id.as_deref(), &account.status, false);
        record_attempt(&mut conn, branch, account, &decision, now)?;
        outcomes.push(decision.outcome);
        let verified = if decision.advanced_verified_success {
            Some(now)
        } else {
            account.last_verified_success
        };
        let imported = if decision.advanced_verified_success {
            decision.fetched_rows
        } else {
            account.last_imported_rows
        };
        results.push(serde_json::json!({
            "account_id": account.id,
            "success": decision.advanced_verified_success,
            "outcome": decision.outcome.as_str(),
            "reason": decision.reason,
            "imported_rows": decision.fetched_rows,
            "last_imported_rows": imported,
            "last_attempt": now,
            "last_verified_success": verified,
        }));
    }
    let summary = summarize_sync_outcomes(&outcomes);
    Ok(Json(serde_json::json!({
        "success": summary.success(),
        "total": summary.total,
        "succeeded": summary.succeeded,
        "failed": summary.failed,
        "unsupported": summary.unsupported,
        "synced": summary.succeeded,
        "last_sync": serde_json::Value::Null,
        "results": results,
    })))
}
