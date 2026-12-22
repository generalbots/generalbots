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

fn decode_session(key: &str, value: &str) -> Result<Session> {
    let session: Session =
        serde_json::from_str(value).map_err(|_| anyhow!("Invalid stored session"))?;
    if key.strip_prefix(SESSION_KEY_PREFIX) != Some(session.id.as_str()) || session.id.is_empty() {
        return Err(anyhow!("Stored session identity mismatch"));
    }
    Ok(session)
}

#[derive(Debug, Clone)]
pub struct RedisSessionStore {
    client: Arc<redis::Client>,
}

impl RedisSessionStore {
    pub async fn new(redis_url: &str) -> Result<Self> {
        let client = redis::Client::open(redis_url)
            .map_err(|e| anyhow!("Failed to create Redis client: {}", e))?;

        let _ = client
            .get_multiplexed_async_connection()
            .await
            .map_err(|e| anyhow!("Redis connection error: {}", e))?;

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
            if !session.is_valid() || session.id.is_empty() {
                return Err(anyhow!("Invalid session"));
            }
            let mut conn = client
                .get_multiplexed_async_connection()
                .await
                .map_err(|e| anyhow!("Redis connection error: {}", e))?;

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
            let mut conn = client
                .get_multiplexed_async_connection()
                .await
                .map_err(|e| anyhow!("Redis connection error: {}", e))?;

            let value: Option<String> = redis::cmd("GET")
                .arg(&key)
                .query_async(&mut conn)
                .await
                .map_err(|e| anyhow!("Failed to get session: {}", e))?;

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

    fn delete(&self, session_id: &str) -> impl std::future::Future<Output = Result<()>> + Send {
        let client = self.client.clone();
        let key = self.session_key(session_id);

        async move {
            let mut conn = client
                .get_multiplexed_async_connection()
                .await
                .map_err(|e| anyhow!("Redis connection error: {}", e))?;

            redis::cmd("DEL")
                .arg(&key)
                .query_async::<()>(&mut conn)
                .await
                .map_err(|e| anyhow!("Failed to delete session: {}", e))?;

            Ok(())
        }
    }

    fn get_user_sessions(&self, user_id: uuid::Uuid) -> impl std::future::Future<Output = Result<Vec<Session>>> + Send {
        let client = self.client.clone();
        let prefix = SESSION_KEY_PREFIX.to_string();

        async move {
            let mut conn = client
                .get_multiplexed_async_connection()
                .await
                .map_err(|e| anyhow!("Redis connection error: {}", e))?;

            let pattern = format!("{}*", prefix);
            let keys: Vec<String> = redis::cmd("KEYS")
                .arg(&pattern)
                .query_async(&mut conn)
                .await
                .map_err(|e| anyhow!("Failed to list sessions: {}", e))?;

            let mut sessions = Vec::new();

            for key in keys {
                let session_id = key.trim_start_matches(&prefix);
                let store = Self { client: client.clone() };
                if let Ok(Some(session)) = store.get(session_id).await {
                    if session.user_id == user_id && session.is_valid() {
                        sessions.push(session);
                    }
                }
            }

            Ok(sessions)
        }
    }

    fn delete_user_sessions(&self, user_id: uuid::Uuid) -> impl std::future::Future<Output = Result<usize>> + Send {
        let client = self.client.clone();

        async move {
            let sessions = Self { client: client.clone() }.get_user_sessions(user_id).await?;
            let count = sessions.len();

            for session in sessions {
                Self { client: client.clone() }.delete(&session.id).await?;
            }

            Ok(count)
        }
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
