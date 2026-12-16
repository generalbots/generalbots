//! Signs a person out everywhere after their password changed.

use super::*;

/// Whether a stored session belongs to the person (same id, or same email).
fn session_belongs_to(session: &SessionUserData, user_id: &str, email: &str) -> bool {
    (!user_id.is_empty() && session.user_id == user_id)
        || (!email.trim().is_empty() && session.email.trim().eq_ignore_ascii_case(email.trim()))
}

/// Revokes every suite session of the person except `keep`, in memory and in
/// `login_sessions`. Returns how many sessions were signed out.
pub async fn revoke_user_sessions(user_id: &str, email: &str, keep: Option<&str>) -> usize {
    let mut in_memory = 0usize;
    {
        let mut cache = SESSION_CACHE.write().await;
        cache.retain(|token, session| {
            let stays = !session_belongs_to(session, user_id, email) || keep == Some(token.as_str());
            if !stays {
                in_memory += 1;
            }
            stays
        });
    }
    let Some(pool) = SESSION_POOL.get() else {
        return in_memory;
    };
    // SECURITY (GHSA-557q-7mj9-p25h): deleting the session rows does not
    // invalidate a cloud JWT that was minted from them. Read the token list
    // first, blacklist every token's JTI through its original `exp`, then
    // delete. Opaque suite tokens (no JWT payload) are covered by the row
    // deletion alone.
    // The token read owns the pooled connection; it is dropped when this call
    // returns, before the blacklist store is awaited.
    let Some(doomed) = doomed_tokens(pool, user_id, email, keep) else {
        // Without the token list the cloud JWTs cannot be blacklisted. Keep the
        // rows (the in-memory cache is already cleared) instead of deleting
        // them and leaving every minted JWT valid — the gap this code closes.
        return in_memory;
    };

    // Decode every token before the first await: no database handle may live
    // across `global_blacklist().insert(..).await`, because a slow shared store
    // must not starve the bounded session pool.
    let revocations: Vec<(String, chrono::DateTime<chrono::Utc>)> = doomed
        .iter()
        .filter_map(|token| jwt_jti_and_expiry(token))
        .collect();

    for (jti, expires_at) in revocations {
        let entry = botsecurity::blacklist::BlacklistEntry::new(
            jti.clone(),
            chrono::Utc::now(),
            expires_at,
        );
        let store = botsecurity::jwt::revocation::global_blacklist();
        if let Err(e) = store.insert(entry).await {
            warn!("Could not blacklist revoked JWT {jti}: {e}");
        }
        botsecurity::jwt::revocation::record_local_revocation(&jti);
    }

    // Only now reopen a connection to delete the persisted rows.
    in_memory.max(delete_sessions(pool, user_id, email, keep))
}

/// `WHERE` clause matching every stored session of the person except `keep`.
/// Shared by the token read and the delete so both always target the same rows.
const SESSION_PREDICATE: &str = "token <> $3 \
     AND (($1 <> '' AND user_data->>'user_id' = $1) \
       OR ($2 <> '' AND lower(user_data->>'email') = lower($2)))";

#[derive(diesel::QueryableByName)]
struct TokenRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    token: String,
}

/// Every stored session token of the person except `keep`.
///
/// `None` means the list could not be read (pool exhausted, query failure);
/// callers must not delete the rows in that case, or the JWTs minted from them
/// would stay valid with no blacklist entry.
fn doomed_tokens(
    pool: &crate::DbPool,
    user_id: &str,
    email: &str,
    keep: Option<&str>,
) -> Option<Vec<String>> {
    use diesel::RunQueryDsl;
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(e) => {
            warn!("Could not read the sessions to revoke: {e}");
            return None;
        }
    };
    match diesel::sql_query(format!(
        "SELECT token FROM login_sessions WHERE {SESSION_PREDICATE}"
    ))
    .bind::<diesel::sql_types::Text, _>(user_id)
    .bind::<diesel::sql_types::Text, _>(email.trim())
    .bind::<diesel::sql_types::Text, _>(keep.unwrap_or(""))
    .load::<TokenRow>(&mut conn)
    {
        Ok(rows) => Some(rows.into_iter().map(|row| row.token).collect()),
        Err(e) => {
            warn!("Could not read the sessions to revoke: {e}");
            None
        }
    }
}

/// Deletes the rows selected by [`doomed_tokens`] and returns how many went.
fn delete_sessions(pool: &crate::DbPool, user_id: &str, email: &str, keep: Option<&str>) -> usize {
    use diesel::RunQueryDsl;
    let Ok(mut conn) = pool.get() else {
        return 0;
    };
    diesel::sql_query(format!(
        "DELETE FROM login_sessions WHERE {SESSION_PREDICATE}"
    ))
    .bind::<diesel::sql_types::Text, _>(user_id)
    .bind::<diesel::sql_types::Text, _>(email.trim())
    .bind::<diesel::sql_types::Text, _>(keep.unwrap_or(""))
    .execute(&mut conn)
    .unwrap_or_else(|e| {
        warn!("Could not revoke persisted sessions: {e}");
        0
    })
}

/// Extracts `(jti, exp)` from a signed JWT without trusting it for identity.
///
/// Revocation only ever denies a token, so reading the payload before a
/// signature check is safe: a forged `jti` merely blacklists an id nobody
/// holds. Opaque suite tokens have no three-part shape and return `None`.
fn jwt_jti_and_expiry(token: &str) -> Option<(String, chrono::DateTime<chrono::Utc>)> {
    use base64::Engine as _;
    let payload = token.split('.').nth(1)?;
    // Both of our minters (`botcloud` and `jsonwebtoken`) emit unpadded
    // base64url; the padded engine keeps foreign JWTs readable instead of
    // silently unrevokable.
    let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(payload))
        .ok()?;
    let claims: serde_json::Value = serde_json::from_slice(&decoded).ok()?;
    let jti = claims.get("jti")?.as_str()?.to_string();
    let exp = claims.get("exp")?.as_i64()?;
    let expires_at = chrono::DateTime::<chrono::Utc>::from_timestamp(exp, 0)?;
    Some((jti, expires_at))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(user_id: &str, email: &str) -> SessionUserData {
        SessionUserData {
            user_id: user_id.to_string(),
            email: email.to_string(),
            username: String::new(),
            first_name: None,
            last_name: None,
            display_name: None,
            organization_id: None,
            roles: Vec::new(),
            bucket: None,
            created_at: 0,
        }
    }

    #[test]
    fn a_session_belongs_to_the_same_id_or_email() {
        let own = session("local-admin@localhost", "admin@localhost");
        assert!(session_belongs_to(&own, "local-admin@localhost", ""));
        assert!(session_belongs_to(&own, "other", "ADMIN@localhost"));
        assert!(!session_belongs_to(&own, "other", "someone@localhost"));
        assert!(!session_belongs_to(&session("", ""), "", ""));
    }

    fn claims_token(payload: &[u8]) -> String {
        use base64::Engine as _;
        let body = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload);
        format!("header.{body}.signature")
    }

    #[test]
    fn a_cloud_jwt_yields_its_jti_and_expiry() {
        let token = claims_token(br#"{"sub":"u1","jti":"jti-123","exp":1893456000}"#);
        assert_eq!(
            jwt_jti_and_expiry(&token).map(|(jti, at)| (jti, at.timestamp())),
            Some(("jti-123".to_string(), 1_893_456_000))
        );
    }

    #[test]
    fn a_padded_payload_segment_still_decodes() {
        use base64::Engine as _;
        let payload = base64::engine::general_purpose::URL_SAFE.encode(br#"{"jti":"x","exp":1}"#);
        assert!(payload.ends_with('='), "fixture must carry padding");
        let token = format!("header.{payload}.signature");
        assert_eq!(
            jwt_jti_and_expiry(&token).map(|(jti, at)| (jti, at.timestamp())),
            Some(("x".to_string(), 1))
        );
    }

    #[test]
    fn an_opaque_suite_token_has_no_claims() {
        assert!(jwt_jti_and_expiry("opaque-session-token").is_none());
        assert!(jwt_jti_and_expiry("only.two").is_none());
        assert!(jwt_jti_and_expiry("no.jti.here").is_none());
    }
}
