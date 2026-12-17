//! Pluggy Open Finance pilot HTTP handlers (#4388).
//!
//! Connection-scoped discovery, provider-managed consent checks, account
//! selection and cursor-based import into the shared durable bank-feed
//! importer. Every handler re-checks the explicit pilot allowlist and the
//! connection's active consent; secrets stay in ConnectionVault and no raw
//! provider payload or account number leaves the server.

use std::sync::Arc;

use axum::extract::{Json, Path, Query, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::banking::{
    binding_from_scope, ensure_schema, event_metadata, load_consent, public_consent_view,
    save_consent,
};
use crate::banking_core::{is_banking_provider, BankingConsent, ConsentStatus};
use crate::banking_pluggy::{
    apply_item_state, consent_state_from_item, discover_accounts, discover_institutions,
    filter_authorized_accounts, normalize_environment, pilot_enabled_for, support_matrix,
    validate_pluggy_identifiers, PLUGGY_PROVIDER, PLUGGY_READ_SCOPES,
};
use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::providers::pluggy::{PluggyClient, PluggyCreds};
use crate::repository;
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::{resolve_scope, ConnectionScope};
use crate::state::IntegrationState;

#[derive(Debug, Default, Deserialize)]
pub struct PluggyQuery {
    #[serde(default)]
    pub environment: Option<String>,
    #[serde(default)]
    pub item_id: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct PluggyPendingRequest {
    #[serde(default)]
    pub item_id: Option<String>,
    #[serde(default)]
    pub connector_id: Option<String>,
    #[serde(default)]
    pub consent_id: Option<String>,
    #[serde(default)]
    pub environment: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct PluggyActivateRequest {
    #[serde(default)]
    pub item_id: Option<String>,
    #[serde(default)]
    pub connector_id: Option<String>,
    #[serde(default)]
    pub consent_id: Option<String>,
    #[serde(default)]
    pub institution_id: Option<String>,
    #[serde(default)]
    pub institution_name: Option<String>,
    #[serde(default)]
    pub accounts: Vec<String>,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct PluggySyncRequest {
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub page_size: Option<usize>,
}

pub(crate) fn configured_environment(
    row: &crate::rows::ConnectionRow,
    override_environment: Option<&str>,
) -> Result<String, IntegrationError> {
    let raw = override_environment
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            row.configuration
                .get("environment")
                .and_then(Value::as_str)
        });
    normalize_environment(raw).map_err(IntegrationError::Validation)
}

pub(crate) fn provider_error(detail: String) -> IntegrationError {
    if let Some(stripped) = detail.strip_prefix("invalid_request:") {
        return IntegrationError::Validation(stripped.trim().to_string());
    }
    log::warn!("Pluggy provider request failed: {detail}");
    IntegrationError::ProviderUnavailable
}

pub(crate) async fn load_pluggy_client(
    state: &IntegrationState,
    row: &crate::rows::ConnectionRow,
) -> Result<PluggyClient, IntegrationError> {
    let credentials = state.vault.load_strict(&row.vault_path).await?;
    let creds = PluggyCreds::parse(&credentials).map_err(IntegrationError::Validation)?;
    Ok(PluggyClient::new(creds))
}

pub(crate) async fn load_pluggy_connection(
    state: &IntegrationState,
    user: &AuthenticatedUser,
    bot_id: &str,
    connection_id: &str,
) -> Result<(ConnectionScope, crate::rows::ConnectionRow), IntegrationError> {
    let bot_uuid = parse_bot_id(bot_id)?;
    let connection_uuid = parse_connection_id(connection_id)?;
    let scope = resolve_scope(&state.pool, user, bot_uuid)?;
    let mut conn = state.pool.get()?;
    ensure_schema(&mut conn)?;
    let row = repository::get(&mut conn, &scope, connection_uuid)?
        .ok_or(IntegrationError::NotFound)?;
    if !row.provider_slug.eq_ignore_ascii_case(PLUGGY_PROVIDER)
        || !is_banking_provider(&row.provider_slug)
    {
        return Err(IntegrationError::Validation(
            "Pluggy pilot endpoints require a Pluggy connection".to_string(),
        ));
    }
    Ok((scope, row))
}

pub(crate) fn require_pilot(scope: &ConnectionScope) -> Result<(), IntegrationError> {
    let binding = binding_from_scope(scope);
    if pilot_enabled_for(&binding) {
        Ok(())
    } else {
        Err(IntegrationError::PilotDisabled)
    }
}

pub(crate) fn parse_expiry(raw: Option<&str>) -> Result<Option<i64>, IntegrationError> {
    let Some(value) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|parsed| Some(parsed.timestamp()))
        .map_err(|_| {
            IntegrationError::Validation("expires_at must be an RFC 3339 timestamp".to_string())
        })
}

/// GET .../banking/pluggy/matrix — sanitized support matrix for this
/// connection's environment (available even when the pilot allowlist denies).
pub async fn matrix(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Query(query): Query<PluggyQuery>,
) -> Result<Json<Value>, IntegrationError> {
    let (scope, row) =
        load_pluggy_connection(&state, &user, &bot_id, &connection_id).await?;
    let environment = configured_environment(&row, query.environment.as_deref())?;
    let entries = support_matrix(&environment).map_err(IntegrationError::Validation)?;
    let binding = binding_from_scope(&scope);
    Ok(Json(json!({
        "provider": PLUGGY_PROVIDER,
        "environment": environment,
        "pilot_enabled": pilot_enabled_for(&binding),
        "production_pending": environment == "production",
        "matrix": entries,
        "read_scopes": PLUGGY_READ_SCOPES,
    })))
}

/// GET .../banking/pluggy/institutions — discover eligible Brazilian business
/// institutions through the provider; unsupported institutions stay disabled.
pub async fn institutions(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Query(query): Query<PluggyQuery>,
) -> Result<Json<Value>, IntegrationError> {
    let (scope, row) =
        load_pluggy_connection(&state, &user, &bot_id, &connection_id).await?;
    require_pilot(&scope)?;
    let environment = configured_environment(&row, query.environment.as_deref())?;
    let client = load_pluggy_client(&state, &row).await?;
    let raw = client
        .list_institutions()
        .await
        .map_err(provider_error)?;
    let institutions = discover_institutions(&raw, &environment)
        .map_err(IntegrationError::Validation)?;
    Ok(Json(json!({
        "provider": PLUGGY_PROVIDER,
        "environment": environment,
        "institutions": institutions,
        "matrix": support_matrix(&environment).map_err(IntegrationError::Validation)?,
    })))
}

/// GET .../banking/pluggy/accounts?item_id=... — return only eligible accounts
/// for the item; after account selection only the selected account is returned.
pub async fn accounts(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Query(query): Query<PluggyQuery>,
) -> Result<Json<Value>, IntegrationError> {
    let (scope, row) =
        load_pluggy_connection(&state, &user, &bot_id, &connection_id).await?;
    require_pilot(&scope)?;
    let item_id = query
        .item_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| IntegrationError::Validation("item_id is required".to_string()))?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let environment = configured_environment(&row, query.environment.as_deref())?;
    let consent = {
        let mut conn = state.pool.get()?;
        load_consent(&mut conn, &scope, connection_uuid)?
    };
    if let Some(existing) = consent.as_ref() {
        if existing
            .provider_item_id
            .as_deref()
            .is_some_and(|stored| stored != item_id)
        {
            return Err(IntegrationError::Validation(
                "item_id does not match this connection's consent".to_string(),
            ));
        }
    }
    let client = load_pluggy_client(&state, &row).await?;
    let raw = client
        .list_accounts(Some(item_id))
        .await
        .map_err(provider_error)?;
    let accounts = discover_accounts(&raw, consent.as_ref().and_then(|c| c.institution_id.as_deref()), consent.as_ref());
    let accounts = filter_authorized_accounts(accounts, consent.as_ref());
    let now = chrono::Utc::now().timestamp();
    let connected = consent
        .as_ref()
        .map(|c| c.authorize_use(&binding_from_scope(&scope), now).is_ok())
        .unwrap_or(false)
        && accounts.iter().any(|account| account.selected && account.eligible);
    Ok(Json(json!({
        "provider": PLUGGY_PROVIDER,
        "environment": environment,
        "item_id": item_id,
        "connected": connected,
        "accounts": accounts,
    })))
}

pub(crate) async fn upsert_pluggy_consent(
    state: &IntegrationState,
    scope: &ConnectionScope,
    connection_id: Uuid,
    environment: &str,
    item_id: &str,
    connector_id: &str,
    consent_id: Option<&str>,
    institution_id: Option<&str>,
    institution_name: Option<&str>,
    state_view: &crate::banking_pluggy::PluggyItemState,
    now: i64,
) -> Result<(BankingConsent, bool), IntegrationError> {
    let mut conn = state.pool.get()?;
    ensure_schema(&mut conn)?;
    let existing = load_consent(&mut conn, scope, connection_id)?;
    if let Some(current) = existing.as_ref() {
        if current.status == ConsentStatus::Active
            && current
                .provider_item_id
                .as_deref()
                .is_some_and(|stored| stored != item_id)
        {
            return Err(IntegrationError::Validation(
                "an active consent already exists for another item".to_string(),
            ));
        }
    }
    let mut consent = match existing {
        Some(current) => current,
        None => BankingConsent::new_pending(
            &connection_id.to_string(),
            binding_from_scope(scope),
            PLUGGY_PROVIDER,
            environment,
            now,
        ),
    };
    consent.provider_item_id = Some(item_id.to_string());
    consent.provider_connector_id = Some(connector_id.to_string());
    if consent_id.is_some() {
        consent.provider_consent_id = consent_id.map(str::to_string);
    }
    if let Some(slug) = institution_id {
        consent.institution_id = Some(slug.to_string());
    }
    if let Some(name) = institution_name {
        consent.institution_name = Some(name.to_string());
    }
    consent.environment = environment.to_string();
    apply_item_state(&mut consent, state_view, now);
    consent.pending_approval = state_view.pending_approval;
    save_consent(&mut conn, scope, &consent)?;
    let connected = consent.authorize_use(&binding_from_scope(scope), now).is_ok()
        && !consent.allowed_accounts.is_empty();
    Ok((consent, connected))
}

/// POST .../banking/pluggy/pending — check the provider-managed authorization
/// and store pending/approval/expiry state without ever marking it connected.
pub async fn pending(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Json(request): Json<PluggyPendingRequest>,
) -> Result<Json<Value>, IntegrationError> {
    let (scope, row) =
        load_pluggy_connection(&state, &user, &bot_id, &connection_id).await?;
    require_pilot(&scope)?;
    let (item_id, connector_id, consent_ref) = validate_pluggy_identifiers(
        request.item_id.as_deref(),
        request.connector_id.as_deref(),
        request.consent_id.as_deref(),
    )
    .map_err(IntegrationError::Validation)?;
    let environment = configured_environment(&row, request.environment.as_deref())?;
    let client = load_pluggy_client(&state, &row).await?;
    let raw_institutions = client
        .list_institutions()
        .await
        .map_err(provider_error)?;
    let discovered = discover_institutions(&raw_institutions, &environment)
        .map_err(IntegrationError::Validation)?;
    let Some(institution) = discovered.iter().find(|candidate| {
        candidate.enabled && candidate.connector_id.as_deref() == Some(connector_id.as_str())
    }) else {
        return Err(IntegrationError::Validation(
            "institution connector is not enabled for this pilot and environment".to_string(),
        ));
    };
    let item = client.get_item(&item_id).await.map_err(|error| {
        if error == "pluggy_not_found" || error == "pluggy_unauthorized" {
            IntegrationError::Validation("Pluggy item could not be verified".to_string())
        } else {
            provider_error(error)
        }
    })?;
    let now = chrono::Utc::now().timestamp();
    let state_view = consent_state_from_item(&item, now);
    let connection_uuid = parse_connection_id(&connection_id)?;
    let (consent, connected) = upsert_pluggy_consent(
        &state,
        &scope,
        connection_uuid,
        &environment,
        &item_id,
        &connector_id,
        consent_ref.as_deref(),
        Some(&institution.slug),
        Some(&institution.name),
        &state_view,
        now,
    )
    .await?;
    let mut view = public_consent_view(&consent, now);
    if let Some(object) = view.as_object_mut() {
        object.insert(
            "limitation".to_string(),
            state_view
                .limitation
                .map(|value| Value::String(value.to_string()))
                .unwrap_or(Value::Null),
        );
        object.insert("connected".to_string(), Value::Bool(connected));
    }
    if let Ok(mut conn) = state.pool.get() {
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "banking.pluggy_authorization",
            if state_view.status == ConsentStatus::Active {
                "ok"
            } else {
                "pending"
            },
            "medium",
            &event_metadata(&consent, state_view.limitation.unwrap_or("status checked")),
        );
    }
    Ok(Json(json!({
        "provider": PLUGGY_PROVIDER,
        "environment": environment,
        "item_id": item_id,
        "consent": view,
        "connected": connected,
        "limitation": state_view.limitation,
        "pending_approval": state_view.pending_approval,
    })))
}
