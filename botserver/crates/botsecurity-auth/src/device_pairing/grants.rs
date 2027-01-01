//! Paired-device grants, scoped relay tokens and revocation checks.
use chrono::{DateTime, Duration, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Bool, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use diesel::OptionalExtension;
use serde_json::{json, Value};
use uuid::Uuid;
use super::postgres::{hash_token, DeviceGrant, IssuedToken, RelayTokens, ValidatedToken};
use super::{
    generate_scoped_token, DeviceMetadata, PairingError, PairingKind, LOGIN_DEVICE_TOKEN_TTL_SECS,
    RELAY_REFRESH_TTL_SECS, RELAY_TOKEN_TTL_SECS, SCOPE_LOGIN, SCOPE_RELAY, SCOPE_RELAY_REFRESH,
};
#[derive(QueryableByName)]
struct GrantRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pairing_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    purpose: String,
    #[diesel(sql_type = Nullable<Text>)]
    device_label: Option<String>,
    #[diesel(sql_type = Jsonb)]
    scopes: Value,
    #[diesel(sql_type = Text)]
    platform: String,
    #[diesel(sql_type = Text)]
    user_agent: String,
    #[diesel(sql_type = Text)]
    ip_address: String,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    last_seen_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    expires_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    refresh_expires_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    revoked_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    active_tokens: i64,
}
#[derive(QueryableByName)]
struct PurposeRow {
    #[diesel(sql_type = Text)]
    purpose: String,
}
#[derive(QueryableByName)]
struct RevokedRow {
    #[diesel(sql_type = Bool)]
    revoked: bool,
}
/// Human-readable label stored on the paired-device grant.
pub fn device_label(metadata: &DeviceMetadata) -> String {
    if !metadata.device_name.is_empty() {
        metadata.device_name.clone()
    } else if !metadata.platform.is_empty() {
        metadata.platform.clone()
    } else {
        "Paired device".to_string()
    }
}
fn insert_grant(
    conn: &mut PgConnection,
    user_id: Uuid,
    pairing_id: Uuid,
    purpose: PairingKind,
    token_hash: &str,
    refresh_hash: Option<&str>,
    scopes: &Value,
    expires_at: Option<DateTime<Utc>>,
    refresh_expires_at: Option<DateTime<Utc>>,
    metadata: &DeviceMetadata,
) -> Result<Uuid, PairingError> {
    let id = Uuid::new_v4();
    let label = device_label(metadata);
    diesel::sql_query(
        "INSERT INTO auth_device_grants \
         (id, user_id, pairing_id, purpose, device_label, token_hash, refresh_token_hash, \
          scopes, expires_at, refresh_expires_at, platform, user_agent, ip_address, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, NOW())",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(user_id)
    .bind::<SqlUuid, _>(pairing_id)
    .bind::<Text, _>(purpose.as_str())
    .bind::<Text, _>(&label)
    .bind::<Text, _>(token_hash)
    .bind::<Nullable<Text>, _>(refresh_hash)
    .bind::<Jsonb, _>(scopes)
    .bind::<Nullable<Timestamptz>, _>(expires_at)
    .bind::<Nullable<Timestamptz>, _>(refresh_expires_at)
    .bind::<Text, _>(&metadata.platform)
    .bind::<Text, _>(&metadata.user_agent)
    .bind::<Text, _>(&metadata.ip_address)
    .execute(conn)?;
    Ok(id)
}
/// Issues a device-scoped login token (prefix `gb_dev_`) bound to one grant.
pub fn issue_login_token(
    conn: &mut PgConnection,
    user_id: Uuid,
    pairing_id: Uuid,
    metadata: &DeviceMetadata,
) -> Result<IssuedToken, PairingError> {
    let token = generate_scoped_token(SCOPE_LOGIN);
    let expires_at = Utc::now() + Duration::seconds(LOGIN_DEVICE_TOKEN_TTL_SECS);
    let grant_id = insert_grant(
        conn,
        user_id,
        pairing_id,
        PairingKind::Login,
        &hash_token(&token),
        None,
        &json!(["login-session"]),
        Some(expires_at),
        None,
        metadata,
    )?;
    Ok(IssuedToken {
        token,
        expires_at,
        expires_in: LOGIN_DEVICE_TOKEN_TTL_SECS,
        grant_id,
    })
}
/// Issues the Free AI relay access + rotating refresh token pair for a device.
pub fn issue_relay_tokens(
    conn: &mut PgConnection,
    user_id: Uuid,
    pairing_id: Uuid,
    metadata: &DeviceMetadata,
) -> Result<RelayTokens, PairingError> {
    let now = Utc::now();
    let access_token = generate_scoped_token(SCOPE_RELAY);
    let refresh_token = generate_scoped_token(SCOPE_RELAY_REFRESH);
    let access_expires = now + Duration::seconds(RELAY_TOKEN_TTL_SECS);
    let refresh_expires = now + Duration::seconds(RELAY_REFRESH_TTL_SECS);
    let grant_id = insert_grant(
        conn,
        user_id,
        pairing_id,
        PairingKind::FreeAi,
        &hash_token(&access_token),
        Some(&hash_token(&refresh_token)),
        &json!([SCOPE_RELAY, SCOPE_RELAY_REFRESH]),
        Some(access_expires),
        Some(refresh_expires),
        metadata,
    )?;
    Ok(RelayTokens {
        access: IssuedToken {
            token: access_token,
            expires_at: access_expires,
            expires_in: RELAY_TOKEN_TTL_SECS,
            grant_id,
        },
        refresh: IssuedToken {
            token: refresh_token,
            expires_at: refresh_expires,
            expires_in: RELAY_REFRESH_TTL_SECS,
            grant_id,
        },
        grant_id,
    })
}
/// Generic scoped-token issuer retained for callers that only need one token.
pub fn issue_token(
    conn: &mut PgConnection,
    user_id: Uuid,
    pairing_id: Uuid,
    scope: &str,
    ttl_secs: i64,
) -> Result<IssuedToken, PairingError> {
    let metadata = DeviceMetadata::default();
    if scope == SCOPE_LOGIN {
        let mut issued = issue_login_token(conn, user_id, pairing_id, &metadata)?;
        issued.expires_in = ttl_secs;
        return Ok(issued);
    }
    let token = generate_scoped_token(scope);
    let expires_at = Utc::now() + Duration::seconds(ttl_secs);
    let grant_id = insert_grant(
        conn,
        user_id,
        pairing_id,
        PairingKind::FreeAi,
        &hash_token(&token),
        None,
        &json!([scope]),
        Some(expires_at),
        None,
        &metadata,
    )?;
    Ok(IssuedToken {
        token,
        expires_at,
        expires_in: ttl_secs,
        grant_id,
    })
}
/// Compatibility helper for recording an already-issued grant token.
pub fn record_grant(
    conn: &mut PgConnection,
    user_id: Uuid,
    pairing_id: Uuid,
    kind: PairingKind,
    token: &str,
    device_label: Option<&str>,
) -> Result<Uuid, String> {
    let metadata = DeviceMetadata::new(device_label, None, None, None);
    let scopes = match kind {
        PairingKind::Login => json!(["login-session"]),
        PairingKind::FreeAi => json!([SCOPE_RELAY]),
    };
    insert_grant(
        conn,
        user_id,
        pairing_id,
        kind,
        &hash_token(token),
        None,
        &scopes,
        None,
        None,
        &metadata,
    )
    .map_err(|error| format!("device grant insert: {}", error.code()))
}
/// Validates a token against its device grant and updates `last_seen_at`.
pub fn validate_token(
    conn: &mut PgConnection,
    token: &str,
    expected_scope: &str,
) -> Result<ValidatedToken, PairingError> {
    if token.trim().is_empty() {
        return Err(PairingError::Invalid);
    }
    let purpose = if expected_scope == SCOPE_LOGIN {
        "login"
    } else {
        "free-ai"
    };
    let token_hash = hash_token(token.trim());
    let row = diesel::sql_query(
        "SELECT g.user_id, g.id AS device_id, $2::text AS scope, \
                COALESCE(g.device_label, '')::text AS label, \
                COALESCE(g.platform, '')::text AS platform \
           FROM auth_device_grants g \
          WHERE g.token_hash = $1 AND g.purpose = $3 AND g.revoked_at IS NULL \
            AND (g.expires_at IS NULL OR g.expires_at > NOW()) \
          LIMIT 1",
    )
    .bind::<Text, _>(&token_hash)
    .bind::<Text, _>(expected_scope)
    .bind::<Text, _>(purpose)
    .get_result::<ValidatedToken>(conn)
    .optional()?
    .ok_or(PairingError::Invalid)?;
    diesel::sql_query("UPDATE auth_device_grants SET last_seen_at = NOW() WHERE id = $1")
        .bind::<SqlUuid, _>(row.device_id)
        .execute(conn)?;
    Ok(row)
}
/// Validates a Free AI relay access token for `/ws/free-router`.
pub fn validate_relay_token(
    conn: &mut PgConnection,
    token: &str,
) -> Result<ValidatedToken, PairingError> {
    let _ = super::postgres::cleanup_expired(conn);
    validate_token(conn, token, SCOPE_RELAY)
}
/// Rotates a single-use Free AI refresh token into a new access/refresh pair.
pub fn refresh_relay_tokens(
    conn: &mut PgConnection,
    refresh_token: &str,
) -> Result<(ValidatedToken, RelayTokens), PairingError> {
    let trimmed = refresh_token.trim();
    if trimmed.is_empty() {
        return Err(PairingError::Invalid);
    }
    let token_hash = hash_token(trimmed);
    conn.transaction::<(ValidatedToken, RelayTokens), PairingError, _>(|tx| {
        let row = diesel::sql_query(
            "SELECT g.user_id, g.id AS device_id, 'free-ai-relay'::text AS scope, \
                    COALESCE(g.device_label, '')::text AS label, \
                    COALESCE(g.platform, '')::text AS platform \
               FROM auth_device_grants g \
              WHERE g.refresh_token_hash = $1 AND g.purpose = 'free-ai' \
                AND g.revoked_at IS NULL \
                AND (g.refresh_expires_at IS NULL OR g.refresh_expires_at > NOW()) \
              LIMIT 1 FOR UPDATE",
        )
        .bind::<Text, _>(&token_hash)
        .get_result::<ValidatedToken>(tx)
        .optional()?
        .ok_or(PairingError::Invalid)?;
        let now = Utc::now();
        let access_token = generate_scoped_token(SCOPE_RELAY);
        let refresh_token = generate_scoped_token(SCOPE_RELAY_REFRESH);
        let access_expires = now + Duration::seconds(RELAY_TOKEN_TTL_SECS);
        let refresh_expires = now + Duration::seconds(RELAY_REFRESH_TTL_SECS);
        diesel::sql_query(
            "UPDATE auth_device_grants \
                SET token_hash = $2, refresh_token_hash = $3, \
                    expires_at = $4, refresh_expires_at = $5, last_seen_at = NOW() \
              WHERE id = $1",
        )
        .bind::<SqlUuid, _>(row.device_id)
        .bind::<Text, _>(hash_token(&access_token))
        .bind::<Text, _>(hash_token(&refresh_token))
        .bind::<Timestamptz, _>(access_expires)
        .bind::<Timestamptz, _>(refresh_expires)
        .execute(tx)?;
        let tokens = RelayTokens {
            grant_id: row.device_id,
            access: IssuedToken {
                token: access_token,
                expires_at: access_expires,
                expires_in: RELAY_TOKEN_TTL_SECS,
                grant_id: row.device_id,
            },
            refresh: IssuedToken {
                token: refresh_token,
                expires_at: refresh_expires,
                expires_in: RELAY_REFRESH_TTL_SECS,
                grant_id: row.device_id,
            },
        };
        Ok((row, tokens))
    })
}
/// Lists paired-device grants for one account (including revoked rows).
pub fn list_grants(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> Result<Vec<DeviceGrant>, String> {
    let _ = super::postgres::cleanup_expired(conn);
    let rows = diesel::sql_query(
        "SELECT id, pairing_id, purpose::text AS purpose, device_label, scopes, \
                COALESCE(platform, '')::text AS platform, \
                COALESCE(user_agent, '')::text AS user_agent, \
                COALESCE(ip_address, '')::text AS ip_address, \
                created_at, last_seen_at, expires_at, refresh_expires_at, revoked_at, \
                CASE WHEN revoked_at IS NULL AND (expires_at IS NULL OR expires_at > NOW() \
                     OR (refresh_expires_at IS NOT NULL AND refresh_expires_at > NOW())) \
                     THEN 1::bigint ELSE 0::bigint END AS active_tokens \
           FROM auth_device_grants WHERE user_id = $1 \
          ORDER BY created_at DESC LIMIT 100",
    )
    .bind::<SqlUuid, _>(user_id)
    .load::<GrantRow>(conn)
    .map_err(|error| format!("device grant list: {error}"))?;
    Ok(rows
        .into_iter()
        .map(|row| DeviceGrant {
            id: row.id,
            pairing_id: row.pairing_id,
            purpose: row.purpose,
            device_label: row.device_label,
            scopes: row.scopes,
            platform: row.platform,
            user_agent: row.user_agent,
            ip_address: row.ip_address,
            created_at: row.created_at,
            last_seen_at: row.last_seen_at,
            expires_at: row.expires_at,
            refresh_expires_at: row.refresh_expires_at,
            revoked_at: row.revoked_at,
            active_tokens: row.active_tokens,
        })
        .collect())
}
/// Revokes one grant (and sibling grants for the same request) owned by user.
pub fn revoke_grant(
    conn: &mut PgConnection,
    user_id: Uuid,
    grant_id: Uuid,
) -> Result<Option<String>, PairingError> {
    conn.transaction::<Option<String>, PairingError, _>(|tx| {
        let row = diesel::sql_query(
            "SELECT purpose::text AS purpose FROM auth_device_grants \
              WHERE id = $1 AND user_id = $2 LIMIT 1 FOR UPDATE",
        )
        .bind::<SqlUuid, _>(grant_id)
        .bind::<SqlUuid, _>(user_id)
        .get_result::<PurposeRow>(tx)
        .optional()?;
        let Some(row) = row else {
            return Ok(None);
        };
        diesel::sql_query(
            "UPDATE auth_device_grants SET revoked_at = COALESCE(revoked_at, NOW()) \
              WHERE user_id = $1 AND revoked_at IS NULL \
                AND (id = $2 OR pairing_id = (SELECT pairing_id FROM auth_device_grants \
                     WHERE id = $2 AND user_id = $1))",
        )
        .bind::<SqlUuid, _>(user_id)
        .bind::<SqlUuid, _>(grant_id)
        .execute(tx)?;
        Ok(Some(row.purpose))
    })
}
/// Revokes all active grants for a user (optionally scoped to one purpose).
pub fn revoke_grants(
    conn: &mut PgConnection,
    user_id: Uuid,
    kind: Option<PairingKind>,
) -> Result<usize, PairingError> {
    let purpose = kind.map(PairingKind::as_str).unwrap_or("");
    let updated = diesel::sql_query(
        "UPDATE auth_device_grants SET revoked_at = NOW() \
          WHERE user_id = $1 AND revoked_at IS NULL AND ($2 = '' OR purpose = $2)",
    )
    .bind::<SqlUuid, _>(user_id)
    .bind::<Text, _>(purpose)
    .execute(conn)?;
    Ok(updated)
}
/// True when a token belongs to a grant that was revoked or expired.
pub fn grant_is_revoked(conn: &mut PgConnection, token_hash: &str) -> Result<bool, String> {
    let row = diesel::sql_query(
        "SELECT EXISTS( \
            SELECT 1 FROM auth_device_grants \
             WHERE token_hash = $1 \
               AND (revoked_at IS NOT NULL OR (expires_at IS NOT NULL AND expires_at <= NOW())) \
         ) AS revoked",
    )
    .bind::<Text, _>(token_hash)
    .get_result::<RevokedRow>(conn)
    .optional()
    .map_err(|error| format!("device grant revocation lookup: {error}"))?;
    Ok(row.is_some_and(|row| row.revoked))
}
/// Update last_seen_at for a paired device when it reconnects.
pub fn touch_grant(conn: &mut PgConnection, token_hash: &str) {
    let _ = diesel::sql_query(
        "UPDATE auth_device_grants SET last_seen_at = NOW() \
          WHERE token_hash = $1 AND revoked_at IS NULL",
    )
    .bind::<Text, _>(token_hash)
    .execute(conn);
}
