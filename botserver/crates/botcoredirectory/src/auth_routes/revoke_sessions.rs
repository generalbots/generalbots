//! Signs a person out everywhere after their password changed.

use super::*;
use std::collections::HashSet;

/// Whether a stored session belongs to the person (same id, or same email).
fn session_belongs_to(session: &SessionUserData, user_id: &str, email: &str) -> bool {
    (!user_id.is_empty() && session.user_id == user_id)
        || (!email.trim().is_empty() && session.email.trim().eq_ignore_ascii_case(email.trim()))
}

fn session_snapshot(
    cached: &HashSet<String>,
    persisted: Vec<String>,
    shared: &HashSet<String>,
    keep: Option<&str>,
) -> HashSet<String> {
    cached
        .iter()
        .chain(shared)
        .cloned()
        .chain(persisted)
        .filter(|token| !token.is_empty() && Some(token.as_str()) != keep)
        .collect()
}

/// Revoke the same snapshot across the cache, login rows, shared session
/// authority and JWT blacklist. Preserve the caller's current session.
pub async fn revoke_user_sessions(user_id: &str, email: &str, keep: Option<&str>) -> usize {
    let mut removed = HashSet::new();
    {
        let mut cache = SESSION_CACHE.write().await;
        cache.retain(|token, session| {
            let stays =
                !session_belongs_to(session, user_id, email) || keep == Some(token.as_str());
            if !stays {
                removed.insert(token.clone());
            }
            stays
        });
    }

    let pool = SESSION_POOL.get();
    // No pooled connection or cache lock may span a blacklist await.
    let (persisted, shared_ids) = pool
        .map(|pool| doomed_tokens(pool, user_id, email, keep))
        .unwrap_or_default();
    let doomed = session_snapshot(&removed, persisted, &shared_ids, keep);
    if doomed.is_empty() {
        return removed.len();
    }

    let store = botsecurity::jwt::revocation::global_blacklist();
    for token in &doomed {
        if let Some((jti, expires_at)) = jwt_jti_and_expiry(token) {
            let entry = botsecurity::blacklist::BlacklistEntry::new(
                jti.clone(),
                chrono::Utc::now(),
                expires_at,
            );
            if store.insert(entry).await.is_err() {
                warn!("Could not persist a JWT revocation during account sign-out");
            }
            botsecurity::jwt::revocation::record_local_revocation(&jti);
        }
    }

    if let Some(pool) = pool {
        let shared = botscale_pg::auth::PgAuthStore::new(pool.clone());
        let now = chrono::Utc::now().timestamp_millis();
        for token in shared_ids.intersection(&doomed) {
            if shared.revoke_any_session(token, now).is_err() {
                warn!("Could not revoke shared session during account sign-out");
            } else {
                removed.insert(token.clone());
            }
        }
        let tokens: Vec<_> = doomed.iter().cloned().collect();
        removed.extend(delete_sessions(pool, user_id, email, keep, &tokens));
    }
    // A cache miss during the store operations may have rehydrated a row.
    let mut cache = SESSION_CACHE.write().await;
    for token in doomed {
        if cache.remove(&token).is_some() {
            removed.insert(token);
        }
    }
    removed.len()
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
/// A failed source contributes no rows. Deletion is scoped to known tokens.
fn doomed_tokens(
    pool: &crate::DbPool,
    user_id: &str,
    email: &str,
    keep: Option<&str>,
) -> (Vec<String>, HashSet<String>) {
    use diesel::RunQueryDsl;
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(_) => {
            warn!("Could not read the sessions to revoke");
            return Default::default();
        }
    };
    let mut tokens = Vec::new();
    let mut shared = Vec::new();
    // Query separately so legacy installations without scale_sessions still
    // revoke login rows. A replica may also have only the shared copy.
    for (target, query) in [
        (
            &mut tokens,
            format!("SELECT token FROM login_sessions WHERE {SESSION_PREDICATE}"),
        ),
        (
            &mut shared,
            "SELECT session_id AS token FROM scale_sessions WHERE session_id <> $3 \
         AND (($1 <> '' AND user_id = $1) OR ($2 <> '' AND lower(email) = lower($2)))"
                .to_string(),
        ),
    ] {
        match diesel::sql_query(query)
            .bind::<diesel::sql_types::Text, _>(user_id)
            .bind::<diesel::sql_types::Text, _>(email.trim())
            .bind::<diesel::sql_types::Text, _>(keep.unwrap_or(""))
            .load::<TokenRow>(&mut conn)
        {
            Ok(rows) => target.extend(rows.into_iter().map(|row| row.token)),
            Err(_) => warn!("Could not read a session source during account sign-out"),
        }
    }
    (tokens, shared.into_iter().collect())
}

/// Never delete a login created after the snapshot. Its JWT was not part of
/// the revocation pass.
fn delete_sessions(
    pool: &crate::DbPool,
    user_id: &str,
    email: &str,
    keep: Option<&str>,
    tokens: &[String],
) -> Vec<String> {
    use diesel::RunQueryDsl;
    let Ok(mut conn) = pool.get() else {
        return Vec::new();
    };
    diesel::sql_query(format!(
        "DELETE FROM login_sessions WHERE {SESSION_PREDICATE} AND token = ANY($4) RETURNING token"
    ))
    .bind::<diesel::sql_types::Text, _>(user_id)
    .bind::<diesel::sql_types::Text, _>(email.trim())
    .bind::<diesel::sql_types::Text, _>(keep.unwrap_or(""))
    .bind::<diesel::sql_types::Array<diesel::sql_types::Text>, _>(tokens)
    .load::<TokenRow>(&mut conn)
    .map(|rows| rows.into_iter().map(|row| row.token).collect())
    .unwrap_or_else(|_| {
        warn!("Could not revoke persisted sessions");
        Vec::new()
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
    fn snapshot_deduplicates_all_sources_and_preserves_the_current_session() {
        let cached = HashSet::from(["keep".into(), "cached".into()]);
        let persisted = vec!["keep".into(), "cached".into(), "persisted".into()];
        let shared = HashSet::from([
            "keep".into(),
            "persisted".into(),
            "shared".into(),
            String::new(),
        ]);
        let selected = session_snapshot(&cached, persisted, &shared, Some("keep"));
        assert_eq!(
            selected,
            HashSet::from(["cached".into(), "persisted".into(), "shared".into()])
        );
        let all = session_snapshot(&cached, Vec::new(), &shared, None);
        assert!(all.contains("keep"));
        assert!(!all.contains(""));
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
