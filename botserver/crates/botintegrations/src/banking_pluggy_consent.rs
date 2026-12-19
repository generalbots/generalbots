//! Provider-managed Pluggy consent activation and status refresh (#4388).

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use diesel::RunQueryDsl;
use serde_json::{json, Value};

use crate::banking::{
    binding_from_scope, ensure_schema, load_consent, public_consent_view, save_consent,
};
use crate::banking_core::{
    validate_required_scopes, ConsentGrant, ConsentStatus,
};
use crate::banking_pluggy::{
    apply_item_state, consent_state_from_item, discover_accounts, validate_pluggy_identifiers,
    PLUGGY_PROVIDER, PLUGGY_READ_SCOPES,
};
use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::repository;
use crate::request::parse_connection_id;
use crate::state::IntegrationState;

use super::banking_pluggy_handlers::{
    configured_environment, load_pluggy_client, load_pluggy_connection, parse_expiry,
    provider_error, require_pilot, PluggyActivateRequest,
};

/// POST .../banking/pluggy/activate — require a complete provider approval,
/// verify every selected account is an eligible BRL business account for the
/// item, then activate the read-only consent for that exact selection.
pub async fn activate(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Json(request): Json<PluggyActivateRequest>,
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
    let connection_uuid = parse_connection_id(&connection_id)?;
    let now = chrono::Utc::now().timestamp();
    let existing = {
        let mut conn = state.pool.get()?;
        ensure_schema(&mut conn)?;
        load_consent(&mut conn, &scope, connection_uuid)?
    }
    .ok_or(IntegrationError::NotFound)?;
    if existing.provider_item_id.as_deref() != Some(item_id.as_str()) {
        return Err(IntegrationError::Validation(
            "item_id does not match the pending Pluggy consent".to_string(),
        ));
    }
    if existing
        .provider_connector_id
        .as_deref()
        .is_some_and(|stored| stored != connector_id)
    {
        return Err(IntegrationError::Validation(
            "connector_id does not match the pending Pluggy consent".to_string(),
        ));
    }
    let environment = configured_environment(
        &row,
        Some(existing.environment.as_str()),
    )?;
    if environment == "production" {
        return Err(IntegrationError::Validation(
            "production permissions are pending provider confirmation".to_string(),
        ));
    }
    let client = load_pluggy_client(&state, &row).await?;
    let item = client.get_item(&item_id).await.map_err(provider_error)?;
    let item_state = consent_state_from_item(&item, now);
    if item_state.status != ConsentStatus::Active || item_state.pending_approval {
        let mut view = public_consent_view(&existing, now);
        if let Some(object) = view.as_object_mut() {
            object.insert("connected".to_string(), Value::Bool(false));
            object.insert(
                "limitation".to_string(),
                item_state
                    .limitation
                    .map(|value| Value::String(value.to_string()))
                    .unwrap_or_else(|| Value::String("pending_authorization".to_string())),
            );
        }
        return Ok(Json(json!({
            "provider": PLUGGY_PROVIDER,
            "environment": environment,
            "consent": view,
            "connected": false,
            "limitation": item_state.limitation.unwrap_or("pending_authorization"),
            "pending_approval": item_state.pending_approval,
        })));
    }
    let requested_accounts: Vec<String> = request
        .accounts
        .iter()
        .map(|account| account.trim().to_string())
        .filter(|account| !account.is_empty())
        .collect();
    if requested_accounts.is_empty() {
        return Err(IntegrationError::Validation(
            "select at least one eligible business account".to_string(),
        ));
    }
    let raw_accounts = client
        .list_accounts(Some(&item_id))
        .await
        .map_err(provider_error)?;
    let accounts = discover_accounts(
        &raw_accounts,
        existing.institution_id.as_deref(),
        None,
    );
    for requested in &requested_accounts {
        let Some(account) = accounts.iter().find(|account| &account.account_id == requested) else {
            return Err(IntegrationError::Validation(
                "selected account is not available for this Pluggy item".to_string(),
            ));
        };
        if !account.eligible {
            return Err(IntegrationError::Validation(
                "selected account is not an eligible BRL business account".to_string(),
            ));
        }
        if account
            .item_id
            .as_deref()
            .is_some_and(|stored| stored != item_id)
        {
            return Err(IntegrationError::Validation(
                "selected account belongs to another Pluggy item".to_string(),
            ));
        }
    }
    let mut scopes: Vec<String> = if request.scopes.is_empty() {
        PLUGGY_READ_SCOPES
            .iter()
            .map(|scope| (*scope).to_string())
            .collect()
    } else {
        request.scopes.clone()
    };
    validate_required_scopes(PLUGGY_PROVIDER, &scopes)
        .map_err(|error| IntegrationError::Validation(error.to_string()))?;
    let expires_at = match parse_expiry(request.expires_at.as_deref())? {
        Some(expiry) if expiry <= now => {
            return Err(IntegrationError::Validation(
                "expires_at must be in the future".to_string(),
            ))
        }
        Some(expiry) => Some(expiry),
        None => item_state.expires_at.or(existing.expires_at),
    };
    let grant = ConsentGrant {
        institution_id: existing
            .institution_id
            .clone()
            .or_else(|| request.institution_id.clone()),
        institution_name: existing
            .institution_name
            .clone()
            .or_else(|| request.institution_name.clone()),
        accounts: requested_accounts,
        scopes: scopes.clone(),
        expires_at,
        item_id: Some(item_id.clone()),
        connector_id: Some(connector_id.clone()),
        consent_id: consent_ref.or_else(|| existing.provider_consent_id.clone()),
    };
    let mut consent = existing;
    let activating = consent.status == ConsentStatus::Pending
        || consent.status == ConsentStatus::Revoked
        || consent.allowed_accounts.is_empty();
    if activating {
        consent
            .activate(now, grant)
            .map_err(|error| IntegrationError::Validation(error.to_string()))?;
    } else {
        consent
            .reauthorize(now, grant)
            .map_err(|error| IntegrationError::Validation(error.to_string()))?;
    }
    consent.pending_approval = false;
    scopes = consent.granted_scopes.clone();
    let reason = request
        .reason
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "authorized by owner".to_string());
    {
        let mut conn = state.pool.get()?;
        ensure_schema(&mut conn)?;
        save_consent(&mut conn, &scope, &consent)?;
        let scopes_json = serde_json::to_value(&scopes)
            .map_err(|error| IntegrationError::Storage(format!("scopes encode failed: {error}")))?;
        let expires_at_dt = consent
            .expires_at
            .and_then(|seconds| chrono::DateTime::<chrono::Utc>::from_timestamp(seconds, 0));
        let patch = json!({
            "banking_feed": true,
            "environment": consent.environment,
            "institution_id": consent.institution_id,
            "institution_name": consent.institution_name,
        });
        diesel::sql_query(
            "UPDATE integration_connections SET status = 'active', revoked_at = NULL, \
             granted_scopes = $6, expires_at = $7, configuration = configuration || $8::jsonb, \
             updated_at = NOW() \
             WHERE id = $5 AND org_id = $1 AND branch_id = $2 AND bot_id = $3 AND owner_user_id = $4",
        )
        .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
        .bind::<diesel::sql_types::Uuid, _>(connection_uuid)
        .bind::<diesel::sql_types::Jsonb, _>(&scopes_json)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(expires_at_dt)
        .bind::<diesel::sql_types::Jsonb, _>(&patch)
        .execute(&mut conn)?;
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "banking.consent_authorized",
            "ok",
            "medium",
            &crate::banking::event_metadata(&consent, &reason),
        );
    }
    let mut view = public_consent_view(&consent, now);
    if let Some(object) = view.as_object_mut() {
        object.insert("connected".to_string(), Value::Bool(true));
        object.insert("limitation".to_string(), Value::Null);
    }
    Ok(Json(json!({
        "provider": PLUGGY_PROVIDER,
        "environment": environment,
        "consent": view,
        "connected": true,
        "limitation": Value::Null,
        "pending_approval": false,
    })))
}

/// POST .../banking/pluggy/refresh — re-check the provider-managed item state
/// (pending, additional approval, expiry, revocation) without changing the
/// selected account set.
pub async fn refresh(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let (scope, row) =
        load_pluggy_connection(&state, &user, &bot_id, &connection_id).await?;
    require_pilot(&scope)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let now = chrono::Utc::now().timestamp();
    let mut consent = {
        let mut conn = state.pool.get()?;
        ensure_schema(&mut conn)?;
        load_consent(&mut conn, &scope, connection_uuid)?
    }
    .ok_or(IntegrationError::NotFound)?;
    let item_id = consent
        .provider_item_id
        .clone()
        .ok_or_else(|| {
            IntegrationError::Validation("no Pluggy item is attached to this consent".to_string())
        })?;
    let environment = configured_environment(&row, Some(consent.environment.as_str()))?;
    let client = load_pluggy_client(&state, &row).await?;
    let item = client.get_item(&item_id).await.map_err(provider_error)?;
    let item_state = consent_state_from_item(&item, now);
    apply_item_state(&mut consent, &item_state, now);
    let binding = binding_from_scope(&scope);
    let connected = consent.authorize_use(&binding, now).is_ok()
        && !consent.allowed_accounts.is_empty();
    {
        let mut conn = state.pool.get()?;
        ensure_schema(&mut conn)?;
        save_consent(&mut conn, &scope, &consent)?;
        if item_state.status == ConsentStatus::Revoked {
            repository::mark_revoked(&mut conn, &scope, connection_uuid)?;
        }
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "banking.pluggy_status_checked",
            match item_state.status {
                ConsentStatus::Active => "ok",
                ConsentStatus::Pending => "pending",
                ConsentStatus::Expired => "expired",
                ConsentStatus::Revoked => "revoked",
            },
            "medium",
            &crate::banking::event_metadata(
                &consent,
                item_state.limitation.unwrap_or("status refreshed"),
            ),
        );
    }
    let mut view = public_consent_view(&consent, now);
    if let Some(object) = view.as_object_mut() {
        object.insert("connected".to_string(), Value::Bool(connected));
        object.insert(
            "limitation".to_string(),
            item_state
                .limitation
                .map(|value| Value::String(value.to_string()))
                .unwrap_or(Value::Null),
        );
    }
    Ok(Json(json!({
        "provider": PLUGGY_PROVIDER,
        "environment": environment,
        "item_id": item_id,
        "consent": view,
        "connected": connected,
        "limitation": item_state.limitation,
        "pending_approval": item_state.pending_approval,
    })))
}
