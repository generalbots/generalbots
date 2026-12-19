//! Wise read-only balance statement sync (#4393).
//!
//! The endpoint is connection-scoped and server-enforced: it requires an
//! active banking consent with an explicit statement read scope and each
//! requested balance must be in the selected account grant. Provider calls go
//! through the read-only `wise.statements.list` action only; no transfer
//! action is ever reachable from this path. Normalized rows are committed
//! through the shared bank-feed importer so overlapping statement windows are
//! deduplicated by stable source key.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botbanking::feed_core::StagedImport;
use botbanking::feed_model::{normalized_environment, FeedTransaction};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::banking::{
    binding_from_scope, ensure_schema, load_consent, public_consent_view, save_consent,
};
use crate::banking_core::{action_allowed_for_feed, BankingError};
use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::providers::ProviderAdapter;
use crate::repository;
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::resolve_scope;
use crate::state::IntegrationState;
use crate::wise_statements::{
    merge_statement_pages, normalize_balance_selection, validate_statement_window,
    WiseStatementPage, WiseStatementSyncRequest, ERR_STATEMENT_PERMISSION_MISSING,
    ERR_STATEMENT_REAUTHORIZATION_REQUIRED, ERR_STATEMENT_RESPONSE_INVALID,
    ERR_STATEMENT_RESPONSE_PARTIAL,
};

#[path = "banking_wise_support.rs"]
mod support;

use support::{
    capability_disabled_view, consent_error_code, persist_failure, provider_error_code,
    statement_feed_transaction, statement_period_payload,
};

/// POST /api/bots/:bot_id/integration-connections/:connection_id/banking/wise/statements
pub async fn sync_statements(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Json(request): Json<WiseStatementSyncRequest>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let now = chrono::Utc::now().timestamp();
    let balances = normalize_balance_selection(&request.balances)
        .map_err(|error| IntegrationError::Validation(error.to_string()))?;
    let (start_at, end_at) = validate_statement_window(&request.interval_start, &request.interval_end)
        .map_err(|error| IntegrationError::Validation(error.to_string()))?;
    let profile_id = request.profile_id.trim().to_string();
    if profile_id.is_empty()
        || !profile_id
            .chars()
            .all(|character| character.is_ascii_digit())
    {
        return Err(IntegrationError::Validation(
            "profile_id must be a Wise numeric identifier".to_string(),
        ));
    }
    action_allowed_for_feed("wise", "wise.statements.list", true)
        .map_err(|_| IntegrationError::Validation("feed action is not read-only".to_string()))?;

    let (row, consent, environment) = {
        let mut conn = state.pool.get()?;
        ensure_schema(&mut conn)?;
        let row = repository::get(&mut conn, &scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?;
        if !row.provider_slug.eq_ignore_ascii_case("wise") {
            return Err(IntegrationError::Validation(
                "Wise statement sync is only available for the Wise provider".to_string(),
            ));
        }
        let existing_consent = load_consent(&mut conn, &scope, connection_uuid)?;
        if !crate::banking::statement_capability_enabled_for_row(&row) {
            record_outcome(
                &mut conn,
                &scope,
                Some(connection_uuid),
                "banking.wise_statements_capability_disabled",
                "denied",
                "medium",
                &json!({
                    "provider": "wise",
                    "status": "disabled",
                    "error_code": crate::banking_capability::ERR_STATEMENT_CAPABILITY_DISABLED,
                    "reason": "statement_capability_disabled",
                }),
            );
            return Ok(Json(capability_disabled_view(existing_consent.as_ref(), now)));
        }
        let Some(mut consent) = existing_consent else {
            return persist_failure(
                &state,
                &scope,
                connection_uuid,
                None,
                "banking_consent_required",
                true,
                now,
            );
        };
        let binding = binding_from_scope(&scope);
        if let Err(error) = consent.authorize_statements(&binding, now) {
            let requires_authorization = matches!(
                error,
                BankingError::ConsentExpired
                    | BankingError::ConsentNotActive
                    | BankingError::MissingRequiredScope(_)
                    | BankingError::StatementPermissionRequired
            );
            return persist_failure(
                &state,
                &scope,
                connection_uuid,
                Some(consent),
                consent_error_code(&error),
                requires_authorization,
                now,
            );
        }
        for selection in &balances {
            if let Err(error) = consent.authorize_account(&binding, &selection.balance_id, now) {
                return persist_failure(
                    &state,
                    &scope,
                    connection_uuid,
                    Some(consent.clone()),
                    consent_error_code(&error),
                    false,
                    now,
                );
            }
        }
        let environment = normalized_environment(&consent.environment);
        (row, consent, environment)
    };

    let run_id = request
        .run_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let credentials = state
        .vault
        .load_strict(&row.vault_path)
        .await
        .map_err(|error| {
            log::warn!("wise statement sync credential load failed: {error}");
            error
        })?;
    let adapter = crate::providers::registry()
        .into_iter()
        .find(|candidate| candidate.provider() == "wise")
        .ok_or(IntegrationError::ProviderUnavailable)?;

    let mut pages: Vec<WiseStatementPage> = Vec::with_capacity(balances.len());
    for selection in &balances {
        let params = json!({
            "profile_id": &profile_id,
            "balance_id": &selection.balance_id,
            "currency": &selection.currency,
            "interval_start": start_at.to_rfc3339(),
            "interval_end": end_at.to_rfc3339(),
        });
        match adapter.invoke("wise.statements.list", &credentials, &params).await {
            Ok(outcome) => match serde_json::from_value::<WiseStatementPage>(outcome.data) {
                Ok(page) if page.complete => pages.push(page),
                Ok(_) => {
                    return persist_failure(
                        &state,
                        &scope,
                        connection_uuid,
                        Some(consent.clone()),
                        ERR_STATEMENT_RESPONSE_PARTIAL,
                        false,
                        now,
                    );
                }
                Err(error) => {
                    log::warn!("wise statement page decode failed: {error}");
                    return persist_failure(
                        &state,
                        &scope,
                        connection_uuid,
                        Some(consent.clone()),
                        ERR_STATEMENT_RESPONSE_INVALID,
                        false,
                        now,
                    );
                }
            },
            Err(raw_code) => {
                let code = provider_error_code(&raw_code);
                let requires_authorization = matches!(
                    code.as_str(),
                    ERR_STATEMENT_PERMISSION_MISSING | ERR_STATEMENT_REAUTHORIZATION_REQUIRED
                );
                return persist_failure(
                    &state,
                    &scope,
                    connection_uuid,
                    Some(consent.clone()),
                    &code,
                    requires_authorization,
                    now,
                );
            }
        }
    }

    let merged = merge_statement_pages(&pages);
    let feed_rows: Vec<FeedTransaction> = merged
        .rows
        .iter()
        .map(|row| statement_feed_transaction(&scope, connection_uuid, &environment, row))
        .collect();
    let mut currencies: BTreeSet<String> = balances
        .iter()
        .map(|balance| balance.currency.to_ascii_uppercase())
        .collect();
    if currencies.is_empty() {
        for page in &pages {
            currencies.insert(page.currency.to_ascii_uppercase());
        }
    }
    let currencies: Vec<String> = currencies.into_iter().collect();
    let period_start = start_at.to_rfc3339();
    let period_end = end_at.to_rfc3339();

    let mut staged = StagedImport::begin(&run_id, &connection_uuid.to_string(), None);
    staged.stage_final_page(None, feed_rows);
    let (summary, consent_view, verified) = {
        let mut conn = state.pool.get()?;
        crate::banking_ingest_schema::ensure_feed_schema(&mut conn)?;
        let binding = binding_from_scope(&scope);
        let commit_now = chrono::Utc::now().timestamp();
        let mut current = load_consent(&mut conn, &scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?;
        let active = current.authorize_statements(&binding, commit_now).is_ok();
        if !active {
            return persist_failure(
                &state,
                &scope,
                connection_uuid,
                Some(current),
                ERR_STATEMENT_PERMISSION_MISSING,
                true,
                commit_now,
            );
        }
        let persisted = crate::banking_ingest_persist::persist_staged_import(
            &mut conn,
            &scope,
            connection_uuid,
            "wise",
            &environment,
            &run_id,
            staged,
            true,
        )?;
        let verified = persisted
            .get("verified")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if verified {
            current.last_verified_statement_start = Some(period_start.clone());
            current.last_verified_statement_end = Some(period_end.clone());
            current.last_verified_statement_currency = Some(currencies.join(", "));
            current.last_verified_statement_at = Some(commit_now);
            current.last_statement_outcome = Some("verified".to_string());
            current.last_statement_error = None;
        } else {
            // The verified period is intentionally left untouched so a partial
            // commit can never overwrite the last known-good statement range.
            current.last_statement_outcome = Some("partial".to_string());
            current.last_statement_error = Some(ERR_STATEMENT_RESPONSE_PARTIAL.to_string());
        }
        save_consent(&mut conn, &scope, &current)?;
        let added = persisted
            .get("added")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let updated = persisted
            .get("updated")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let skipped = persisted
            .get("skipped")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let failed = persisted
            .get("failed")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "banking.wise_statements_synced",
            if verified { "ok" } else { "partial" },
            "medium",
            &json!({
                "provider": "wise",
                "status": if verified { "verified" } else { "partial" },
                "account_count": balances.len(),
                "scope_count": current.granted_scopes.len(),
                "outcome_detail": json!({
                    "added": added,
                    "updated": updated,
                    "skipped": skipped,
                    "failed": failed,
                    "duplicates_skipped": merged.duplicates_skipped,
                }).to_string(),
            }),
        );
        (
            json!({
                "added": added,
                "updated": updated,
                "skipped": skipped,
                "failed": failed,
                "verified": verified,
            }),
            public_consent_view(&current, commit_now),
            verified,
        )
    };

    let outcome = if verified { "verified" } else { "partial" };
    Ok(Json(json!({
        "success": verified,
        "provider": "wise",
        "verified": verified,
        "outcome": outcome,
        "error_code": if verified { Value::Null } else { json!(ERR_STATEMENT_RESPONSE_PARTIAL) },
        "requires_authorization": false,
        "run_id": run_id,
        "profile_id": profile_id,
        "currencies": currencies,
        "selected_balances": balances.iter().map(|balance| json!({
            "balance_id": balance.balance_id,
            "currency": balance.currency,
        })).collect::<Vec<_>>(),
        "period": statement_period_payload(&period_start, &period_end, &currencies),
        "statement": {
            "last_verified_currency": period_start_currency(&consent_view),
            "last_verified_statement_period": consent_view.get("last_verified_statement_period"),
        },
        "summary": summary,
        "duplicates_skipped": merged.duplicates_skipped,
        "classifications": {
            "fee_rows": merged.fee_rows,
            "internal_movements": merged.internal_movements,
            "customer_receipts": merged.customer_receipts,
        },
        "rows": merged.rows,
        "banking_consent": consent_view,
    })))
}

fn period_start_currency(consent_view: &Value) -> Value {
    consent_view
        .get("last_verified_currency")
        .cloned()
        .unwrap_or(Value::Null)
}
