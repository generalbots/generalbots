use anyhow::{anyhow, Result};
use std::sync::Arc;

use super::session::{Session, SessionStore};

const SESSION_KEY_PREFIX: &str = "session:";

fn session_ttl_ms(session: &Session) -> Result<i64> {
    let ttl = session.time_until_expiry().num_milliseconds();
    if ttl <= 0 {
        return Err(anyhow!("Session expired"));
    }
    Ok(ttl)
}

// Other consumers use session:<id>:<field> for unrelated, non-auth state.
fn is_session_key(key: &str) -> bool {
    key.strip_prefix(SESSION_KEY_PREFIX)
        .is_some_and(|id| !id.is_empty() && !id.contains(':'))
}

fn decode_session(key: &str, value: &str) -> Result<Session> {
    let session: Session =
        serde_json::from_str(value).map_err(|_| anyhow!("Invalid stored session"))?;
    if key.strip_prefix(SESSION_KEY_PREFIX) != Some(session.id.as_str()) || session.id.is_empty() {
        return Err(anyhow!("Stored session identity mismatch"));
    }
    Ok(session)
}

#[derive(Clone)]
pub struct RedisSessionStore {
    client: Arc<redis::Client>,
}

impl std::fmt::Debug for RedisSessionStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RedisSessionStore")
            .finish_non_exhaustive()
    }
}

impl RedisSessionStore {
    pub async fn new(redis_url: &str) -> Result<Self> {
        let client = redis::Client::open(redis_url)
            .map_err(|e| anyhow!("Failed to create Redis client ({:?})", e.kind()))?;

        let _ = client
            .get_multiplexed_async_connection()
            .await
            .map_err(|e| anyhow!("Redis connection error ({:?})", e.kind()))?;

        Ok(Self {
            client: Arc::new(client),
        })
    }

    fn session_key(&self, session_id: &str) -> String {
        format!("{}{}", SESSION_KEY_PREFIX, session_id)
    }
}

impl SessionStore for RedisSessionStore {
    fn create(&self, session: Session) -> impl std::future::Future<Output = Result<()>> + Send {
        let client = self.client.clone();
        let key = self.session_key(&session.id);
        async move {
            if !session.is_valid() || !is_session_key(&key) {
                return Err(anyhow!("Invalid session"));
            }
            let mut conn = client
                .get_multiplexed_async_connection()
                .await
                .map_err(|e| anyhow!("Redis connection error ({:?})", e.kind()))?;

            let value = serde_json::to_string(&session)?;

            let created = redis::cmd("SET")
                .arg(&key)
                .arg(&value)
                .arg("NX")
                .arg("PX")
                .arg(session_ttl_ms(&session)?)
                .query_async::<Option<String>>(&mut conn)
                .await
                .map_err(|_| anyhow!("Failed to create session"))?;
            if created.is_none() {
                return Err(anyhow!("Duplicate session"));
            }

            Ok(())
        }
    }

    fn get(
        &self,
        session_id: &str,
    ) -> impl std::future::Future<Output = Result<Option<Session>>> + Send {
        let client = self.client.clone();
        let key = self.session_key(session_id);

        async move {
            if !is_session_key(&key) {
                return Ok(None);
            }
            let mut conn = client
                .get_multiplexed_async_connection()
                .await
                .map_err(|e| anyhow!("Redis connection error ({:?})", e.kind()))?;

            let value: Option<String> = redis::cmd("GET")
                .arg(&key)
                .query_async(&mut conn)
                .await
                .map_err(|e| anyhow!("Failed to get session ({:?})", e.kind()))?;

            value
                .as_deref()
                .map(|raw| decode_session(&key, raw))
                .transpose()
        }
    }

    fn update(&self, session: &Session) -> impl std::future::Future<Output = Result<()>> + Send {
        let client = self.client.clone();
        let key = self.session_key(&session.id);
        let session = session.clone();
        async move {
            if !is_session_key(&key) {
                return Err(anyhow!("Invalid session key"));
            }
            // WATCH is connection-scoped. Keep this connection private to the
            // update, including retries after a competing touch or revoke.
            let mut conn = client
                .get_multiplexed_async_connection()
                .await
                .map_err(|_| anyhow!("Redis session connection failed"))?;
            for _ in 0..4 {
                redis::cmd("WATCH")
                    .arg(&key)
                    .query_async::<()>(&mut conn)
                    .await
                    .map_err(|_| anyhow!("Failed to watch session"))?;
                let current = redis::cmd("GET")
                    .arg(&key)
                    .query_async::<Option<String>>(&mut conn)
                    .await
                    .map_err(|_| anyhow!("Failed to read current session"))?
                    .ok_or_else(|| anyhow!("Session not found"))?;
                let stored = decode_session(&key, &current)?;
                stored.check_update(&session)?;

                let value = serde_json::to_string(&session)?;
                let ttl = session_ttl_ms(&session)?;
                let result: Option<(Option<String>,)> = redis::pipe()
                    .atomic()
                    .cmd("SET")
                    .arg(&key)
                    .arg(value)
                    .arg("XX")
                    .arg("PX")
                    .arg(ttl)
                    .query_async(&mut conn)
                    .await
                    .map_err(|_| anyhow!("Failed to update session"))?;
                match result {
                    Some((Some(_),)) => return Ok(()),
                    Some((None,)) => return Err(anyhow!("Session not found")),
                    None => continue,
                }
            }
            Err(anyhow!("Session changed during update"))
        }
    }

    async fn replace_active(&self, old_id: &str, replacement: Session) -> Result<bool> {
        let old_key = self.session_key(old_id);
        let new_key = self.session_key(&replacement.id);
        if !is_session_key(&old_key) || !is_session_key(&new_key) || old_key == new_key {
            return Ok(false);
        }
        let mut conn = self
            .client
            .get_multiplexed_async_connection()
            .await
            .map_err(|_| anyhow!("Redis session connection failed"))?;
        redis::cmd("WATCH")
            .arg(&old_key)
            .arg(&new_key)
            .query_async::<()>(&mut conn)
            .await
            .map_err(|_| anyhow!("Failed to watch session replacement"))?;
        let current = redis::cmd("GET")
            .arg(&old_key)
            .query_async::<Option<String>>(&mut conn)
            .await
            .map_err(|_| anyhow!("Failed to read session for replacement"))?;
        let Some(current) = current else {
            return Ok(false);
        };
        let occupied = redis::cmd("EXISTS")
            .arg(&new_key)
            .query_async::<bool>(&mut conn)
            .await
            .map_err(|_| anyhow!("Failed to check replacement session"))?;
        if occupied || !decode_session(&old_key, &current)?.can_replace_with(&replacement) {
            return Ok(false);
        }
        // Either key changing after WATCH aborts the entire transaction.
        let result: Option<(String, usize)> = redis::pipe()
            .atomic()
            .cmd("SET")
            .arg(&new_key)
            .arg(serde_json::to_string(&replacement)?)
            .arg("PX")
            .arg(session_ttl_ms(&replacement)?)
            .cmd("DEL")
            .arg(&old_key)
            .query_async(&mut conn)
            .await
            .map_err(|_| anyhow!("Failed to replace session"))?;
        Ok(matches!(result, Some((_, 1))))
    }

    fn delete(&self, session_id: &str) -> impl std::future::Future<Output = Result<()>> + Send {
        let client = self.client.clone();
        let key = self.session_key(session_id);

        async move {
            if !is_session_key(&key) {
                return Err(anyhow!("Invalid session key"));
            }
            let mut conn = client
                .get_multiplexed_async_connection()
                .await
                .map_err(|e| anyhow!("Redis connection error ({:?})", e.kind()))?;

            redis::cmd("DEL")
                .arg(&key)
                .query_async::<()>(&mut conn)
                .await
                .map_err(|e| anyhow!("Failed to delete session ({:?})", e.kind()))?;

            Ok(())
        }
    }

    async fn get_user_sessions(&self, user_id: uuid::Uuid) -> Result<Vec<Session>> {
        let mut conn = self
            .client
            .get_multiplexed_async_connection()
            .await
            .map_err(|_| anyhow!("Redis session connection failed"))?;
        let mut cursor = 0_u64;
        let mut sessions = std::collections::HashMap::new();
        loop {
            // SCAN may repeat keys, return an empty page, or exceed COUNT.
            // Bound each value read and reuse one connection for the scan.
            let (next, mut page): (u64, Vec<String>) = redis::cmd("SCAN")
                .arg(cursor)
                .arg("MATCH")
                .arg(format!("{SESSION_KEY_PREFIX}*"))
                .arg("COUNT")
                .arg(128)
                .query_async(&mut conn)
                .await
                .map_err(|_| anyhow!("Failed to scan sessions"))?;
            page.retain(|key| is_session_key(key));
            for keys in page.chunks(128) {
                let values: Vec<Option<Vec<u8>>> = redis::cmd("MGET")
                    .arg(keys)
                    .query_async(&mut conn)
                    .await
                    .map_err(|_| anyhow!("Failed to read session batch"))?;
                if values.len() != keys.len() {
                    return Err(anyhow!("Incomplete session batch"));
                }
                for (key, value) in keys.iter().zip(values) {
                    let Some(raw) = value else {
                        // Expiry between SCAN and MGET is normal.
                        continue;
                    };
                    let Ok(raw) = std::str::from_utf8(&raw) else {
                        continue;
                    };
                    let Ok(session) = decode_session(key, raw) else {
                        continue;
                    };
                    if session.user_id == user_id && session.is_valid() {
                        sessions.insert(session.id.clone(), session);
                    }
                }
            }
            if next == 0 {
                break;
            }
            cursor = next;
        }
        Ok(sessions.into_values().collect())
    }

    async fn delete_user_sessions(&self, user_id: uuid::Uuid) -> Result<usize> {
        let sessions = self.get_user_sessions(user_id).await?;
        if sessions.is_empty() {
            return Ok(0);
        }
        let mut conn = self
            .client
            .get_multiplexed_async_connection()
            .await
            .map_err(|_| anyhow!("Redis session connection failed"))?;
        let mut count = 0;
        for batch in sessions.chunks(128) {
            let keys: Vec<_> = batch.iter().map(|s| self.session_key(&s.id)).collect();
            count += redis::cmd("DEL")
                .arg(keys)
                .query_async::<usize>(&mut conn)
                .await
                .map_err(|_| anyhow!("Failed to delete session batch"))?;
        }
        Ok(count)
    }

    async fn cleanup_expired(&self) -> Result<usize> {
        Ok(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::SessionConfig;

    #[test]
    fn store_debug_excludes_connection_coordinates() -> Result<()> {
        let client = redis::Client::open(("example.invalid", 6379_u16))?;
        let store = RedisSessionStore {
            client: Arc::new(client),
        };
        let diagnostic = format!("{store:#?}");
        assert!(diagnostic.contains("RedisSessionStore"));
        assert!(!diagnostic.contains("example.invalid"));
        Ok(())
    }

    #[test]
    fn scan_ignores_non_auth_session_fields() {
        assert!(is_session_key("session:example"));
        for key in [
            "session:",
            "other:example",
            "session:example:initialized",
            "session:example:state",
        ] {
            assert!(!is_session_key(key));
        }
    }

    #[test]
    fn stored_session_must_match_the_requested_identity() -> Result<()> {
        let session = Session::new(uuid::Uuid::new_v4(), &SessionConfig::default());
        let raw = serde_json::to_string(&session)?;
        let key = format!("{SESSION_KEY_PREFIX}{}", session.id);
        assert_eq!(decode_session(&key, &raw)?.id, session.id);
        assert!(decode_session("session:other", &raw).is_err());
        assert!(decode_session(&key, "invalid").is_err());
        Ok(())
    }

    #[test]
    fn ttl_never_rounds_expired_records_up_to_a_live_session() -> Result<()> {
        let mut session = Session::new(uuid::Uuid::new_v4(), &SessionConfig::default());
        assert!(session_ttl_ms(&session)? > 0);
        session.absolute_expires_at = session.created_at;
        assert!(session_ttl_ms(&session).is_err());
        Ok(())
    }
}
