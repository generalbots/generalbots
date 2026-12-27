use super::*;
use crate::reconcile_evidence::validate_reporting_timezone;

pub(super) fn default_account_type() -> String { "checking".to_string() }
pub(super) fn default_currency() -> String { "BRL".to_string() }
pub async fn list_accounts(headers: HeaderMap) -> Result<Json<Vec<BankAccount>>, (StatusCode, String)> {
    crate::storage::ensure_schema_sync()?;
    db::pool()?.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}"))).and_then(|mut conn| {
        #[derive(diesel::QueryableByName)]
        struct Row {
            #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
            #[diesel(sql_type = diesel::sql_types::Text)] bank: String,
            #[diesel(sql_type = diesel::sql_types::Text)] agency: String,
            #[diesel(sql_type = diesel::sql_types::Text)] account_number: String,
            #[diesel(sql_type = diesel::sql_types::Text)] account_type: String,
            #[diesel(sql_type = diesel::sql_types::Numeric)] balance: Decimal,
            #[diesel(sql_type = diesel::sql_types::Text)] currency: String,
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)] last_sync: Option<chrono::DateTime<Utc>>,
            #[diesel(sql_type = diesel::sql_types::Text)] status: String,
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)] provider_id: Option<String>,
            #[diesel(sql_type = diesel::sql_types::Text)] timezone: String,
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)] last_attempt: Option<chrono::DateTime<Utc>>,
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)] last_verified_success: Option<chrono::DateTime<Utc>>,
            #[diesel(sql_type = diesel::sql_types::Text)] sync_outcome: String,
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)] sync_error: Option<String>,
            #[diesel(sql_type = diesel::sql_types::BigInt)] last_imported_rows: i64,
        }
        let rows: Vec<Row> = diesel::sql_query(
            "SELECT id, bank, agency, account_number, account_type, balance, currency, last_sync, status,
                    provider_id, timezone, last_sync_attempt_at AS last_attempt,
                    last_verified_sync_at AS last_verified_success,
                    last_sync_outcome AS sync_outcome, last_sync_error AS sync_error,
                    last_imported_rows
             FROM banking_accounts WHERE branch_id = $1 ORDER BY bank ASC LIMIT 500",
        )
        .bind::<diesel::sql_types::Uuid, _>(resolve_branch(&headers)?)
        .load(&mut conn)
        .map_err(db::map_diesel_err)?;
        ok(rows.into_iter().map(|r| BankAccount {
            id: r.id, bank: r.bank, agency: r.agency, account_number: r.account_number,
            account_type: r.account_type, balance: decimal_to_string(r.balance),
            currency: r.currency, last_sync: r.last_sync, status: r.status,
            provider_id: r.provider_id, timezone: r.timezone,
            last_attempt: r.last_attempt, last_verified_success: r.last_verified_success,
            sync_outcome: r.sync_outcome, sync_error: r.sync_error,
            last_imported_rows: r.last_imported_rows,
        }).collect())
    })
}
pub async fn create_account(
    headers: HeaderMap,
    Json(req): Json<NewAccount>,
) -> Result<Json<BankAccount>, (StatusCode, String)> {
    if req.bank.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "bank name is required".to_string()));
    }
    let requested_timezone = req.timezone.trim();
    validate_reporting_timezone(requested_timezone)
        .map_err(|reason| (StatusCode::BAD_REQUEST, reason))?;
    let timezone = if requested_timezone.is_empty() {
        default_timezone()
    } else {
        requested_timezone.to_string()
    };
    crate::storage::ensure_schema_sync()?;
    let balance_text = req.balance.trim();
    let balance = if balance_text.is_empty() {
        Decimal::default()
    } else {
        balance_text
            .parse::<Decimal>()
            .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid balance '{balance_text}': {e}")))?
    };
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let id = Uuid::new_v4();
    let provider = req
        .provider_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(String::from);
    // A manually entered account has no verified sync yet: never stamp last_sync.
    diesel::sql_query(
        "INSERT INTO banking_accounts
            (id, branch_id, bank, agency, account_number, account_type, balance, currency,
             last_sync, status, provider_id, timezone, last_sync_attempt_at,
             last_sync_outcome, last_sync_error, last_verified_sync_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NULL, 'active', $9, $10, NULL, 'never_synced', NULL, NULL)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(&req.bank)
    .bind::<diesel::sql_types::Text, _>(&req.agency)
    .bind::<diesel::sql_types::Text, _>(&req.account_number)
    .bind::<diesel::sql_types::Text, _>(&req.account_type)
    .bind::<diesel::sql_types::Numeric, _>(balance)
    .bind::<diesel::sql_types::Text, _>(&req.currency)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(provider.as_deref())
    .bind::<diesel::sql_types::Text, _>(&timezone)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    ok(BankAccount {
        id, bank: req.bank, agency: req.agency, account_number: req.account_number,
        account_type: req.account_type, balance: decimal_to_string(balance),
        currency: req.currency, last_sync: None, status: "active".to_string(),
        provider_id: provider, timezone,
        last_attempt: None, last_verified_success: None,
        sync_outcome: "never_synced".to_string(), sync_error: None,
        last_imported_rows: 0,
    })
}
