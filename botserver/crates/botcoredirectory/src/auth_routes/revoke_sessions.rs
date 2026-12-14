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
    let mut persisted = 0usize;
    if let Some(pool) = SESSION_POOL.get() {
        if let Ok(mut conn) = pool.get() {
            use diesel::RunQueryDsl;
            // SECURITY (GHSA-557q-7mj9-p25h): deleting the session rows does
            // not invalidate a cloud JWT that was minted from them. Read the
            // token list first, blacklist every token's JTI through its
            // original `exp`, then delete. Opaque suite tokens (no JWT
            // payload) are covered by the row deletion alone.
            #[derive(diesel::QueryableByName)]
            struct TokenRow {
                #[diesel(sql_type = diesel::sql_types::Text)]
                token: String,
            }
            let doomed: Vec<String> = diesel::sql_query(
                "SELECT token FROM login_sessions \
                 WHERE token <> $3 \
                   AND (($1 <> '' AND user_data->>'user_id' = $1) \
                     OR ($2 <> '' AND lower(user_data->>'email') = lower($2)))",
            )
            .bind::<diesel::sql_types::Text, _>(user_id)
            .bind::<diesel::sql_types::Text, _>(email.trim())
            .bind::<diesel::sql_types::Text, _>(keep.unwrap_or(""))
            .load::<TokenRow>(&mut conn)
            .unwrap_or_default()
            .into_iter()
            .map(|row| row.token)
            .collect();

            for token in &doomed {
                if let Some((jti, expires_at)) = jwt_jti_and_expiry(token) {
                    let entry = botsecurity_auth::blacklist::BlacklistEntry::new(
                        jti.clone(),
                        chrono::Utc::now(),
                        expires_at,
                    );
                    if let Err(e) = botsecurity_auth::jwt::revocation::global_blacklist()
                        .insert(entry)
                        .await
                    {
                        warn!("Could not blacklist revoked JWT {jti}: {e}");
                    }
                    botsecurity_auth::jwt::revocation::record_local_revocation(&jti);
                }
            }

            persisted = diesel::sql_query(
                "DELETE FROM login_sessions \
                 WHERE token <> $3 \
                   AND (($1 <> '' AND user_data->>'user_id' = $1) \
                     OR ($2 <> '' AND lower(user_data->>'email') = lower($2)))",
            )
            .bind::<diesel::sql_types::Text, _>(user_id)
            .bind::<diesel::sql_types::Text, _>(email.trim())
            .bind::<diesel::sql_types::Text, _>(keep.unwrap_or(""))
            .execute(&mut conn)
            .unwrap_or_else(|e| {
                warn!("Could not revoke persisted sessions: {e}");
                0
            });
        }
    }
    in_memory.max(persisted)
}

/// Extracts `(jti, exp)` from a signed JWT without trusting it for identity.
///
/// Revocation only ever denies a token, so reading the payload before a
/// signature check is safe: a forged `jti` merely blacklists an id nobody
/// holds. Opaque suite tokens have no three-part shape and return `None`.
fn jwt_jti_and_expiry(token: &str) -> Option<(String, chrono::DateTime<chrono::Utc>)> {
    use base64::Engine as _;
    let payload = token.split('.').nth(1)?;
    let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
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
}
