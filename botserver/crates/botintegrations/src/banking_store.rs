//! Persistence for single-use banking authorization requests (#4386).

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::IntegrationError;
use crate::scope::ConnectionScope;

#[derive(diesel::QueryableByName)]
struct RequestRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    connection_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    bot_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    owner_user_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    provider_slug: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    environment: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    institution_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    institution_name: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    session_id: String,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    requested_accounts: Value,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    requested_scopes: Value,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    available_accounts: Value,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pkce_verifier: String,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    renew_only: bool,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    reconnect: bool,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    consent_expires_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    base: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    return_to: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    reason: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    expires_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    used_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct BankingAuthorizationRequest {
    pub id: Uuid,
    pub connection_id: Option<Uuid>,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub bot_id: Uuid,
    pub owner_user_id: Uuid,
    pub provider_slug: String,
    pub environment: String,
    pub institution_id: Option<String>,
    pub institution_name: Option<String>,
    pub session_id: String,
    pub requested_accounts: Vec<String>,
    pub requested_scopes: Vec<String>,
    pub available_accounts: Vec<String>,
    pub pkce_verifier: String,
    pub renew_only: bool,
    pub reconnect: bool,
    pub consent_expires_at: Option<DateTime<Utc>>,
    pub base: String,
    pub return_to: String,
    pub status: String,
    pub reason: Option<String>,
    pub expires_at: DateTime<Utc>,
    pub used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

pub struct NewBankingAuthorizationRequest<'a> {
    pub connection_id: Option<Uuid>,
    pub provider_slug: &'a str,
    pub environment: &'a str,
    pub institution_id: Option<&'a str>,
    pub institution_name: Option<&'a str>,
    pub session_id: &'a str,
    pub requested_accounts: &'a [String],
    pub requested_scopes: &'a [String],
    pub pkce_verifier: &'a str,
    pub renew_only: bool,
    pub reconnect: bool,
    pub consent_expires_at: Option<DateTime<Utc>>,
    pub base: &'a str,
    pub return_to: &'a str,
    pub expires_at: DateTime<Utc>,
}

fn json_strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn row_to_request(row: RequestRow) -> BankingAuthorizationRequest {
    BankingAuthorizationRequest {
        id: row.id,
        connection_id: row.connection_id,
        org_id: row.org_id,
        branch_id: row.branch_id,
        bot_id: row.bot_id,
        owner_user_id: row.owner_user_id,
        provider_slug: row.provider_slug,
        environment: row.environment,
        institution_id: row.institution_id,
        institution_name: row.institution_name,
        session_id: row.session_id,
        requested_accounts: json_strings(&row.requested_accounts),
        requested_scopes: json_strings(&row.requested_scopes),
        available_accounts: json_strings(&row.available_accounts),
        pkce_verifier: row.pkce_verifier,
        renew_only: row.renew_only,
        reconnect: row.reconnect,
        consent_expires_at: row.consent_expires_at,
        base: row.base,
        return_to: row.return_to,
        status: row.status,
        reason: row.reason,
        expires_at: row.expires_at,
        used_at: row.used_at,
        created_at: row.created_at,
    }
}

fn request_select() -> &'static str {
    "SELECT id, connection_id, org_id, branch_id, bot_id, owner_user_id, provider_slug, \
            environment, institution_id, institution_name, session_id, requested_accounts, \
            requested_scopes, available_accounts, pkce_verifier, renew_only, reconnect, \
            consent_expires_at, base, return_to, status, reason, expires_at, used_at, created_at \
     FROM banking_authorization_requests"
}

fn load_scoped(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    request_id: Uuid,
) -> Result<Option<BankingAuthorizationRequest>, IntegrationError> {
    let sql = format!(
        "{} WHERE id = $5 AND org_id = $1 AND branch_id = $2 AND bot_id = $3 \
         AND owner_user_id = $4 LIMIT 1",
        request_select()
    );
    let row: Option<RequestRow> = diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
        .bind::<diesel::sql_types::Uuid, _>(request_id)
        .get_result(conn)
        .optional()?;
    Ok(row.map(row_to_request))
}

pub fn insert_request(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    request: &NewBankingAuthorizationRequest<'_>,
) -> Result<Uuid, IntegrationError> {
    let id = Uuid::new_v4();
    let accounts = json!(request.requested_accounts);
    let scopes = json!(request.requested_scopes);
    diesel::sql_query(
        "INSERT INTO banking_authorization_requests \
         (id, connection_id, org_id, branch_id, bot_id, owner_user_id, provider_slug, \
          environment, institution_id, institution_name, session_id, requested_accounts, \
          requested_scopes, available_accounts, pkce_verifier, renew_only, reconnect, \
          consent_expires_at, base, return_to, status, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, '[]'::jsonb, \
                 $14, $15, $16, $17, $18, $19, 'pending', $20)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(request.connection_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
    .bind::<diesel::sql_types::Text, _>(request.provider_slug)
    .bind::<diesel::sql_types::Text, _>(request.environment)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(request.institution_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(request.institution_name)
    .bind::<diesel::sql_types::Text, _>(request.session_id)
    .bind::<diesel::sql_types::Jsonb, _>(&accounts)
    .bind::<diesel::sql_types::Jsonb, _>(&scopes)
    .bind::<diesel::sql_types::Text, _>(request.pkce_verifier)
    .bind::<diesel::sql_types::Bool, _>(request.renew_only)
    .bind::<diesel::sql_types::Bool, _>(request.reconnect)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(request.consent_expires_at)
    .bind::<diesel::sql_types::Text, _>(request.base)
    .bind::<diesel::sql_types::Text, _>(request.return_to)
    .bind::<diesel::sql_types::Timestamptz, _>(request.expires_at)
    .execute(conn)?;
    Ok(id)
}

pub fn get_request(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    request_id: Uuid,
) -> Result<Option<BankingAuthorizationRequest>, IntegrationError> {
    load_scoped(conn, scope, request_id)
}

pub fn latest_for_connection(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    connection_id: Uuid,
) -> Result<Option<BankingAuthorizationRequest>, IntegrationError> {
    let sql = format!(
        "{} WHERE connection_id = $5 AND org_id = $1 AND branch_id = $2 AND bot_id = $3 \
         AND owner_user_id = $4 ORDER BY created_at DESC LIMIT 1",
        request_select()
    );
    let row: Option<RequestRow> = diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
        .bind::<diesel::sql_types::Uuid, _>(connection_id)
        .get_result(conn)
        .optional()?;
    Ok(row.map(row_to_request))
}

/// Atomically consumes one pending request. A replay, expiry or binding
/// mismatch never leaves a state that can be consumed again.
pub fn consume_request(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    request_id: Uuid,
    now: DateTime<Utc>,
) -> Result<BankingAuthorizationRequest, IntegrationError> {
    let affected = diesel::sql_query(
        "UPDATE banking_authorization_requests \
         SET status = 'processing', used_at = $6, updated_at = NOW() \
         WHERE id = $5 AND org_id = $1 AND branch_id = $2 AND bot_id = $3 AND owner_user_id = $4 \
           AND status = 'pending' AND used_at IS NULL AND expires_at > $6",
    )
    .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
    .bind::<diesel::sql_types::Uuid, _>(request_id)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .execute(conn)?;
    if affected == 0 {
        let existing = load_scoped(conn, scope, request_id)?;
        return match existing {
            None => Err(IntegrationError::Validation(
                "authorization request is not bound to this workspace".to_string(),
            )),
            Some(row) if row.used_at.is_some() || row.status != "pending" => Err(
                IntegrationError::Validation("authorization state was already used".to_string()),
            ),
            Some(_) => Err(IntegrationError::Validation(
                "authorization state expired".to_string(),
            )),
        };
    }
    load_scoped(conn, scope, request_id)?
        .ok_or(IntegrationError::Validation("authorization request disappeared".to_string()))
}

pub fn finish_request(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    request_id: Uuid,
    status: &str,
    reason: Option<&str>,
) -> Result<(), IntegrationError> {
    diesel::sql_query(
        "UPDATE banking_authorization_requests \
         SET status = $6, reason = $7, updated_at = NOW() \
         WHERE id = $5 AND org_id = $1 AND branch_id = $2 AND bot_id = $3 AND owner_user_id = $4",
    )
    .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
    .bind::<diesel::sql_types::Uuid, _>(request_id)
    .bind::<diesel::sql_types::Text, _>(status)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(reason)
    .execute(conn)?;
    Ok(())
}

/// Public view of the latest authorization attempt: masked account labels and
/// state only, never PKCE material, session ids or account references.
pub fn public_request_view(request: &BankingAuthorizationRequest, now: i64) -> Value {
    let expired = request.expires_at.timestamp() <= now;
    let status = if request.status == "pending" && expired {
        "expired"
    } else {
        request.status.as_str()
    };
    let masked_accounts: Vec<String> = request
        .requested_accounts
        .iter()
        .map(|account| crate::banking_core::mask_account(account))
        .collect();
    json!({
        "id": request.id,
        "connection_id": request.connection_id,
        "provider": request.provider_slug,
        "environment": request.environment,
        "status": status,
        "reason": request.reason,
        "masked_accounts": masked_accounts,
        "granted_scopes": request.requested_scopes,
        "expires_at": request.expires_at.timestamp(),
        "created_at": request.created_at.timestamp(),
    })
}
