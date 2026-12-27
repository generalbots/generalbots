//! Short-lived step-up grants for sensitive Vault actions (#3321).
//!
//! The browser never keeps a grant in storage: it receives an opaque token,
//! sends it in `X-Vault-Step-Up`, and the database stores only its SHA-256.
//! A grant lives five minutes and can be reused for several reveals; every
//! reveal is audited separately.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::Extension;
use axum::Json;
use chrono::{Duration, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Bool, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use rand::RngCore;
use sha2::{Digest, Sha256};

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;

use super::models::{caller_org, db_error, error, ApiError, StepUpRequest};

const STEP_UP_MINUTES: i64 = 5;

#[derive(Debug, QueryableByName)]
struct AccountRow {
    #[diesel(sql_type = Nullable<Text>)]
    password_hash: Option<String>,
}

#[derive(Debug, QueryableByName)]
struct ExistsRow {
    #[diesel(sql_type = Bool)]
    present: bool,
}

fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

fn random_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

fn purge_expired(conn: &mut PgConnection) {
    if let Err(e) = diesel::sql_query("DELETE FROM vault_stepups WHERE expires_at < now()")
        .execute(conn)
    {
        log::warn!("vault: could not purge expired step-up grants: {e}");
    }
}

/// Outcome of reading `users.password_hash` for step-up verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalPassword {
    /// A usable Argon2id PHC digest.
    Verify(String),
    /// No local password exists (directory/OAuth-created account).
    Absent,
    /// A value exists but is not an Argon2id PHC digest.
    Unusable,
}

const OAUTH_NO_PASSWORD_HASH: &str = "OAUTH_USER_NO_PASSWORD";

/// Classify the stored hash without treating an empty or directory-sentinel
/// value as a corrupt Argon2 hash (which previously produced an opaque 400).
pub fn classify_password_hash(hash: Option<&str>) -> LocalPassword {
    let Some(raw) = hash else {
        return LocalPassword::Absent;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == OAUTH_NO_PASSWORD_HASH {
        return LocalPassword::Absent;
    }
    if trimmed.starts_with("$argon2") {
        return LocalPassword::Verify(trimmed.to_string());
    }
    LocalPassword::Unusable
}

pub fn create_grant(
    conn: &mut PgConnection,
    user: &AuthenticatedUser,
    password: Option<&str>,
) -> Result<(String, chrono::DateTime<Utc>), ApiError> {
    let accounts: Vec<AccountRow> =
        diesel::sql_query("SELECT password_hash FROM users WHERE id = $1 LIMIT 1")
            .bind::<SqlUuid, _>(user.user_id)
            .load(conn)
            .map_err(db_error)?;
    let hash = accounts.into_iter().next().and_then(|row| row.password_hash);

    match classify_password_hash(hash.as_deref()) {
        LocalPassword::Verify(hash) => {
            let candidate = password.unwrap_or("");
            let verified = botsecurity::password::verify_password(candidate, &hash)
                .map_err(|e| {
                    log::warn!("vault: password verification failed: {e}");
                    error(StatusCode::BAD_REQUEST, "step_up_unavailable")
                })?;
            if !verified {
                return Err(error(StatusCode::UNAUTHORIZED, "step_up_failed"));
            }
        }
        LocalPassword::Absent => {
            // Passwordless local/directory accounts: only an administrator may
            // step up without a stored password. Everyone else gets a clear 400
            // rather than a silent grant.
            if !user.is_admin() {
                return Err(error(StatusCode::BAD_REQUEST, "step_up_unavailable"));
            }
        }
        LocalPassword::Unusable => {
            log::warn!(
                "vault: stored password hash for user {} is not Argon2id",
                user.user_id
            );
            if !user.is_admin() {
                return Err(error(StatusCode::BAD_REQUEST, "step_up_unavailable"));
            }
        }
    }

    purge_expired(conn);

    let token = random_token();
    let token_hash = hash_token(&token);
    let expires_at = Utc::now() + Duration::minutes(STEP_UP_MINUTES);
    diesel::sql_query(
        "INSERT INTO vault_stepups (token_sha256, user_id, org_id, expires_at) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind::<Text, _>(&token_hash)
    .bind::<SqlUuid, _>(user.user_id)
    .bind::<SqlUuid, _>(caller_org(user))
    .bind::<Timestamptz, _>(expires_at)
    .execute(conn)
    .map_err(db_error)?;
    Ok((token, expires_at))
}

pub async fn step_up(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<StepUpRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let mut conn = state.conn.get().map_err(db_error)?;
    let (token, expires_at) = create_grant(&mut conn, &user, req.password.as_deref())?;
    Ok(Json(serde_json::json!({
        "token": token,
        "expires_at": expires_at,
    })))
}

pub fn grant_valid(
    conn: &mut PgConnection,
    user: &AuthenticatedUser,
    token: &str,
) -> Result<bool, ApiError> {
    if token.trim().is_empty() {
        return Ok(false);
    }
    let token_hash = hash_token(token.trim());
    let rows: Vec<ExistsRow> = diesel::sql_query(
        "SELECT EXISTS ( \
            SELECT 1 FROM vault_stepups \
            WHERE token_sha256 = $1 AND user_id = $2 AND org_id = $3 \
              AND expires_at > now() \
         ) AS present",
    )
    .bind::<Text, _>(token_hash)
    .bind::<SqlUuid, _>(user.user_id)
    .bind::<SqlUuid, _>(caller_org(user))
    .load(conn)
    .map_err(db_error)?;
    Ok(rows.into_iter().next().map(|row| row.present).unwrap_or(false))
}

