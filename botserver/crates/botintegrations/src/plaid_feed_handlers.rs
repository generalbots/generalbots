//! Plaid Item-scoped Transactions Sync import over the shared importer (#4391).
//!
//! Cursor state stays at the Item scope while every added, modified and
//! removed event is filtered through the consent's selected account grants.
//! Pages are drained into a staged import and committed atomically only after
//! the full snapshot completes; a mutation during pagination restarts from the
//! original cursor without writing duplicates.

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::banking::{
    binding_from_scope, ensure_schema, load_consent,
};
use crate::banking_core::validate_required_scopes;
use crate::banking_ingest::record_run_failure;
use crate::banking_ingest_persist::{load_ledger, persist_staged_import};
use crate::banking_ingest_schema::ensure_feed_schema;
use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::plaid_http::{load_plaid_credentials_at, load_plaid_row};
use crate::banking_plaid::PLAID_PROVIDER;
use crate::providers::plaid::{
    classify_client_error, classify_plaid_error, fetch_accounts, fetch_transactions_page,
    normalize_account, normalize_environment, notification_run_id as plaid_notification_run_id,
    page_error_code, page_has_more, page_item_id, page_next_cursor, plaid_sync_contexts,
    stage_plaid_sync_pages, NormalizedAccount, PlaidError, PlaidSyncState,
};
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::resolve_scope;
use crate::state::IntegrationState;

const MAX_PLAID_PAGES: usize = 1000;

#[derive(Debug, Default, Deserialize)]
pub struct PlaidSyncRequest {
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub cursor: Option<String>,
}

fn sync_error(error: PlaidError) -> IntegrationError {
    IntegrationError::Validation(format!("Plaid sync failed: {}", error.code()))
}

fn failure_reason(error: &PlaidError) -> &'static str {
    match error {
        PlaidError::ItemLoginRequired => "reauthorization_required",
        PlaidError::RateLimited => "provider_rate_limited",
        PlaidError::InstitutionDown => "provider_unavailable",
        PlaidError::ProductUnavailable => "product_unavailable",
        PlaidError::ConsentRevoked => "consent_inactive",
        PlaidError::MutationDuringPagination => "provider_mutation_during_pagination",
        PlaidError::AccountNotGranted => "account_not_granted",
        PlaidError::InvalidItemScope => "item_scope_mismatch",
        PlaidError::IncompletePages => "import_incomplete",
        _ => "provider_request_failed",
    }
}

async fn drain_pages_async(
    credentials: &crate::providers::plaid::PlaidCredentials,
    state: &mut PlaidSyncState,
    item_id: &str,
    original_cursor: Option<&str>,
    max_restarts: usize,
) -> Result<Vec<Value>, PlaidError> {
    let mut restarts_left = max_restarts;
    loop {
        let mut pages: Vec<Value> = Vec::new();
        let mut cursor = original_cursor.map(str::to_string);
        let mut previous_cursor: Option<String> = None;
        let mut restart = false;
        loop {
            if pages.len() >= MAX_PLAID_PAGES {
                return Err(PlaidError::IncompletePages);
            }
            let page = match fetch_transactions_page(credentials, cursor.as_deref()).await {
                Ok(page) => page,
                Err(detail) => {
                    let error = classify_client_error(&detail);
                    if matches!(error, PlaidError::MutationDuringPagination) && restarts_left > 0 {
                        restarts_left -= 1;
                        restart = true;
                        break;
                    }
                    return Err(error);
                }
            };
            if let Some(code) = page_error_code(&page) {
                let error = classify_plaid_error(400, &code);
                if matches!(error, PlaidError::MutationDuringPagination) && restarts_left > 0 {
                    restarts_left -= 1;
                    restart = true;
                    break;
                }
                return Err(error);
            }
            if let Some(page_item) = page_item_id(&page) {
                state.bind_item(&page_item)?;
            } else if state.item_id.is_none() {
                state.bind_item(item_id)?;
            }
            let next_cursor = page_next_cursor(&page);
            let has_more = page_has_more(&page);
            if has_more {
                let Some(next) = next_cursor.as_deref() else {
                    return Err(PlaidError::IncompletePages);
                };
                if next.trim().is_empty() || previous_cursor.as_deref() == Some(next) {
                    return Err(PlaidError::IncompletePages);
                }
                previous_cursor = Some(next.to_string());
                cursor = next_cursor;
            }
            pages.push(page);
            if !has_more {
                return Ok(pages);
            }
        }
        if !restart {
            return Err(PlaidError::IncompletePages);
        }
    }
}

async fn record_sync_failure(
    state: &IntegrationState,
    scope: &crate::scope::ConnectionScope,
    connection_id: Uuid,
    environment: &str,
    run_id: &str,
    reason: &str,
) {
    if let Ok(mut conn) = state.pool.get() {
        let _ = ensure_feed_schema(&mut conn);
        let _ = record_run_failure(
            &mut conn,
            scope,
            connection_id,
            PLAID_PROVIDER,
            environment,
            run_id,
            reason,
        );
        record_outcome(
            &mut conn,
            scope,
            Some(connection_id),
            "banking.import_failed",
            "failed",
            "medium",
            &json!({
                "provider": PLAID_PROVIDER,
                "run_id": run_id,
                "reason": reason,
            }),
        );
    }
}

/// POST .../banking/plaid/sync
pub async fn sync(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    body: Option<Json<PlaidSyncRequest>>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let request = body.map(|Json(value)| value).unwrap_or_default();
    let row = load_plaid_row(&state, &scope, connection_uuid).await?;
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
    validate_required_scopes(PLAID_PROVIDER, &consent.granted_scopes)
        .map_err(|error| IntegrationError::Validation(error.to_string()))?;
    if consent.allowed_accounts.is_empty() {
        return Err(IntegrationError::Validation(
            "banking consent has no selected Plaid account".to_string(),
        ));
    }
    let environment = normalize_environment(&consent.environment)
        .map_err(sync_error)?
        .to_string();
    let credentials = load_plaid_credentials_at(&state, &row.vault_path, &row.configuration)
        .await?;
    let item_id = consent
        .provider_item_id
        .clone()
        .or_else(|| {
            row.configuration
                .get("plaid_item_id")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .ok_or_else(|| {
            IntegrationError::Validation("Plaid Item id is missing from this connection".to_string())
        })?;
    let pending = state
        .plaid_refresh
        .lock()
        .ok()
        .and_then(|mut queue| queue.take_pending(&item_id));
    let run_id = request
        .run_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| {
            pending
                .as_ref()
                .map(|value| plaid_notification_run_id(&item_id, &value.notification_id))
        })
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let (raw_accounts, _) = fetch_accounts(&credentials, false)
        .await
        .map_err(|detail| sync_error(classify_client_error(&detail)))?;
    let fallback_country = credentials
        .country
        .clone()
        .or_else(|| {
            row.configuration
                .get("country")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| "US".to_string());
    let mut accounts: Vec<NormalizedAccount> = Vec::new();
    for raw in &raw_accounts {
        let country = raw
            .get("country")
            .and_then(Value::as_str)
            .unwrap_or(fallback_country.as_str());
        if let Ok(account) = normalize_account(raw, country, true) {
            accounts.push(account);
        }
    }
    let contexts = plaid_sync_contexts(
        &accounts,
        &consent.allowed_accounts,
        &scope.branch_id.to_string(),
        &connection_uuid.to_string(),
        &environment,
    )
    .map_err(sync_error)?;
    let base_cursor = {
        let mut conn = state.pool.get()?;
        ensure_feed_schema(&mut conn)?;
        load_ledger(
            &mut conn,
            &scope,
            &connection_uuid.to_string(),
            PLAID_PROVIDER,
            &environment,
        )?
        .checkpoint
        .cursor
    };
    let original_cursor = request.cursor.clone().or(base_cursor);
    let mut sync_state = PlaidSyncState::default();
    sync_state.bind_item(&item_id).map_err(sync_error)?;
    let pages = match drain_pages_async(
        &credentials,
        &mut sync_state,
        &item_id,
        original_cursor.as_deref(),
        3,
    )
    .await
    {
        Ok(pages) => pages,
        Err(error) => {
            let reason = failure_reason(&error);
            record_sync_failure(&state, &scope, connection_uuid, &environment, &run_id, reason)
                .await;
            return Err(sync_error(error));
        }
    };

    let result = {
        let mut conn = state.pool.get()?;
        ensure_feed_schema(&mut conn)?;
        let ledger = load_ledger(
            &mut conn,
            &scope,
            &connection_uuid.to_string(),
            PLAID_PROVIDER,
            &environment,
        )?;
        let (staged, _) = match stage_plaid_sync_pages(
            &ledger,
            &sync_state,
            &contexts,
            &pages,
            &run_id,
        ) {
            Ok(staged) => staged,
            Err(error) => {
                let reason = failure_reason(&error);
                drop(conn);
                record_sync_failure(
                    &state,
                    &scope,
                    connection_uuid,
                    &environment,
                    &run_id,
                    reason,
                )
                .await;
                return Err(sync_error(error));
            }
        };
        let latest_row = crate::repository::get(&mut conn, &scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?;
        let fresh_consent = load_consent(&mut conn, &scope, connection_uuid)?;
        let consent_active = !latest_row.status.eq_ignore_ascii_case("revoked")
            && fresh_consent
                .as_ref()
                .map(|value| {
                    value
                        .authorize_use(&binding, chrono::Utc::now().timestamp())
                        .is_ok()
                })
                .unwrap_or(false);
        if !consent_active {
            drop(conn);
            record_sync_failure(
                &state,
                &scope,
                connection_uuid,
                &environment,
                &run_id,
                "consent_revoked_before_commit",
            )
            .await;
            return Err(IntegrationError::Validation(
                "banking consent was revoked before the Plaid import committed".to_string(),
            ));
        }
        let result = persist_staged_import(
            &mut conn,
            &scope,
            connection_uuid,
            PLAID_PROVIDER,
            &environment,
            &run_id,
            staged,
            consent_active,
        )?;
        let verified = result
            .get("verified")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if verified {
            diesel::sql_query(
                "UPDATE banking_accounts SET last_sync_attempt_at = NOW(), \
                 last_sync_outcome = 'verified', last_sync_error = NULL, \
                 last_verified_sync_at = NOW() \
                 WHERE branch_id = $1 AND lower(COALESCE(provider_id, '')) = 'plaid'",
            )
            .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
            .execute(&mut conn)?;
        }
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "banking.import_completed",
            if verified { "ok" } else { "partial" },
            "medium",
            &json!({
                "provider": PLAID_PROVIDER,
                "run_id": run_id,
                "environment": environment,
                "added": result.get("added"),
                "updated": result.get("updated"),
                "skipped": result.get("skipped"),
                "failed": result.get("failed"),
                "correction_reviews": result.get("correction_reviews"),
                "cursor_after": result.get("cursor_after"),
            }),
        );
        let mut value = result;
        if let Some(object) = value.as_object_mut() {
            object.insert("provider".to_string(), Value::String(PLAID_PROVIDER.to_string()));
            object.insert("environment".to_string(), Value::String(environment.clone()));
            object.insert("item_id".to_string(), Value::String(item_id.clone()));
            object.insert("pages_read".to_string(), json!(pages.len()));
            object.insert("read_only".to_string(), Value::Bool(true));
            object.insert("billing_posting".to_string(), Value::String("none".to_string()));
        }
        value
    };
    Ok(Json(result))
}
