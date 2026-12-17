//! Cursor-based Pluggy transaction import into the shared durable importer
//! (#4388). Every page is staged in memory and committed atomically together
//! with balances and the checkpoint. A failed/interrupted page sequence never
//! advances the checkpoint, and this path never posts a Billing payment.

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botbanking::feed_core::StagedImport;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::banking::{
    binding_from_scope, ensure_schema, load_consent,
};
use crate::banking_core::validate_required_scopes;
use crate::banking_ingest::record_run_failure;
use crate::banking_ingest_persist::{load_ledger, persist_staged_import};
use crate::banking_ingest_schema::ensure_feed_schema;
use crate::banking_pluggy::{
    map_balance, map_transaction, normalize_environment, parse_transaction_page,
    PluggyCursorGuard, PluggyMapError, PluggyMappingContext, PLUGGY_PROVIDER,
};
use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::repository;
use crate::request::parse_connection_id;
use crate::scope::ConnectionScope;
use crate::state::IntegrationState;

use super::banking_pluggy_handlers::{
    load_pluggy_client, load_pluggy_connection, provider_error, require_pilot,
    PluggySyncRequest,
};

fn safe_failure_reason(detail: &str) -> &'static str {
    match detail {
        "pluggy_unauthorized" => "provider_unauthorized",
        "pluggy_rate_limited" => "provider_rate_limited",
        "pluggy_not_found" => "provider_account_not_found",
        "pluggy_unavailable" => "provider_unavailable",
        "provider_cursor_loop" => "provider_cursor_loop",
        "provider_cursor_page_limit" => "provider_cursor_page_limit",
        _ => "provider_request_failed",
    }
}

fn record_failure(
    state: &IntegrationState,
    scope: &ConnectionScope,
    connection_id: Uuid,
    environment: &str,
    run_id: &str,
    reason: &'static str,
) {
    if let Ok(mut conn) = state.pool.get() {
        if let Err(error) = record_run_failure(
            &mut conn,
            scope,
            connection_id,
            PLUGGY_PROVIDER,
            environment,
            run_id,
            reason,
        ) {
            log::warn!("Pluggy import: failed to record run failure {run_id}: {error:?}");
        }
        record_outcome(
            &mut conn,
            scope,
            Some(connection_id),
            "banking.import_failed",
            "failed",
            "medium",
            &json!({
                "provider": PLUGGY_PROVIDER,
                "run_id": run_id,
                "reason": reason,
            }),
        );
    }
}

/// POST .../banking/pluggy/sync — fetch cursor pages for the selected
/// authorized accounts, map posted/pending BRL entries into the shared
/// importer, and commit one verified run without creating any payment.
pub async fn sync(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    body: Option<Json<PluggySyncRequest>>,
) -> Result<Json<Value>, IntegrationError> {
    let (scope, row) =
        load_pluggy_connection(&state, &user, &bot_id, &connection_id).await?;
    require_pilot(&scope)?;
    let request = body.map(|Json(value)| value).unwrap_or_default();
    let connection_uuid = parse_connection_id(&connection_id)?;
    let now = chrono::Utc::now().timestamp();
    let binding = binding_from_scope(&scope);
    let consent = {
        let mut conn = state.pool.get()?;
        ensure_schema(&mut conn)?;
        load_consent(&mut conn, &scope, connection_uuid)?
    }
    .ok_or(IntegrationError::NotFound)?;
    consent
        .authorize_use(&binding, now)
        .map_err(|error| IntegrationError::Validation(error.to_string()))?;
    validate_required_scopes(PLUGGY_PROVIDER, &consent.granted_scopes)
        .map_err(|error| IntegrationError::Validation(error.to_string()))?;
    if consent.allowed_accounts.is_empty() {
        return Err(IntegrationError::Validation(
            "banking consent has no selected account".to_string(),
        ));
    }
    let environment = normalize_environment(Some(&consent.environment))
        .map_err(IntegrationError::Validation)?;
    if environment == "production" {
        return Err(IntegrationError::Validation(
            "production permissions are pending provider confirmation".to_string(),
        ));
    }
    let run_id = request
        .run_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let page_size = request.page_size.unwrap_or(100).clamp(1, 500);
    let base_cursor = {
        let mut conn = state.pool.get()?;
        ensure_feed_schema(&mut conn)?;
        load_ledger(
            &mut conn,
            &scope,
            &connection_id,
            PLUGGY_PROVIDER,
            &environment,
        )?
        .checkpoint
        .cursor
    };
    let client = load_pluggy_client(&state, &row).await?;
    let mut staged = StagedImport::begin(
        &run_id,
        &connection_uuid.to_string(),
        request.cursor.clone().or_else(|| base_cursor.clone()),
    );
    let mut skipped_currency = 0usize;
    for (index, account_id) in consent.allowed_accounts.iter().enumerate() {
        let context = PluggyMappingContext {
            branch_id: scope.branch_id.to_string(),
            connection_id: connection_uuid.to_string(),
            environment: environment.clone(),
            account_id: account_id.clone(),
        };
        let mut cursor = if index == 0 {
            request.cursor.clone().or_else(|| base_cursor.clone())
        } else {
            None
        };
        let mut guard = PluggyCursorGuard::new(200);
        loop {
            if let Err(reason) = guard.register(cursor.as_deref()) {
                let safe = safe_failure_reason(&reason);
                record_failure(&state, &scope, connection_uuid, &environment, &run_id, safe);
                return Err(IntegrationError::Validation(reason));
            }
            let raw = match client
                .list_transactions(account_id, cursor.as_deref(), page_size)
                .await
            {
                Ok(value) => value,
                Err(detail) => {
                    let safe = safe_failure_reason(&detail);
                    record_failure(&state, &scope, connection_uuid, &environment, &run_id, safe);
                    return Err(provider_error(detail));
                }
            };
            let page = match parse_transaction_page(&raw) {
                Ok(page) => page,
                Err(reason) => {
                    record_failure(
                        &state,
                        &scope,
                        connection_uuid,
                        &environment,
                        &run_id,
                        "provider_invalid_response",
                    );
                    return Err(IntegrationError::Validation(reason));
                }
            };
            let mut rows = Vec::new();
            for raw_row in page.rows {
                match map_transaction(&raw_row, &context) {
                    Ok(mapped) => rows.push(mapped.transaction),
                    Err(PluggyMapError::UnsupportedCurrency(_)) => skipped_currency += 1,
                    Err(error) => {
                        let reason = error.code();
                        record_failure(
                            &state,
                            &scope,
                            connection_uuid,
                            &environment,
                            &run_id,
                            "provider_invalid_response",
                        );
                        return Err(IntegrationError::Validation(format!(
                            "Pluggy transaction could not be normalized: {reason}"
                        )));
                    }
                }
            }
            let next_cursor = page.next_cursor.clone();
            if page.complete || next_cursor.is_none() {
                staged.stage_final_page(next_cursor, rows);
                break;
            }
            staged.stage_page(next_cursor.clone(), rows);
            cursor = next_cursor;
        }
        match client.get_balance(account_id).await {
            Ok(raw_balance) => {
                if let Some(balance) = map_balance(&raw_balance, &context) {
                    staged.stage_balance(balance);
                }
            }
            Err(_) => {
                log::warn!("Pluggy balance snapshot unavailable for an authorized account");
            }
        }
    }
    let mut conn = state.pool.get()?;
    ensure_feed_schema(&mut conn)?;
    let latest_row = repository::get(&mut conn, &scope, connection_uuid)?;
    if latest_row.is_none() {
        return Err(IntegrationError::NotFound);
    }
    let revoked = latest_row
        .as_ref()
        .map(|row| row.status.eq_ignore_ascii_case("revoked"))
        .unwrap_or(false);
    let fresh = load_consent(&mut conn, &scope, connection_uuid)?;
    let active = !revoked
        && fresh
            .as_ref()
            .map(|value| {
                value
                    .authorize_use(&binding, chrono::Utc::now().timestamp())
                    .is_ok()
            })
            .unwrap_or(false);
    if !active {
        record_run_failure(
            &mut conn,
            &scope,
            connection_uuid,
            PLUGGY_PROVIDER,
            &environment,
            &run_id,
            "consent_inactive",
        )?;
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "banking.import_failed",
            "denied",
            "medium",
            &json!({
                "provider": PLUGGY_PROVIDER,
                "run_id": run_id,
                "reason": "consent_inactive",
            }),
        );
        return Err(IntegrationError::Validation(
            "banking consent is not active for this import".to_string(),
        ));
    }
    let mut result = persist_staged_import(
        &mut conn,
        &scope,
        connection_uuid,
        PLUGGY_PROVIDER,
        &environment,
        &run_id,
        staged,
        true,
    )?;
    let ledger = load_ledger(
        &mut conn,
        &scope,
        &connection_uuid.to_string(),
        PLUGGY_PROVIDER,
        &environment,
    )?;
    let credits = ledger
        .eligible_receipt_credits(&scope.branch_id.to_string(), "BRL")
        .len();
    let verified = result
        .get("verified")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if let Some(object) = result.as_object_mut() {
        object.insert("provider".to_string(), Value::String(PLUGGY_PROVIDER.to_string()));
        object.insert(
            "environment".to_string(),
            Value::String(environment.clone()),
        );
        object.insert(
            "skipped_unsupported_currency".to_string(),
            json!(skipped_currency),
        );
        object.insert("posted_credits_for_review".to_string(), json!(credits));
        object.insert(
            "billing_posting".to_string(),
            Value::String("none".to_string()),
        );
    }
    record_outcome(
        &mut conn,
        &scope,
        Some(connection_uuid),
        "banking.import_completed",
        if verified { "ok" } else { "partial" },
        "medium",
        &json!({
            "provider": PLUGGY_PROVIDER,
            "run_id": run_id,
            "added": result.get("added"),
            "updated": result.get("updated"),
            "skipped": result.get("skipped"),
            "failed": result.get("failed"),
        }),
    );
    Ok(Json(result))
}
