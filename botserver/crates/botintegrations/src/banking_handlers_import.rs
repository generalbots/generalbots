//! Connection-scoped bank-feed refresh and run history (#4387).

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botbanking::feed_core::StagedImport;
use botbanking::feed_model::FeedBalance;
use botbanking::feed_provider::{
    bind_transaction_to_context, DateWindow, ProviderContext, ProviderFetchError,
    TransactionQuery,
};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::banking::{
    binding_from_scope, ensure_schema, load_consent,
};
use crate::banking_core::is_banking_provider;
use crate::banking_fetch_retry::{
    fetch_balances_with_retry, fetch_page_with_retry, list_accounts_with_retry,
};
use crate::banking_ingest::{list_runs, load_import_view, record_run_failure};
use crate::banking_ingest_persist::{load_ledger, persist_staged_import};
use crate::banking_providers;
use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::repository;
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::{resolve_scope, ConnectionScope};
use crate::state::IntegrationState;

#[derive(Debug, Default, Deserialize)]
pub struct BankingRefreshRequest {
    #[serde(default)]
    pub run_id: Option<String>,
}

fn map_fetch_error(error: ProviderFetchError) -> String {
    match error {
        ProviderFetchError::Unauthorized => "provider_unauthorized".to_string(),
        ProviderFetchError::ConsentRevoked => "consent_revoked".to_string(),
        ProviderFetchError::NotFound => "provider_account_not_found".to_string(),
        ProviderFetchError::RateLimited { .. } => "provider_rate_limited".to_string(),
        ProviderFetchError::Transient(_) => "provider_unavailable".to_string(),
        ProviderFetchError::InvalidResponse(_) => "provider_invalid_response".to_string(),
    }
}

fn record_failed(
    state: &Arc<IntegrationState>,
    scope: &ConnectionScope,
    connection_id: Uuid,
    provider: &str,
    environment: &str,
    run_id: &str,
    reason: &str,
) {
    if let Ok(mut conn) = state.pool.get() {
        if let Err(error) = record_run_failure(
            &mut conn,
            scope,
            connection_id,
            provider,
            environment,
            run_id,
            reason,
        ) {
            log::warn!("banking refresh: failed to record run failure {run_id}: {error:?}");
        }
        record_outcome(
            &mut conn,
            scope,
            Some(connection_id),
            "banking.import_failed",
            "failed",
            "medium",
            &json!({
                "provider": provider,
                "run_id": run_id,
                "reason": reason,
            }),
        );
    }
}

fn claim_locks(
    conn: &mut diesel::PgConnection,
    connection_id: Uuid,
    accounts: &[String],
    token: Uuid,
) -> Result<(), IntegrationError> {
    let mut ordered_accounts = accounts.to_vec();
    ordered_accounts.sort_unstable();
    ordered_accounts.dedup();
    // A refresh claims every authorized account as one lease set. If any one
    // is already locked, roll back earlier claims instead of stranding those
    // accounts until their lease expires. Stable ordering also avoids
    // account-lock deadlocks when concurrent refreshes receive different
    // provider account orders.
    conn.transaction::<(), IntegrationError, _>(|tx| {
        for account in &ordered_accounts {
            let affected = diesel::sql_query(
                "INSERT INTO banking_feed_job_locks \
                 (connection_id, source_account_id, lease_token, locked_until, updated_at) \
                 VALUES ($1, $2, $3, NOW() + INTERVAL '2 minutes', NOW()) \
                 ON CONFLICT (connection_id, source_account_id) DO UPDATE SET \
                  lease_token = EXCLUDED.lease_token, locked_until = EXCLUDED.locked_until, \
                  updated_at = NOW() \
                 WHERE banking_feed_job_locks.locked_until <= NOW()",
            )
            .bind::<diesel::sql_types::Uuid, _>(connection_id)
            .bind::<diesel::sql_types::Text, _>(account)
            .bind::<diesel::sql_types::Uuid, _>(token)
            .execute(tx)?;
            if affected == 0 {
                return Err(IntegrationError::Conflict);
            }
        }
        Ok(())
    })
}

fn release_locks(
    state: &Arc<IntegrationState>,
    connection_id: Uuid,
    token: Uuid,
) {
    if let Ok(mut conn) = state.pool.get() {
        if let Err(error) = diesel::sql_query(
            "DELETE FROM banking_feed_job_locks \
             WHERE connection_id = $1 AND lease_token = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(connection_id)
        .bind::<diesel::sql_types::Uuid, _>(token)
        .execute(&mut conn)
        {
            log::warn!("banking refresh: failed to release job locks: {error}");
        }
    }
}

async fn fetch_all_pages(
    adapter: Arc<dyn botbanking::feed_provider::BankFeedProvider>,
    context: &ProviderContext,
    accounts: &[botbanking::feed_provider::ProviderAccount],
    base_cursor: Option<String>,
    staged: &mut StagedImport,
) -> Result<(), String> {
    let query = match base_cursor {
        Some(cursor) => TransactionQuery::Incremental { cursor },
        None => {
            let now_day = chrono::Utc::now().timestamp() / 86_400;
            TransactionQuery::Window(
                DateWindow::new(now_day.saturating_sub(30), now_day.saturating_add(1))
                    .map_err(map_fetch_error)?,
            )
        }
    };
    for account in accounts {
        let mut page_cursor: Option<String> = None;
        loop {
            let page = fetch_page_with_retry(
                adapter.as_ref(),
                context,
                &account.external_account_id,
                &query,
                page_cursor.as_deref(),
            )
            .await
            .map_err(map_fetch_error)?;
            let next_cursor = page.next_cursor.clone();
            let complete = page.complete;
            let rows = page
                .rows
                .into_iter()
                .map(|row| bind_transaction_to_context(context, &account.external_account_id, row))
                .collect::<Vec<_>>();
            if complete || next_cursor.is_none() {
                staged.stage_final_page(next_cursor.clone(), rows);
                break;
            }
            staged.stage_page(next_cursor.clone(), rows);
            page_cursor = next_cursor;
        }
        let balances = fetch_balances_with_retry(
            adapter.as_ref(),
            context,
            &account.external_account_id,
        )
        .await
        .map_err(map_fetch_error)?;
        staged.stage_balance(FeedBalance {
            branch_id: context.branch_id.clone(),
            provider_slug: context.provider_slug.clone(),
            environment: context.environment.clone(),
            source_account_id: account.external_account_id.clone(),
            currency: if balances.currency.trim().is_empty() {
                account.currency.clone()
            } else {
                balances.currency.clone()
            },
            available_minor: balances.available_minor,
            booked_minor: balances.booked_minor,
            as_of: balances.as_of,
        });
    }
    Ok(())
}

pub async fn refresh(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    body: Option<Json<BankingRefreshRequest>>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let request = body.map(|Json(value)| value).unwrap_or_default();
    let run_id = request
        .run_id
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let now = chrono::Utc::now().timestamp();

    let (provider_slug, environment, base_cursor, vault_path, allowed_accounts) = {
        let mut conn = state.pool.get()?;
        ensure_schema(&mut conn)?;
        let row = repository::get(&mut conn, &scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?;
        if !is_banking_provider(&row.provider_slug) {
            return Err(IntegrationError::Validation(
                "banking refresh is only available for banking providers".to_string(),
            ));
        }
        let consent = load_consent(&mut conn, &scope, connection_uuid)?;
        let binding = binding_from_scope(&scope);
        let environment = consent
            .as_ref()
            .map(|value| value.environment.clone())
            .unwrap_or_else(|| "sandbox".to_string());
        let active = consent
            .as_ref()
            .map(|value| value.authorize_use(&binding, now).is_ok())
            .unwrap_or(false)
            && !row.status.eq_ignore_ascii_case("revoked");
        if !active {
            record_run_failure(
                &mut conn,
                &scope,
                connection_uuid,
                &row.provider_slug,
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
                &json!({ "provider": row.provider_slug, "run_id": run_id, "reason": "consent_inactive" }),
            );
            return Err(IntegrationError::Validation(
                "banking consent is not active for this connection".to_string(),
            ));
        }
        let allowed_accounts = consent
            .as_ref()
            .map(|value| value.allowed_accounts.clone())
            .unwrap_or_default();
        let ledger = load_ledger(
            &mut conn,
            &scope,
            &connection_uuid.to_string(),
            &row.provider_slug,
            &environment,
        )?;
        (
            row.provider_slug,
            environment,
            ledger.checkpoint.cursor,
            row.vault_path,
            allowed_accounts,
        )
    };

    let Some(adapter) = banking_providers::adapter_for(&provider_slug) else {
        record_failed(
            &state,
            &scope,
            connection_uuid,
            &provider_slug,
            &environment,
            &run_id,
            "connector_unavailable",
        );
        return Err(IntegrationError::Validation(
            "no read adapter is registered for this banking provider".to_string(),
        ));
    };

    let credential_envelope = if provider_slug.eq_ignore_ascii_case("plaid")
        || provider_slug.eq_ignore_ascii_case("truelayer")
    {
        match state.vault.load_strict(&vault_path).await {
            Ok(secret) => serde_json::to_string(&secret).ok(),
            Err(error) => {
                log::warn!("banking refresh: credential load failed for {connection_uuid}: {error:?}");
                None
            }
        }
    } else {
        None
    };
    let context = ProviderContext {
        org_id: scope.org_id.to_string(),
        branch_id: scope.branch_id.to_string(),
        bot_id: scope.bot_id.to_string(),
        owner_user_id: scope.owner_user_id().to_string(),
        connection_id: connection_uuid.to_string(),
        provider_slug: provider_slug.clone(),
        environment: environment.clone(),
        credential_envelope,
    };
    let accounts = match list_accounts_with_retry(adapter.as_ref(), &context).await {
        Ok(accounts) => accounts,
        Err(error) => {
            let reason = map_fetch_error(error);
            record_failed(&state, &scope, connection_uuid, &provider_slug, &environment, &run_id, &reason);
            return Err(IntegrationError::Validation(reason));
        }
    };
    // Only accounts explicitly approved in the active consent may be read,
    // refreshed or committed; renewal cannot expand into other accounts.
    let accounts: Vec<_> = accounts
        .into_iter()
        .filter(|account| {
            allowed_accounts
                .iter()
                .any(|allowed| allowed.trim() == account.external_account_id)
        })
        .collect();
    if accounts.is_empty() {
        record_failed(
            &state,
            &scope,
            connection_uuid,
            &provider_slug,
            &environment,
            &run_id,
            "no_authorized_accounts",
        );
        return Err(IntegrationError::Validation(
            "no authorized account is available in the active banking consent".to_string(),
        ));
    }
    let account_ids: Vec<String> = accounts
        .iter()
        .map(|account| account.external_account_id.clone())
        .collect();
    let token = Uuid::new_v4();
    {
        let mut conn = state.pool.get()?;
        if let Err(error) = claim_locks(&mut conn, connection_uuid, &account_ids, token) {
            return Err(error);
        }
    }
    let mut staged = StagedImport::begin(
        &run_id,
        &connection_uuid.to_string(),
        base_cursor.clone(),
    );
    let fetched = fetch_all_pages(
        adapter,
        &context,
        &accounts,
        base_cursor,
        &mut staged,
    )
    .await;
    if let Err(reason) = fetched {
        release_locks(&state, connection_uuid, token);
        record_failed(&state, &scope, connection_uuid, &provider_slug, &environment, &run_id, &reason);
        return Err(IntegrationError::Validation(reason));
    }

    let result = {
        let mut conn = state.pool.get()?;
        ensure_schema(&mut conn)?;
        let row = repository::get(&mut conn, &scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?;
        let consent_now = load_consent(&mut conn, &scope, connection_uuid)?;
        let binding = binding_from_scope(&scope);
        let commit_now = chrono::Utc::now().timestamp();
        let consent_active = !row.status.eq_ignore_ascii_case("revoked")
            && consent_now
                .as_ref()
                .map(|value| value.authorize_accounts(&binding, &account_ids, commit_now).is_ok())
                .unwrap_or(false);
        if !consent_active {
            record_run_failure(
                &mut conn,
                &scope,
                connection_uuid,
                &provider_slug,
                &environment,
                &run_id,
                "consent_revoked_before_commit",
            )?;
            release_locks(&state, connection_uuid, token);
            return Err(IntegrationError::Validation(
                "banking consent was revoked before the import committed".to_string(),
            ));
        }
        let value = persist_staged_import(
            &mut conn,
            &scope,
            connection_uuid,
            &provider_slug,
            &environment,
            &run_id,
            staged,
            consent_active,
        )?;
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "banking.import_completed",
            if value.get("verified").and_then(Value::as_bool).unwrap_or(false) {
                "ok"
            } else {
                "partial"
            },
            "medium",
            &json!({
                "provider": provider_slug,
                "run_id": run_id,
                "added": value.get("added"),
                "updated": value.get("updated"),
                "skipped": value.get("skipped"),
                "failed": value.get("failed"),
            }),
        );
        value
    };
    release_locks(&state, connection_uuid, token);
    Ok(Json(result))
}

pub async fn runs(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let now = chrono::Utc::now().timestamp();
    let mut conn = state.pool.get()?;
    ensure_schema(&mut conn)?;
    if repository::get(&mut conn, &scope, connection_uuid)?.is_none() {
        return Err(IntegrationError::NotFound);
    }
    let consent = load_consent(&mut conn, &scope, connection_uuid)?;
    let items = list_runs(&mut conn, &scope, connection_uuid, consent.as_ref(), now)?;
    let import = load_import_view(&mut conn, &scope, connection_uuid, consent.as_ref(), now)?;
    Ok(Json(json!({ "items": items, "import": import })))
}
