//! PostgreSQL shared session/revocation/CSRF/rate-limit adapter (#4560).

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Text};

use botcontracts::auth::{
    RateLimitDecision, RateLimitRequest, SharedSession,
};

use crate::{begin, commit, pool_get, rollback, PgPool};

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct SessionRow {
    #[diesel(sql_type = Text)]
    session_id: String,
    #[diesel(sql_type = Text)]
    user_id: String,
    #[diesel(sql_type = Text)]
    tenant_id: String,
    #[diesel(sql_type = Text)]
    roles: String,
    #[diesel(sql_type = BigInt)]
    issued_at_ms: i64,
    #[diesel(sql_type = BigInt)]
    expires_at_ms: i64,
    #[diesel(sql_type = Integer)]
    key_version: i32,
    #[diesel(sql_type = Text)]
    email: String,
    #[diesel(sql_type = Text)]
    username: String,
}

impl SessionRow {
    fn into_session(self) -> Result<SharedSession, String> {
        let roles: Vec<String> = serde_json::from_str(&self.roles)
            .map_err(|error| format!("scale session roles parse failed: {error}"))?;
        Ok(SharedSession {
            session_id: self.session_id,
            user_id: self.user_id,
            tenant_id: self.tenant_id,
            roles,
            issued_at_ms: self.issued_at_ms,
            expires_at_ms: self.expires_at_ms,
            key_version: u32::try_from(self.key_version).unwrap_or(1),
            email: self.email,
            username: self.username,
        })
    }
}

const SESSION_COLUMNS: &str = "s.session_id, s.user_id, s.tenant_id, s.roles::text AS roles, \
     s.issued_at_ms, s.expires_at_ms, s.key_version, s.email, s.username";

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct CsrfRow {
    #[diesel(sql_type = Text)]
    token_hash: String,
    #[diesel(sql_type = BigInt)]
    expires_at_ms: i64,
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    count: i64,
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
#[allow(dead_code)]
struct RateRow {
    #[diesel(sql_type = Integer)]
    counter: i32,
    #[diesel(sql_type = BigInt)]
    expires_at_ms: i64,
}

#[derive(Clone)]
pub struct PgAuthStore {
    pool: PgPool,
}

impl PgAuthStore {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn create_session(
        &self,
        session_id: &str,
        user_id: &str,
        tenant_id: &str,
        roles: Vec<String>,
        now_ms: i64,
        ttl_ms: i64,
    ) -> Result<SharedSession, String> {
        self.create_identity_session(
            session_id, user_id, tenant_id, roles, "", "", now_ms, ttl_ms,
        )
    }

    pub fn create_identity_session(
        &self,
        session_id: &str,
        user_id: &str,
        tenant_id: &str,
        roles: Vec<String>,
        email: &str,
        username: &str,
        now_ms: i64,
        ttl_ms: i64,
    ) -> Result<SharedSession, String> {
        if session_id.trim().is_empty()
            || user_id.trim().is_empty()
            || tenant_id.trim().is_empty()
            || roles.is_empty()
            || ttl_ms <= 0
        {
            return Err("session id, user, tenant, role and positive ttl required".to_string());
        }
        let mut conn = pool_get(&self.pool)?;
        let key_version = self.required_key_version(&mut conn)?;
        let expires_at_ms = now_ms.saturating_add(ttl_ms);
        let roles_json = serde_json::to_string(&roles)
            .map_err(|error| format!("session roles json: {error}"))?;
        diesel::sql_query(
            "INSERT INTO scale_sessions \
             (session_id, user_id, tenant_id, roles, issued_at_ms, expires_at_ms, key_version, email, username) \
             VALUES ($1, $2, $3, $4::jsonb, $5, $6, $7, $8, $9) \
             ON CONFLICT (session_id) DO UPDATE SET \
               user_id = EXCLUDED.user_id, tenant_id = EXCLUDED.tenant_id, \
               roles = EXCLUDED.roles, issued_at_ms = EXCLUDED.issued_at_ms, \
               expires_at_ms = EXCLUDED.expires_at_ms, key_version = EXCLUDED.key_version, \
               email = EXCLUDED.email, username = EXCLUDED.username",
        )
        .bind::<Text, _>(session_id)
        .bind::<Text, _>(user_id)
        .bind::<Text, _>(tenant_id)
        .bind::<Text, _>(roles_json)
        .bind::<BigInt, _>(now_ms)
        .bind::<BigInt, _>(expires_at_ms)
        .bind::<Integer, _>(key_version)
        .bind::<Text, _>(email)
        .bind::<Text, _>(username)
        .execute(&mut conn)
        .map_err(|error| format!("scale session create failed: {error}"))?;
        Ok(SharedSession {
            session_id: session_id.to_string(),
            user_id: user_id.to_string(),
            tenant_id: tenant_id.to_string(),
            roles,
            issued_at_ms: now_ms,
            expires_at_ms,
            key_version: u32::try_from(key_version).unwrap_or(1),
            email: email.to_string(),
            username: username.to_string(),
        })
    }

    fn required_key_version(&self, conn: &mut PgConnection) -> Result<i32, String> {
        #[derive(QueryableByName)]
        #[diesel(check_for_backend(diesel::pg::Pg))]
        struct KeyRow {
            #[diesel(sql_type = Integer)]
            version: i32,
        }
        let row = diesel::sql_query(
            "SELECT version FROM scale_auth_keys WHERE required = TRUE \
             ORDER BY version DESC LIMIT 1",
        )
        .get_result::<KeyRow>(conn);
        match row {
            Ok(row) => Ok(row.version),
            Err(diesel::result::Error::NotFound) => Ok(1),
            Err(error) => Err(format!("scale auth key lookup failed: {error}")),
        }
    }

    pub fn validate_session(
        &self,
        session_id: &str,
        tenant_id: &str,
        now_ms: i64,
    ) -> Result<SharedSession, String> {
        let session = self.lookup_session(session_id, now_ms)?;
        if session.tenant_id.as_str() != tenant_id {
            return Err("session tenant mismatch".to_string());
        }
        Ok(session)
    }

    /// Resolve an active, non-revoked, accepted-key session from any replica.
    pub fn lookup_session(
        &self,
        session_id: &str,
        now_ms: i64,
    ) -> Result<SharedSession, String> {
        let mut conn = pool_get(&self.pool)?;
        let revoked = diesel::sql_query(
            "SELECT COUNT(*)::bigint AS count FROM scale_revocations \
             WHERE token_id = $1 AND expires_at_ms > $2",
        )
        .bind::<Text, _>(session_id)
        .bind::<BigInt, _>(now_ms)
        .get_result::<CountRow>(&mut conn)
        .map_err(|error| format!("scale revocation lookup failed: {error}"))?
        .count;
        if revoked > 0 {
            return Err("session revoked".to_string());
        }
        let row = diesel::sql_query(format!(
            "SELECT {SESSION_COLUMNS} \
             FROM scale_sessions s \
             JOIN scale_auth_keys k ON k.version = s.key_version AND k.accepted = TRUE \
             WHERE s.session_id = $1 AND s.expires_at_ms > $2 \
             LIMIT 1"
        ))
        .bind::<Text, _>(session_id)
        .bind::<BigInt, _>(now_ms)
        .get_result::<SessionRow>(&mut conn);
        match row {
            Ok(row) => row.into_session(),
            Err(diesel::result::Error::NotFound) => {
                Err("invalid, expired, revoked or stale-key session".to_string())
            }
            Err(error) => Err(format!("scale session lookup failed: {error}")),
        }
    }

    pub fn revoke_session(
        &self,
        session_id: &str,
        tenant_id: &str,
        now_ms: i64,
    ) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        begin(&mut conn)?;
        let result = (|| -> Result<(), String> {
            diesel::sql_query(
                "INSERT INTO scale_revocations (token_id, tenant_id, expires_at_ms, revoked_at_ms) \
                 SELECT $1, $2, COALESCE(MAX(expires_at_ms), $3), $3 \
                 FROM scale_sessions WHERE session_id = $1 \
                 ON CONFLICT (token_id) DO UPDATE SET revoked_at_ms = EXCLUDED.revoked_at_ms",
            )
            .bind::<Text, _>(session_id)
            .bind::<Text, _>(tenant_id)
            .bind::<BigInt, _>(now_ms)
            .execute(&mut conn)
            .map_err(|error| format!("scale revocation insert failed: {error}"))?;
            diesel::sql_query("DELETE FROM scale_sessions WHERE session_id = $1")
                .bind::<Text, _>(session_id)
                .execute(&mut conn)
                .map_err(|error| format!("scale session delete failed: {error}"))?;
            diesel::sql_query("DELETE FROM scale_csrf_tokens WHERE session_id = $1")
                .bind::<Text, _>(session_id)
                .execute(&mut conn)
                .map_err(|error| format!("scale csrf delete failed: {error}"))?;
            Ok(())
        })();
        match result {
            Ok(()) => commit(&mut conn),
            Err(error) => {
                rollback(&mut conn);
                Err(error)
            }
        }
    }

    /// Revoke a session by token id when the caller does not know its tenant
    /// (for example logout during a cache miss).
    pub fn revoke_any_session(&self, session_id: &str, now_ms: i64) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        begin(&mut conn)?;
        let result = (|| -> Result<(), String> {
            diesel::sql_query(
                "INSERT INTO scale_revocations (token_id, tenant_id, expires_at_ms, revoked_at_ms) \
                 SELECT $1, COALESCE((SELECT tenant_id FROM scale_sessions WHERE session_id = $1), 'unknown'), \
                        COALESCE((SELECT MAX(expires_at_ms) FROM scale_sessions WHERE session_id = $1), $2), $2 \
                 ON CONFLICT (token_id) DO UPDATE SET revoked_at_ms = EXCLUDED.revoked_at_ms",
            )
            .bind::<Text, _>(session_id)
            .bind::<BigInt, _>(now_ms)
            .execute(&mut conn)
            .map_err(|error| format!("scale revocation insert failed: {error}"))?;
            diesel::sql_query("DELETE FROM scale_sessions WHERE session_id = $1")
                .bind::<Text, _>(session_id)
                .execute(&mut conn)
                .map_err(|error| format!("scale session delete failed: {error}"))?;
            diesel::sql_query("DELETE FROM scale_csrf_tokens WHERE session_id = $1")
                .bind::<Text, _>(session_id)
                .execute(&mut conn)
                .map_err(|error| format!("scale csrf delete failed: {error}"))?;
            Ok(())
        })();
        match result {
            Ok(()) => commit(&mut conn),
            Err(error) => {
                rollback(&mut conn);
                Err(error)
            }
        }
    }

    pub fn issue_csrf(
        &self,
        session_id: &str,
        token_hash: &str,
        now_ms: i64,
        ttl_ms: i64,
    ) -> Result<(), String> {
        if token_hash.trim().is_empty() {
            return Err("csrf token hash is required".to_string());
        }
        let mut conn = pool_get(&self.pool)?;
        let session = diesel::sql_query(
            "SELECT s.session_id, s.user_id, s.tenant_id, s.roles::text AS roles, \
                    s.issued_at_ms, s.expires_at_ms, s.key_version, s.email, s.username \
             FROM scale_sessions s \
             JOIN scale_auth_keys k ON k.version = s.key_version AND k.accepted = TRUE \
             WHERE s.session_id = $1 AND s.expires_at_ms > $2 \
               AND NOT EXISTS (SELECT 1 FROM scale_revocations r WHERE r.token_id = s.session_id) \
             LIMIT 1",
        )
        .bind::<Text, _>(session_id)
        .bind::<BigInt, _>(now_ms)
        .get_result::<SessionRow>(&mut conn)
        .map_err(|_| "session is not active".to_string())?;
        let key_version = session.key_version;
        diesel::sql_query(
            "INSERT INTO scale_csrf_tokens \
             (session_id, token_hash, tenant_id, expires_at_ms, key_version) \
             VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (session_id) DO UPDATE SET \
               token_hash = EXCLUDED.token_hash, tenant_id = EXCLUDED.tenant_id, \
               expires_at_ms = EXCLUDED.expires_at_ms, key_version = EXCLUDED.key_version",
        )
        .bind::<Text, _>(session_id)
        .bind::<Text, _>(token_hash)
        .bind::<Text, _>(&session.tenant_id)
        .bind::<BigInt, _>(now_ms.saturating_add(ttl_ms.max(1)))
        .bind::<Integer, _>(key_version)
        .execute(&mut conn)
        .map_err(|error| format!("scale csrf issue failed: {error}"))?;
        Ok(())
    }

    /// Shared CSRF check used by the request middleware. `Ok(None)` means the
    /// session has no shared token row yet (backward-compatible local signed
    /// double-submit path); `Some(false)` is an explicit mismatch, expiry,
    /// rotation or revocation that must fail closed.
    pub fn check_csrf(
        &self,
        session_id: &str,
        token_hash: &str,
        now_ms: i64,
    ) -> Result<Option<bool>, String> {
        let mut conn = pool_get(&self.pool)?;
        let revoked = diesel::sql_query(
            "SELECT COUNT(*)::bigint AS count FROM scale_revocations \
             WHERE token_id = $1 AND expires_at_ms > $2",
        )
        .bind::<Text, _>(session_id)
        .bind::<BigInt, _>(now_ms)
        .get_result::<CountRow>(&mut conn)
        .map_err(|error| format!("scale csrf revocation lookup failed: {error}"))?
        .count;
        if revoked > 0 {
            return Ok(Some(false));
        }
        let row = diesel::sql_query(
            "SELECT c.token_hash, c.expires_at_ms \
             FROM scale_csrf_tokens c \
             JOIN scale_auth_keys k ON k.version = c.key_version AND k.accepted = TRUE \
             WHERE c.session_id = $1 LIMIT 1",
        )
        .bind::<Text, _>(session_id)
        .get_result::<CsrfRow>(&mut conn);
        match row {
            Ok(row) => Ok(Some(
                row.token_hash.as_str() == token_hash && row.expires_at_ms > now_ms,
            )),
            Err(diesel::result::Error::NotFound) => Ok(None),
            Err(error) => Err(format!("scale csrf check failed: {error}")),
        }
    }

    pub fn verify_csrf(
        &self,
        session_id: &str,
        token_hash: &str,
        now_ms: i64,
    ) -> Result<bool, String> {
        let mut conn = pool_get(&self.pool)?;
        let valid = diesel::sql_query(
            "SELECT COUNT(*)::bigint AS count \
             FROM scale_csrf_tokens c \
             JOIN scale_sessions s ON s.session_id = c.session_id \
             JOIN scale_auth_keys k ON k.version = c.key_version AND k.accepted = TRUE \
             WHERE c.session_id = $1 AND c.token_hash = $2 AND c.expires_at_ms > $3 \
               AND s.expires_at_ms > $3 \
               AND NOT EXISTS (SELECT 1 FROM scale_revocations r WHERE r.token_id = c.session_id)",
        )
        .bind::<Text, _>(session_id)
        .bind::<Text, _>(token_hash)
        .bind::<BigInt, _>(now_ms)
        .get_result::<CountRow>(&mut conn)
        .map_err(|error| format!("scale csrf verify failed: {error}"))?
        .count;
        Ok(valid > 0)
    }

    /// Atomic fixed-window rate limit. The transaction locks the window row so
    /// concurrent replicas share one budget and tenant-scoped keys never collide.
    pub fn check_rate_limit(
        &self,
        request: &RateLimitRequest,
    ) -> Result<RateLimitDecision, String> {
        if !request.valid() {
            return Err("invalid rate limit request".to_string());
        }
        let window_start = request.window_start_ms();
        let window_ms = (request.window_seconds.max(1) as i64) * 1000;
        let reset_at_ms = window_start.saturating_add(window_ms);
        let mut conn = pool_get(&self.pool)?;
        begin(&mut conn)?;
        let key = format!(
            "{}:{}:{}:{}",
            request.tenant_id, request.identity, request.route, window_start
        );
        let result = (|| -> Result<RateLimitDecision, String> {
            diesel::sql_query("SELECT pg_advisory_xact_lock(hashtext($1)::bigint)")
                .bind::<Text, _>(key)
                .execute(&mut conn)
                .map_err(|error| format!("scale rate lock failed: {error}"))?;
            let existing = diesel::sql_query(
                "SELECT counter, expires_at_ms FROM scale_rate_limits \
                 WHERE tenant_id = $1 AND identity = $2 AND route = $3 AND window_start_ms = $4",
            )
            .bind::<Text, _>(&request.tenant_id)
            .bind::<Text, _>(&request.identity)
            .bind::<Text, _>(&request.route)
            .bind::<BigInt, _>(window_start)
            .get_result::<RateRow>(&mut conn);
            let current = match existing {
                Ok(row) => row.counter,
                Err(diesel::result::Error::NotFound) => 0,
                Err(error) => return Err(format!("scale rate lookup failed: {error}")),
            };
            if current >= i32::try_from(request.limit).unwrap_or(i32::MAX) {
                return Ok(RateLimitDecision {
                    allowed: false,
                    remaining: 0,
                    reset_at_ms,
                    retry_after_seconds: ((reset_at_ms - request.now_ms).max(1) as u64 + 999) / 1000,
                });
            }
            let next = current.saturating_add(1);
            diesel::sql_query(
                "INSERT INTO scale_rate_limits \
                 (tenant_id, identity, route, window_start_ms, counter, expires_at_ms) \
                 VALUES ($1, $2, $3, $4, $5, $6) \
                 ON CONFLICT (tenant_id, identity, route, window_start_ms) \
                 DO UPDATE SET counter = EXCLUDED.counter, expires_at_ms = EXCLUDED.expires_at_ms",
            )
            .bind::<Text, _>(&request.tenant_id)
            .bind::<Text, _>(&request.identity)
            .bind::<Text, _>(&request.route)
            .bind::<BigInt, _>(window_start)
            .bind::<Integer, _>(next)
            .bind::<BigInt, _>(reset_at_ms)
            .execute(&mut conn)
            .map_err(|error| format!("scale rate upsert failed: {error}"))?;
            Ok(RateLimitDecision {
                allowed: true,
                remaining: request.limit.saturating_sub(u32::try_from(next).unwrap_or(0)),
                reset_at_ms,
                retry_after_seconds: 0,
            })
        })();
        match result {
            Ok(decision) => {
                commit(&mut conn)?;
                Ok(decision)
            }
            Err(error) => {
                rollback(&mut conn);
                Err(error)
            }
        }
    }

    /// Planned key rotation inserts the new accepted/required version and
    /// keeps previous versions accepted for the N/N-1 rolling window.
    pub fn rotate_key(&self, new_version: i32) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        begin(&mut conn)?;
        let result = (|| -> Result<(), String> {
            diesel::sql_query("UPDATE scale_auth_keys SET required = FALSE WHERE required = TRUE")
                .execute(&mut conn)
                .map_err(|error| format!("scale key rotation failed: {error}"))?;
            diesel::sql_query(
                "INSERT INTO scale_auth_keys (version, accepted, required, updated_at) \
                 VALUES ($1, TRUE, TRUE, NOW()) \
                 ON CONFLICT (version) DO UPDATE SET accepted = TRUE, required = TRUE, updated_at = NOW()",
            )
            .bind::<Integer, _>(new_version)
            .execute(&mut conn)
            .map_err(|error| format!("scale key insert failed: {error}"))?;
            Ok(())
        })();
        match result {
            Ok(()) => commit(&mut conn),
            Err(error) => {
                rollback(&mut conn);
                Err(error)
            }
        }
    }

    pub fn retire_key_version(&self, version: i32) -> Result<bool, String> {
        let mut conn = pool_get(&self.pool)?;
        let updated = diesel::sql_query(
            "UPDATE scale_auth_keys SET accepted = FALSE, updated_at = NOW() \
             WHERE version = $1 AND required = FALSE",
        )
        .bind::<Integer, _>(version)
        .execute(&mut conn)
        .map_err(|error| format!("scale key retire failed: {error}"))?;
        Ok(updated > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_request_validation_rules_are_stable() {
        let request = RateLimitRequest {
            tenant_id: String::new(),
            identity: "u".to_string(),
            route: "/api/chat".to_string(),
            window_seconds: 60,
            limit: 10,
            now_ms: 1_000,
        };
        assert!(!request.valid());
    }
}
