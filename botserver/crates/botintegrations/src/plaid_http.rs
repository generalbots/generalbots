//! Shared Plaid HTTP helpers: credential merge, selection JSON and scoped
//! connection loading (#4391).

use diesel::prelude::*;
use diesel::OptionalExtension;
use serde_json::{json, Value};

use crate::banking::{ensure_schema, load_consent, public_consent_view};
use crate::error::IntegrationError;
use crate::providers::plaid::{
    PlaidCredentials, PlaidSelectionReport, READ_ONLY_SCOPES,
};
use crate::repository;
use crate::scope::ConnectionScope;
use crate::state::IntegrationState;

pub(crate) fn merge_credentials(secret: Value, configuration: &Value) -> Value {
    let mut object = match secret {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    };
    for key in [
        "client_id",
        "environment",
        "country",
        "institution_country",
        "institution_id",
        "institution_name",
    ] {
        if object.get(key).and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()).is_some() {
            continue;
        }
        if let Some(value) = configuration.get(key) {
            if value.as_str().map(str::trim).filter(|text| !text.is_empty()).is_some() {
                object.insert(key.to_string(), value.clone());
            }
        }
    }
    Value::Object(object)
}
pub(crate) fn selection_json(report: &PlaidSelectionReport) -> Value {
    json!({
        "institution": {
            "institution_id": report.institution.institution_id,
            "institution_name": report.institution.institution_name,
            "country": report.institution.country,
            "currency": report.institution.currency,
            "products": report.institution.products,
            "transactions_product": report.institution.transactions_product,
            "business_accounts_supported": report.institution.business_accounts_supported,
            "eligible": report.institution.eligible,
            "reason_code": report.institution.reason_code,
            "limitation": report.institution.limitation,
        },
        "accounts": report.accounts.iter().map(|account| json!({
            "account_id": account.account_id,
            "institution_id": account.institution_id,
            "institution_name": account.institution_name,
            "country": account.country,
            "currency": account.currency,
            "masked_account": account.masked_account,
            "account_type": account.account_type,
            "eligible": account.eligible,
            "reason_code": account.reason_code,
            "limitation": account.limitation,
        })).collect::<Vec<_>>(),
        "eligible_accounts": report.eligible_accounts.iter().map(|account| json!({
            "account_id": account.provider_account_id,
            "masked_account": account.masked_account,
            "currency": account.currency,
            "country": account.country,
            "account_type": account.account_type,
        })).collect::<Vec<_>>(),
        "missing_permission": report.missing_permission,
        "ready": report.ready,
        "actionable_reason": report.actionable_reason,
        "read_only_scopes": READ_ONLY_SCOPES,
    })
}
pub(crate) async fn load_plaid_row(
    state: &IntegrationState,
    scope: &ConnectionScope,
    connection_id: uuid::Uuid,
) -> Result<crate::rows::ConnectionRow, IntegrationError> {
    let mut conn = state.pool.get()?;
    ensure_schema(&mut conn)?;
    let row = repository::get(&mut conn, scope, connection_id)?.ok_or(IntegrationError::NotFound)?;
    if !row.provider_slug.eq_ignore_ascii_case("plaid") {
        return Err(IntegrationError::Validation(
            "this endpoint is only available for the Plaid provider".to_string(),
        ));
    }
    Ok(row)
}
pub(crate) async fn load_plaid_credentials(
    state: &IntegrationState,
    row: &crate::rows::ConnectionRow,
) -> Result<PlaidCredentials, IntegrationError> {
    let secret = state.vault.load_strict(&row.vault_path).await?;
    let merged = merge_credentials(secret, &row.configuration);
    PlaidCredentials::parse(&merged).map_err(IntegrationError::Validation)
}

pub(crate) fn load_plaid_merge_credentials(secret: Value, configuration: &Value) -> Value {
    merge_credentials(secret, configuration)
}

pub(crate) async fn load_plaid_credentials_at(
    state: &IntegrationState,
    vault_path: &str,
    configuration: &Value,
) -> Result<PlaidCredentials, IntegrationError> {
    let secret = state.vault.load_strict(vault_path).await?;
    let merged = merge_credentials(secret, configuration);
    PlaidCredentials::parse(&merged).map_err(IntegrationError::Validation)
}

#[derive(Debug, Clone, diesel::QueryableByName)]
pub(crate) struct PlaidConnectionLookup {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: uuid::Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub org_id: uuid::Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub branch_id: uuid::Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub bot_id: uuid::Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub owner_user_id: uuid::Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub vault_path: String,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    pub configuration: Value,
}

/// Load a Plaid connection by provider item id for webhook routing. The
/// caller has not trusted the webhook payload yet; only the item id is used
/// to find candidate credentials before signature verification.
pub(crate) async fn load_plaid_connection_for_item(
    state: &IntegrationState,
    item_id: &str,
) -> Result<Option<PlaidConnectionLookup>, IntegrationError> {
    let mut conn = state.pool.get()?;
    ensure_schema(&mut conn)?;
    let row = diesel::sql_query(
        "SELECT id, org_id, branch_id, bot_id, owner_user_id, vault_path, configuration \
         FROM integration_connections \
         WHERE LOWER(provider_slug) = 'plaid' \
           AND (configuration->>'plaid_item_id' = $1 OR provider_account_id = $1) \
         ORDER BY updated_at DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>(item_id)
    .get_result::<PlaidConnectionLookup>(&mut conn)
    .optional()?;
    Ok(row)
}

/// Build the connection detail view for a Plaid connection with masked
/// accounts, actionable reason and last verified sync metadata.
pub(crate) async fn plaid_connection_view(
    state: &IntegrationState,
    scope: &ConnectionScope,
    connection_id: uuid::Uuid,
) -> Result<Option<Value>, IntegrationError> {
    let mut conn = state.pool.get()?;
    ensure_schema(&mut conn)?;
    let Some(row) = repository::get(&mut conn, scope, connection_id)? else {
        return Ok(None);
    };
    let now = chrono::Utc::now().timestamp();
    let consent = load_consent(&mut conn, scope, connection_id)?;
    let allowed = consent
        .as_ref()
        .map(|value| value.allowed_accounts.clone())
        .unwrap_or_default();
    Ok(Some(json!({
        "id": connection_id,
        "provider_slug": row.provider_slug,
        "status": row.status,
        "configuration": row.configuration,
        "consent": consent
            .as_ref()
            .map(|value| public_consent_view(value, now))
            .unwrap_or(Value::Null),
        "allowed_accounts": allowed
            .iter()
            .map(|id| crate::banking_core::mask_account(id))
            .collect::<Vec<_>>(),
    })))
}

/// Best-effort provider removal for a Plaid Item during revoke/disconnect.
/// Returns true when `/item/remove` succeeded or the connection has no Item.
pub(crate) async fn revoke_plaid_item(
    state: &IntegrationState,
    vault_path: &str,
    configuration: &Value,
    connection_id: uuid::Uuid,
) -> bool {
    match load_plaid_credentials_at(state, vault_path, configuration).await {
        Ok(credentials) => match crate::providers::plaid::remove_item(&credentials).await {
            Ok(_) => true,
            Err(error) => {
                log::warn!("Plaid /item/remove failed for {connection_id}: {error}");
                false
            }
        },
        Err(error) => {
            log::warn!("Plaid credential load failed for {connection_id}: {error:?}");
            false
        }
    }
}
