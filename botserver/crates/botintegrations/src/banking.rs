//! Persistence and server-side enforcement for read-only banking consent
//! (#4386). Consent rows are tenant- and owner-scoped; provider credentials
//! remain exclusively in ConnectionVault.

use axum::http::StatusCode;
use diesel::prelude::*;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::banking_core::{
    action_allowed_for_feed, consent_event_metadata, is_banking_provider, mask_account,
    BankingConsent, BankingError, ConsentStatus, WorkspaceBinding,
};
use crate::error::IntegrationError;
use crate::providers::ERR_CONSENT_INACTIVE;
use crate::rows::ConnectionRow;
use crate::scope::ConnectionScope;

#[derive(diesel::QueryableByName)]
struct ConsentRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    connection_id: Uuid,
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
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    allowed_accounts: Value,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    granted_scopes: Value,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    expires_at: Option<chrono::DateTime<chrono::Utc>>,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    consent_revision: i64,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    revoked_at: Option<chrono::DateTime<chrono::Utc>>,
}

pub fn ensure_schema(conn: &mut PgConnection) -> Result<(), (StatusCode, String)> {
    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS banking_consents (
            id UUID PRIMARY KEY,
            connection_id UUID NOT NULL UNIQUE,
            org_id UUID NOT NULL,
            branch_id UUID NOT NULL,
            bot_id UUID NOT NULL,
            owner_user_id UUID NOT NULL,
            provider_slug TEXT NOT NULL,
            environment TEXT NOT NULL DEFAULT 'sandbox',
            institution_id TEXT,
            institution_name TEXT,
            allowed_accounts JSONB NOT NULL DEFAULT '[]'::jsonb,
            granted_scopes JSONB NOT NULL DEFAULT '[]'::jsonb,
            expires_at TIMESTAMPTZ,
            consent_revision BIGINT NOT NULL DEFAULT 0,
            status TEXT NOT NULL DEFAULT 'pending',
            revoked_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(conn)
    .map_err(crate::db::map_diesel_err)?;
    Ok(())
}

pub fn binding_from_scope(scope: &ConnectionScope) -> WorkspaceBinding {
    WorkspaceBinding {
        org_id: scope.org_id.to_string(),
        branch_id: scope.branch_id.to_string(),
        bot_id: scope.bot_id.to_string(),
        owner_user_id: scope.owner_user_id().to_string(),
    }
}

fn status_from_str(value: &str) -> ConsentStatus {
    match value {
        "active" => ConsentStatus::Active,
        "revoked" => ConsentStatus::Revoked,
        "expired" => ConsentStatus::Expired,
        _ => ConsentStatus::Pending,
    }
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

fn row_to_consent(row: ConsentRow) -> BankingConsent {
    BankingConsent {
        connection_id: row.connection_id.to_string(),
        binding: WorkspaceBinding {
            org_id: row.org_id.to_string(),
            branch_id: row.branch_id.to_string(),
            bot_id: row.bot_id.to_string(),
            owner_user_id: row.owner_user_id.to_string(),
        },
        provider_slug: row.provider_slug,
        environment: row.environment,
        institution_id: row.institution_id,
        institution_name: row.institution_name,
        allowed_accounts: json_strings(&row.allowed_accounts),
        granted_scopes: json_strings(&row.granted_scopes),
        expires_at: row.expires_at.map(|value| value.timestamp()),
        consent_revision: u64::try_from(row.consent_revision).unwrap_or(0),
        status: status_from_str(&row.status),
        revoked_at: row.revoked_at.map(|value| value.timestamp()),
    }
}

fn consent_select() -> &'static str {
    "SELECT connection_id, org_id, branch_id, bot_id, owner_user_id, provider_slug, \
            environment, institution_id, institution_name, allowed_accounts, granted_scopes, \
            expires_at, consent_revision, status, revoked_at \
     FROM banking_consents"
}

pub fn load_consent(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    connection_id: Uuid,
) -> Result<Option<BankingConsent>, IntegrationError> {
    let sql = format!(
        "{} WHERE connection_id = $5 AND org_id = $1 AND branch_id = $2 AND bot_id = $3 \
         AND owner_user_id = $4 LIMIT 1",
        consent_select()
    );
    let row: Option<ConsentRow> = diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
        .bind::<diesel::sql_types::Uuid, _>(connection_id)
        .get_result(conn)
        .optional()?;
    Ok(row.map(row_to_consent))
}

pub fn save_consent(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    consent: &BankingConsent,
) -> Result<(), IntegrationError> {
    let connection_id = Uuid::parse_str(&consent.connection_id)
        .map_err(|_| IntegrationError::Validation("invalid connection id".to_string()))?;
    let accounts = json!(consent.allowed_accounts);
    let scopes = json!(consent.granted_scopes);
    let expires_at = consent
        .expires_at
        .and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0));
    let revoked_at = consent
        .revoked_at
        .and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0));
    diesel::sql_query(
        "INSERT INTO banking_consents \
         (id, connection_id, org_id, branch_id, bot_id, owner_user_id, provider_slug, \
          environment, institution_id, institution_name, allowed_accounts, granted_scopes, \
          expires_at, consent_revision, status, revoked_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16) \
         ON CONFLICT (connection_id) DO UPDATE SET \
          environment = EXCLUDED.environment, institution_id = EXCLUDED.institution_id, \
          institution_name = EXCLUDED.institution_name, allowed_accounts = EXCLUDED.allowed_accounts, \
          granted_scopes = EXCLUDED.granted_scopes, expires_at = EXCLUDED.expires_at, \
          consent_revision = EXCLUDED.consent_revision, status = EXCLUDED.status, \
          revoked_at = EXCLUDED.revoked_at, updated_at = NOW() \
         WHERE banking_consents.org_id = EXCLUDED.org_id \
           AND banking_consents.branch_id = EXCLUDED.branch_id \
           AND banking_consents.bot_id = EXCLUDED.bot_id \
           AND banking_consents.owner_user_id = EXCLUDED.owner_user_id",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(connection_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
    .bind::<diesel::sql_types::Text, _>(&consent.provider_slug)
    .bind::<diesel::sql_types::Text, _>(&consent.environment)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(consent.institution_id.as_deref())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(consent.institution_name.as_deref())
    .bind::<diesel::sql_types::Jsonb, _>(&accounts)
    .bind::<diesel::sql_types::Jsonb, _>(&scopes)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(expires_at)
    .bind::<diesel::sql_types::BigInt, _>(i64::try_from(consent.consent_revision).unwrap_or(i64::MAX))
    .bind::<diesel::sql_types::Text, _>(consent.status.as_str())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(revoked_at)
    .execute(conn)?;
    Ok(())
}

/// Public consent metadata: never returns account references or token data.
pub fn public_consent_view(
    consent: &BankingConsent,
    now: i64,
) -> Value {
    let status = consent.effective_status(now);
    json!({
        "connection_id": consent.connection_id,
        "provider": consent.provider_slug,
        "environment": consent.environment,
        "institution_id": consent.institution_id,
        "institution_name": consent.institution_name,
        "masked_accounts": consent.allowed_accounts.iter().map(|account| mask_account(account)).collect::<Vec<_>>(),
        "account_count": consent.allowed_accounts.len(),
        "granted_scopes": consent.granted_scopes,
        "read_only": true,
        "expires_at": consent.expires_at,
        "consent_revision": consent.consent_revision,
        "status": status.as_str(),
        "revoked_at": consent.revoked_at,
    })
}

pub fn public_consent_for_connection(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    connection_id: Uuid,
    now: i64,
) -> Result<Option<Value>, IntegrationError> {
    Ok(load_consent(conn, scope, connection_id)?.map(|consent| public_consent_view(&consent, now)))
}

pub fn event_metadata(consent: &BankingConsent, reason: &str) -> Value {
    let mut map = serde_json::Map::new();
    for (key, value) in consent_event_metadata(consent, reason) {
        map.insert(key.to_string(), Value::String(value));
    }
    Value::Object(map)
}

/// Server-side guard invoked before provider dispatch. Banking feed actions
/// are read-only and require an active, non-expired, non-revoked consent for
/// this exact workspace and owner.
pub fn authorize_provider_action(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    row: &ConnectionRow,
    action: &str,
) -> Result<(), String> {
    if !is_banking_provider(&row.provider_slug) {
        return Ok(());
    }
    let consent = load_consent(conn, scope, row.id).map_err(|_| {
        crate::providers::ERR_STORAGE_UNAVAILABLE.to_string()
    })?;
    let feed_configured = consent.is_some()
        || row
            .configuration
            .get("banking_feed")
            .and_then(Value::as_bool)
            .unwrap_or(false);
    if !feed_configured && row.provider_slug == "wise" {
        // Legacy Wise connections keep their existing transfer permission;
        // the new statement feed is opt-in and one-way read-only.
        return Ok(());
    }
    action_allowed_for_feed(&row.provider_slug, action, feed_configured)
        .map_err(|BankingError::ActionNotReadOnly(_)| crate::providers::ERR_ACTION_NOT_READ_ONLY.to_string())?;
    if row.provider_slug == "wise" && !feed_configured {
        return Ok(());
    }
    let binding = binding_from_scope(scope);
    let now = chrono::Utc::now().timestamp();
    match consent {
        Some(consent) => consent
            .authorize_use(&binding, now)
            .map_err(|_| ERR_CONSENT_INACTIVE.to_string()),
        None => Err(ERR_CONSENT_INACTIVE.to_string()),
    }
}
