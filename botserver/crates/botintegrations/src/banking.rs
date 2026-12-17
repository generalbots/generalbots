//! Persistence and server-side enforcement for read-only banking consent
//! (#4386). Consent rows are tenant- and owner-scoped; provider credentials
//! remain exclusively in ConnectionVault.

use diesel::prelude::*;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::banking_core::{
    action_allowed_for_feed, consent_event_metadata, is_banking_provider, mask_account,
    BankingConsent, BankingError, ConsentStatus, WorkspaceBinding,
};
use crate::error::IntegrationError;
use crate::providers::{ERR_ACCOUNT_NOT_AUTHORIZED, ERR_CONSENT_INACTIVE};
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
    #[diesel(sql_type = diesel::sql_types::Bool)]
    provider_revocation_pending: bool,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    provider_item_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    provider_connector_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    provider_consent_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    pending_approval: bool,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    last_verified_statement_start: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    last_verified_statement_end: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    last_verified_statement_currency: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    last_verified_statement_at: Option<chrono::DateTime<chrono::Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    last_statement_outcome: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    last_statement_error: Option<String>,
}

/// Schema for `banking_consents` is owned by migration
/// `6.10.7-banking-consent`; request handlers never create tables at runtime.
pub fn ensure_schema(_conn: &mut PgConnection) -> Result<(), IntegrationError> {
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
        provider_revocation_pending: row.provider_revocation_pending,
        provider_item_id: row.provider_item_id,
        provider_connector_id: row.provider_connector_id,
        provider_consent_id: row.provider_consent_id,
        pending_approval: row.pending_approval,
        last_verified_statement_start: row.last_verified_statement_start,
        last_verified_statement_end: row.last_verified_statement_end,
        last_verified_statement_currency: row.last_verified_statement_currency,
        last_verified_statement_at: row.last_verified_statement_at.map(|value| value.timestamp()),
        last_statement_outcome: row.last_statement_outcome,
        last_statement_error: row.last_statement_error,
    }
}

fn consent_select() -> &'static str {
    "SELECT connection_id, org_id, branch_id, bot_id, owner_user_id, provider_slug, \
            environment, institution_id, institution_name, allowed_accounts, granted_scopes, \
            expires_at, consent_revision, status, revoked_at, provider_revocation_pending, \
            provider_item_id, provider_connector_id, provider_consent_id, pending_approval, \
            last_verified_statement_start, last_verified_statement_end, \
            last_verified_statement_currency, last_verified_statement_at, \
            last_statement_outcome, last_statement_error \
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
    let statement_verified_at = consent
        .last_verified_statement_at
        .and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0));
    diesel::sql_query(
        "INSERT INTO banking_consents \
         (id, connection_id, org_id, branch_id, bot_id, owner_user_id, provider_slug, \
          environment, institution_id, institution_name, allowed_accounts, granted_scopes, \
          expires_at, consent_revision, status, revoked_at, provider_revocation_pending, \
          provider_item_id, provider_connector_id, provider_consent_id, pending_approval, \
          last_verified_statement_start, last_verified_statement_end, \
          last_verified_statement_currency, last_verified_statement_at, \
          last_statement_outcome, last_statement_error) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, \
                 $17, $18, $19, $20, $21, $22, $23, $24, $25, $26, $27) \
         ON CONFLICT (connection_id) DO UPDATE SET \
          provider_slug = EXCLUDED.provider_slug, \
          environment = EXCLUDED.environment, institution_id = EXCLUDED.institution_id, \
          institution_name = EXCLUDED.institution_name, allowed_accounts = EXCLUDED.allowed_accounts, \
          granted_scopes = EXCLUDED.granted_scopes, expires_at = EXCLUDED.expires_at, \
          consent_revision = EXCLUDED.consent_revision, status = EXCLUDED.status, \
          revoked_at = EXCLUDED.revoked_at, \
          provider_revocation_pending = EXCLUDED.provider_revocation_pending, \
          provider_item_id = EXCLUDED.provider_item_id, \
          provider_connector_id = EXCLUDED.provider_connector_id, \
          provider_consent_id = EXCLUDED.provider_consent_id, \
          pending_approval = EXCLUDED.pending_approval, \
          last_verified_statement_start = EXCLUDED.last_verified_statement_start, \
          last_verified_statement_end = EXCLUDED.last_verified_statement_end, \
          last_verified_statement_currency = EXCLUDED.last_verified_statement_currency, \
          last_verified_statement_at = EXCLUDED.last_verified_statement_at, \
          last_statement_outcome = EXCLUDED.last_statement_outcome, \
          last_statement_error = EXCLUDED.last_statement_error, updated_at = NOW() \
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
    .bind::<diesel::sql_types::Bool, _>(consent.provider_revocation_pending)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
        consent.provider_item_id.as_deref(),
    )
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
        consent.provider_connector_id.as_deref(),
    )
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
        consent.provider_consent_id.as_deref(),
    )
    .bind::<diesel::sql_types::Bool, _>(consent.pending_approval)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
        consent.last_verified_statement_start.as_deref(),
    )
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
        consent.last_verified_statement_end.as_deref(),
    )
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
        consent.last_verified_statement_currency.as_deref(),
    )
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(
        statement_verified_at,
    )
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
        consent.last_statement_outcome.as_deref(),
    )
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
        consent.last_statement_error.as_deref(),
    )
    .execute(conn)?;
    Ok(())
}

/// Public consent metadata: never returns account references or token data.
pub fn public_consent_view(
    consent: &BankingConsent,
    now: i64,
) -> Value {
    let status = consent.effective_status(now);
    let masked_accounts: Vec<String> = consent
        .allowed_accounts
        .iter()
        .map(|account| mask_account(account))
        .collect();
    let masked_account = masked_accounts.first().cloned();
    let institution = consent
        .institution_name
        .clone()
        .or_else(|| consent.institution_id.clone());
    let next_action = match status {
        ConsentStatus::Active if consent.allowed_accounts.is_empty() => "select_accounts",
        ConsentStatus::Active => "sync",
        ConsentStatus::Pending => "authorize",
        ConsentStatus::Expired => "renew",
        ConsentStatus::Revoked => "reconnect",
    };
    json!({
        "connection_id": consent.connection_id,
        "provider": consent.provider_slug,
        "environment": consent.environment,
        "institution_id": consent.institution_id,
        "institution_name": consent.institution_name,
        "institution": institution,
        "masked_accounts": masked_accounts,
        "masked_account": masked_account,
        "account_count": consent.allowed_accounts.len(),
        "granted_scopes": consent.granted_scopes,
        "read_only": true,
        "expires_at": consent.expires_at,
        "consent_revision": consent.consent_revision,
        "status": status.as_str(),
        "consent_condition": status.as_str(),
        "next_action": next_action,
        "revoked_at": consent.revoked_at,
        "provider_revocation_pending": consent.provider_revocation_pending,
        "item_id": consent.provider_item_id,
        "connector_id": consent.provider_connector_id,
        "consent_id": consent.provider_consent_id,
        "pending_approval": consent.pending_approval,
        "last_verified_currency": consent.last_verified_statement_currency,
        "last_verified_statement_period": match (
            consent.last_verified_statement_start.as_deref(),
            consent.last_verified_statement_end.as_deref(),
        ) {
            (Some(start), Some(end)) => Some(format!("{start} – {end}")),
            (Some(start), None) => Some(start.to_string()),
            (None, Some(end)) => Some(end.to_string()),
            _ => None,
        },
        "last_verified_statement_start": consent.last_verified_statement_start,
        "last_verified_statement_end": consent.last_verified_statement_end,
        "last_verified_statement_at": consent.last_verified_statement_at,
        "last_statement_outcome": consent.last_statement_outcome,
        "last_statement_error": consent.last_statement_error,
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

/// Returns the currently active consent for a connection when one exists and
/// is neither expired nor revoked. Used by assistant handoffs and runtime
/// credential readers that do not carry an HTTP scope.
pub fn active_consent_for_connection(
    conn: &mut PgConnection,
    connection_id: Uuid,
    now: i64,
) -> Result<Option<BankingConsent>, IntegrationError> {
    let sql = format!("{} WHERE connection_id = $1 LIMIT 1", consent_select());
    let row: Option<ConsentRow> = diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(connection_id)
        .get_result(conn)
        .optional()?;
    Ok(row
        .map(row_to_consent)
        .filter(|consent| consent.is_active(now)))
}

fn account_reference_from_params(params: &Value) -> Vec<String> {
    let mut refs = Vec::new();
    if let Some(object) = params.as_object() {
        for key in [
            "account_id",
            "accountId",
            "account_ref",
            "accountRef",
            "account",
            "balance_id",
            "balanceId",
        ] {
            if let Some(value) = object.get(key).and_then(Value::as_str) {
                let trimmed = value.trim();
                if !trimmed.is_empty() {
                    refs.push(trimmed.to_string());
                }
            }
        }
        for key in ["account_ids", "accountIds", "accounts"] {
            if let Some(items) = object.get(key).and_then(Value::as_array) {
                for item in items {
                    if let Some(value) = item.as_str() {
                        let trimmed = value.trim();
                        if !trimmed.is_empty() {
                            refs.push(trimmed.to_string());
                        }
                    }
                }
            }
        }
    }
    refs
}

fn account_ref_of_object(object: &serde_json::Map<String, Value>) -> Option<&str> {
    for key in [
        "account_id",
        "accountId",
        "account_ref",
        "accountRef",
        "account",
        "source_account_id",
    ] {
        if let Some(value) = object.get(key).and_then(Value::as_str) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

fn value_authorized_for_consent(value: &Value, allowed: &[String]) -> bool {
    match value {
        Value::Object(object) => match account_ref_of_object(object) {
            Some(reference) => allowed.iter().any(|account| account == reference),
            None => object
                .get("id")
                .and_then(Value::as_str)
                .map(|id| allowed.iter().any(|account| account == id))
                .unwrap_or(true),
        },
        _ => true,
    }
}

fn filter_account_items(value: &mut Value, allowed: &[String]) {
    match value {
        Value::Array(items) => {
            items.retain(|item| value_authorized_for_consent(item, allowed));
            for item in items.iter_mut() {
                filter_account_items(item, allowed);
            }
        }
        Value::Object(object) => {
            for key in ["accounts", "transactions", "items", "results", "balances"] {
                if let Some(Value::Array(items)) = object.get_mut(key) {
                    items.retain(|item| value_authorized_for_consent(item, allowed));
                    for item in items.iter_mut() {
                        filter_account_items(item, allowed);
                    }
                }
            }
            for (key, item) in object.iter_mut() {
                if matches!(
                    key.as_str(),
                    "accounts" | "transactions" | "items" | "results" | "balances"
                ) {
                    continue;
                }
                filter_account_items(item, allowed);
            }
        }
        _ => {}
    }
}

fn mask_account_fields(value: &mut Value) {
    match value {
        Value::Array(items) => {
            for item in items {
                mask_account_fields(item);
            }
        }
        Value::Object(object) => {
            for (key, item) in object.iter_mut() {
                let lower = key.to_ascii_lowercase();
                if matches!(
                    lower.as_str(),
                    "account_number"
                        | "accountnumber"
                        | "iban"
                        | "routing_number"
                        | "routingnumber"
                        | "full_account_number"
                ) {
                    if let Some(raw) = item.as_str() {
                        *item = Value::String(mask_account(raw));
                    }
                } else {
                    mask_account_fields(item);
                }
            }
        }
        _ => {}
    }
}

/// Filters a provider outcome down to accounts in the active consent and
/// masks raw account-number fields before the result reaches chat or the UI.
pub fn filter_provider_outcome(outcome: &mut Value, consent: &BankingConsent) {
    filter_account_items(outcome, &consent.allowed_accounts);
    mask_account_fields(outcome);
}

/// Reads the per-connection statement capability flag from the stored JSON
/// configuration. Boolean, numeric and string values are accepted; a missing
/// or blank value leaves the capability enabled for existing connections.
fn connection_statement_flag(configuration: &Value) -> Option<String> {
    let value = configuration.get(
        crate::banking_capability::WISE_STATEMENT_CAPABILITY_CONFIG_KEY,
    )?;
    match value {
        Value::Bool(flag) => Some(if *flag { "true" } else { "false" }.to_string()),
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// Effective statement capability for a connection configuration, combining
/// the operator kill-switch with the per-connection flag.
pub fn statement_capability_for_configuration(
    provider_slug: &str,
    configuration: &Value,
) -> crate::banking_capability::StatementCapability {
    let provider_flag = std::env::var(
        crate::banking_capability::WISE_STATEMENT_CAPABILITY_ENV,
    )
    .ok();
    let connection_flag = connection_statement_flag(configuration);
    crate::banking_capability::effective_statement_capability(
        provider_slug,
        provider_flag.as_deref(),
        connection_flag.as_deref(),
    )
}

/// Whether statement reads/imports are currently enabled for this connection.
pub fn statement_capability_enabled_for_row(row: &ConnectionRow) -> bool {
    statement_capability_for_configuration(&row.provider_slug, &row.configuration).is_enabled()
}

/// Server-side guard invoked before provider dispatch. Banking feed actions
/// are read-only and require an active, non-expired, non-revoked consent for
/// this exact workspace and owner. Account parameters must be in the
/// authorized account set.
pub fn authorize_provider_action(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    row: &ConnectionRow,
    action: &str,
    params: &Value,
) -> Result<Option<BankingConsent>, String> {
    let banking = is_banking_provider(&row.provider_slug);
    let feed_flag = row
        .configuration
        .get("banking_feed")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let consent = if banking || feed_flag {
        load_consent(conn, scope, row.id)
            .map_err(|_| crate::providers::ERR_STORAGE_UNAVAILABLE.to_string())?
    } else {
        None
    };
    if !banking && !feed_flag {
        return Ok(None);
    }
    if row.provider_slug.eq_ignore_ascii_case("wise")
        && consent.is_none()
        && !feed_flag
    {
        // Legacy Wise connections keep their existing transfer permission; the
        // new statement feed is opt-in and one-way read-only.
        return Ok(None);
    }
    action_allowed_for_feed(&row.provider_slug, action, true).map_err(|_| {
        crate::providers::ERR_ACTION_NOT_READ_ONLY.to_string()
    })?;
    let statement_capability =
        statement_capability_for_configuration(&row.provider_slug, &row.configuration);
    if !crate::banking_capability::capability_allows_action(statement_capability, action) {
        return Err(crate::banking_capability::ERR_STATEMENT_CAPABILITY_DISABLED.to_string());
    }
    let binding = binding_from_scope(scope);
    let now = chrono::Utc::now().timestamp();
    let consent = consent.ok_or_else(|| ERR_CONSENT_INACTIVE.to_string())?;
    let is_statement_action = action.to_ascii_lowercase().contains("statement");
    if let Err(error) = consent.authorize_use(&binding, now) {
        if is_statement_action {
            return Err(match error {
                BankingError::ConsentExpired => {
                    crate::wise_statements::ERR_STATEMENT_REAUTHORIZATION_REQUIRED.to_string()
                }
                _ => ERR_CONSENT_INACTIVE.to_string(),
            });
        }
        return Err(ERR_CONSENT_INACTIVE.to_string());
    }
    if is_statement_action {
        consent
            .authorize_statements(&binding, now)
            .map_err(|error| match error {
                BankingError::ConsentExpired => {
                    crate::wise_statements::ERR_STATEMENT_REAUTHORIZATION_REQUIRED.to_string()
                }
                BankingError::StatementPermissionRequired
                | BankingError::MissingRequiredScope(_) => {
                    crate::wise_statements::ERR_STATEMENT_PERMISSION_MISSING.to_string()
                }
                _ => ERR_CONSENT_INACTIVE.to_string(),
            })?;
    }
    for reference in account_reference_from_params(params) {
        if consent
            .authorize_account(&binding, &reference, now)
            .is_err()
        {
            return Err(ERR_ACCOUNT_NOT_AUTHORIZED.to_string());
        }
    }
    Ok(Some(consent))
}
