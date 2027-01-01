use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use diesel::prelude::*;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::IntegrationError;
use crate::oauth;
use crate::scope::ConnectionScope;
use crate::state::IntegrationState;

#[derive(diesel::QueryableByName)]
struct ExpiringConnection {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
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
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    configuration: Value,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    credential_version: i64,
}

const TICK_SECONDS: u64 = 600;

#[derive(diesel::QueryableByName)]
struct LockRow {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    locked: bool,
}

fn lock_key(connection_id: Uuid) -> i64 {
    let bytes = connection_id.as_bytes();
    i64::from_be_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ])
}

fn refresh_still_authorized(
    state: &IntegrationState,
    row: &ExpiringConnection,
) -> bool {
    let Ok(mut conn) = state.pool.get() else {
        return false;
    };
    let feed_flag = row
        .configuration
        .get("banking_feed")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if crate::banking_core::is_banking_provider(&row.provider_slug) || feed_flag {
        let now = chrono::Utc::now().timestamp();
        let binding = crate::banking_core::WorkspaceBinding {
            org_id: row.org_id.to_string(),
            branch_id: row.branch_id.to_string(),
            bot_id: row.bot_id.to_string(),
            owner_user_id: row.owner_user_id.to_string(),
        };
        match crate::banking::active_consent_for_connection(&mut conn, row.id, now) {
            Ok(Some(consent)) if consent.authorize_use(&binding, now).is_ok() => {}
            _ => return false,
        }
    }
    #[derive(diesel::QueryableByName)]
    struct StatusRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
    }
    let status: Option<StatusRow> = diesel::sql_query(
        "SELECT status FROM integration_connections \
         WHERE id = $1 AND org_id = $2 AND branch_id = $3 AND bot_id = $4 AND owner_user_id = $5 \
         LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(row.id)
    .bind::<diesel::sql_types::Uuid, _>(row.org_id)
    .bind::<diesel::sql_types::Uuid, _>(row.branch_id)
    .bind::<diesel::sql_types::Uuid, _>(row.bot_id)
    .bind::<diesel::sql_types::Uuid, _>(row.owner_user_id)
    .get_result(&mut conn)
    .optional()
    .ok()
    .flatten();
    status
        .map(|value| value.status == "active")
        .unwrap_or(false)
}

fn refresh_url(slug: &str) -> Option<&'static str> {
    oauth::provider_config(slug).map(|config| config.token_url)
}

fn basic_client_auth(slug: &str) -> bool {
    oauth::provider_config(slug)
        .map(|config| config.basic_client_auth)
        .unwrap_or(false)
}

fn mark_renewal_required(state: &IntegrationState, row: &ExpiringConnection) {
    if let Ok(mut conn) = state.pool.get() {
        if let Err(error) = diesel::sql_query(
            "UPDATE integration_connections \
             SET status = 'expired', last_error_code = 'renewal_required', updated_at = NOW() \
             WHERE id = $1 AND org_id = $2 AND branch_id = $3 AND bot_id = $4 AND owner_user_id = $5",
        )
        .bind::<diesel::sql_types::Uuid, _>(row.id)
        .bind::<diesel::sql_types::Uuid, _>(row.org_id)
        .bind::<diesel::sql_types::Uuid, _>(row.branch_id)
        .bind::<diesel::sql_types::Uuid, _>(row.bot_id)
        .bind::<diesel::sql_types::Uuid, _>(row.owner_user_id)
        .execute(&mut conn)
        {
            log::warn!("could not mark connection {} expired: {error:?}", row.id);
        }
        if let Err(error) = diesel::sql_query(
            "UPDATE banking_consents \
             SET status = 'expired', updated_at = NOW() \
             WHERE connection_id = $1 AND org_id = $2 AND branch_id = $3 AND bot_id = $4 \
               AND owner_user_id = $5 AND status = 'active'",
        )
        .bind::<diesel::sql_types::Uuid, _>(row.id)
        .bind::<diesel::sql_types::Uuid, _>(row.org_id)
        .bind::<diesel::sql_types::Uuid, _>(row.branch_id)
        .bind::<diesel::sql_types::Uuid, _>(row.bot_id)
        .bind::<diesel::sql_types::Uuid, _>(row.owner_user_id)
        .execute(&mut conn)
        {
            log::warn!("could not expire banking consent for {}: {error:?}", row.id);
        }
    }
}

async fn refresh_one(
    http: &reqwest::Client,
    state: &IntegrationState,
    row: &ExpiringConnection,
) -> Result<Option<i64>, IntegrationError> {
    let mut lock_conn = state.pool.get()?;
    let key = lock_key(row.id);
    let locked = diesel::sql_query("SELECT pg_try_advisory_lock($1) AS locked")
        .bind::<diesel::sql_types::BigInt, _>(key)
        .get_result::<LockRow>(&mut lock_conn)
        .ok()
        .map(|value| value.locked)
        .unwrap_or(false);
    if !locked {
        return Ok(None);
    }
    let result = refresh_one_locked(http, state, row).await;
    let _ = diesel::sql_query("SELECT pg_advisory_unlock($1)")
        .bind::<diesel::sql_types::BigInt, _>(key)
        .execute(&mut lock_conn);
    result
}

fn refresh_target(
    state: &IntegrationState,
    scope: &ConnectionScope,
    row: &ExpiringConnection,
) -> Result<crate::rows::ConnectionRow, IntegrationError> {
    use crate::repository::{get_with_access, CredentialAccess};
    let mut conn = state.pool.get()?;
    get_with_access(&mut conn, scope, row.id, false, CredentialAccess::Manage)?
        .filter(|current| current.status == "active" && current.configuration == row.configuration)
        .ok_or(IntegrationError::NotFound)
}

async fn store_refresh(
    state: &IntegrationState,
    scope: &ConnectionScope,
    row: &ExpiringConnection,
    previous: &crate::rows::ConnectionRow,
    next: &Value,
) -> Result<(), IntegrationError> {
    let current = refresh_target(state, scope, row)?;
    if current.vault_path != previous.vault_path || current.credential_version != previous.credential_version {
        return Err(IntegrationError::Conflict);
    }
    if let Some(id) = crate::credential_ref::checked_vault_item_id(&current.configuration)? {
        state.vault.store_at(&current.vault_path, next).await?;
        let mut conn = state.pool.get()?;
        crate::credential_store::rotate_referenced_vault_item(
            &mut conn, scope.org_id, id, scope.owner_user_id(), None,
            json!({"source": "oauth_refresh", "connection_id": row.id}),
        )?.ok_or(IntegrationError::NotFound)?;
    } else {
        state.vault.store(scope, row.id, next).await?;
    }
    Ok(())
}

async fn refresh_one_locked(
    http: &reqwest::Client,
    state: &IntegrationState,
    row: &ExpiringConnection,
) -> Result<Option<i64>, IntegrationError> {
    if !refresh_still_authorized(state, row) {
        log::info!(
            "token refresh skipped for {} connection {}: consent or connection is not active",
            row.provider_slug,
            row.id
        );
        return Ok(None);
    }
    let vault = &state.vault;
    let Some(token_url) = refresh_url(&row.provider_slug) else {
        return Ok(None);
    };
    let scope = ConnectionScope {
        user_id: row.owner_user_id,
        org_id: row.org_id,
        branch_id: row.branch_id,
        bot_id: row.bot_id,
    };
    let current = refresh_target(state, &scope, row)?;
    let envelope = vault.load_strict(&current.vault_path).await?;
    if row.provider_slug.eq_ignore_ascii_case("threads") {
        let access_token = envelope
            .get("token")
            .or_else(|| envelope.get("access_token"))
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .ok_or(IntegrationError::NotFound)?;
        let (next_token, expires_in) =
            crate::providers::threads::connection::refresh_long_lived_token(http, access_token)
                .await?;
        if !refresh_still_authorized(state, row) {
            log::info!(
                "token refresh discarded for threads connection {}: connection is not active",
                row.id
            );
            return Ok(None);
        }
        let mut next = envelope.clone();
        if let Some(object) = next.as_object_mut() {
            object.insert("token".to_string(), Value::String(next_token));
            object.remove("access_token");
        } else {
            next = json!({ "token": next_token });
        }
        store_refresh(state, &scope, row, &current, &next).await?;
        return Ok(expires_in);
    }
    let refresh_token = envelope
        .get("refresh_token")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or(IntegrationError::NotFound)?
        .to_string();

    let client = vault
        .load_oauth_client(
            row.org_id,
            row.branch_id,
            row.bot_id,
            &row.provider_slug,
        )
        .await?
        .0;
    log::debug!(
        "token refresh: {} client loaded",
        row.provider_slug
    );
    let client_id = client
        .get("client_id")
        .and_then(Value::as_str)
        .ok_or(IntegrationError::NotFound)?
        .to_string();
    let client_secret = client
        .get("client_secret")
        .and_then(Value::as_str)
        .ok_or(IntegrationError::NotFound)?
        .to_string();

    let mut form: Vec<(&str, String)> = vec![
        ("grant_type", "refresh_token".to_string()),
        ("refresh_token", refresh_token.clone()),
    ];
    if !row.provider_slug.eq_ignore_ascii_case("reddit") {
        form.push(("client_id", client_id.clone()));
        form.push(("client_secret", client_secret.clone()));
    }
    let mut outgoing = http.post(token_url).form(&form);
    if basic_client_auth(&row.provider_slug) {
        let basic =
            base64::engine::general_purpose::STANDARD.encode(format!("{client_id}:{client_secret}"));
        outgoing = outgoing.header("authorization", format!("Basic {basic}"));
    }
    if row.provider_slug.eq_ignore_ascii_case("reddit") {
        outgoing = outgoing.header("user-agent", botchannels::reddit::DEFAULT_USER_AGENT);
    }
    let response = outgoing.send().await.map_err(|error| {
        log::warn!("token refresh request failed for {}: {error}", row.provider_slug);
        IntegrationError::VaultUnavailable
    })?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        log::warn!("token refresh returned {status} for {}", row.provider_slug);
        if matches!(status.as_u16(), 400 | 401 | 403)
            && crate::banking_core::is_banking_provider(&row.provider_slug)
        {
            mark_renewal_required(state, row);
        }
        return Err(IntegrationError::VaultUnavailable);
    }
    let access_token = body
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or(IntegrationError::VaultUnavailable)?
        .to_string();
    let rotated = body
        .get("refresh_token")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or(refresh_token);
    let expires_in = body.get("expires_in").and_then(Value::as_i64);

    let mut next = json!({ "token": access_token, "refresh_token": rotated });
    if let Some(id_token) = body.get("id_token") {
        next["id_token"] = id_token.clone();
    }
    // A revocation or expiry that landed while the provider call was in
    // flight blocks the store; stale refreshed credentials are discarded.
    if !refresh_still_authorized(state, row) {
        log::info!(
            "token refresh discarded for {} connection {}: consent was revoked",
            row.provider_slug,
            row.id
        );
        return Ok(None);
    }
    store_refresh(state, &scope, row, &current, &next).await?;
    Ok(expires_in)
}

async fn run_tick(state: &IntegrationState) {
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("token refresh tick skipped, pool unavailable: {error}");
            return;
        }
    };
    let rows: Vec<ExpiringConnection> = diesel::sql_query(
        "SELECT id, org_id, branch_id, bot_id, owner_user_id, provider_slug, \
                configuration, credential_version \
         FROM integration_connections \
         WHERE auth_kind = 'oauth2' AND status = 'active' \
           AND expires_at IS NOT NULL \
           AND expires_at < NOW() + INTERVAL '2 hours'",
    )
    .load(&mut conn)
    .unwrap_or_else(|error| {
        log::warn!("token refresh due query failed: {error:?}");
        Vec::new()
    });
    drop(conn);
    if rows.is_empty() {
        return;
    }
    let http = match reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
    {
        Ok(client) => client,
        Err(_) => return,
    };
    for row in rows {
        match refresh_one(&http, &state, &row).await {
            Ok(Some(expires_in)) => {
                if let Ok(mut conn) = state.pool.get() {
                    diesel::sql_query(
                        "UPDATE integration_connections \
                         SET expires_at = NOW() + ($2 || ' seconds')::interval, \
                             last_refreshed_at = NOW(), credential_version = credential_version + 1, \
                             last_error_code = NULL \
                         WHERE id = $1 AND status = 'active' AND credential_version = $3",
                    )
                    .bind::<diesel::sql_types::Uuid, _>(row.id)
                    .bind::<diesel::sql_types::Text, _>(expires_in.to_string())
                    .bind::<diesel::sql_types::BigInt, _>(row.credential_version)
                    .execute(&mut conn)
                    .ok();
                }
                log::info!("token refreshed for {} connection {}", row.provider_slug, row.id);
            }
            Ok(None) => {}
            Err(error) => {
                log::warn!("token refresh failed for {} ({}): {:?}", row.provider_slug, row.id, error);
            }
        }
    }
}

/// Spawns the background token refresher keeping OAuth2 connections usable.
pub fn spawn(state: Arc<IntegrationState>) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(TICK_SECONDS));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            run_tick(&state).await;
        }
    });
    log::info!("integration token refresher started");
}
