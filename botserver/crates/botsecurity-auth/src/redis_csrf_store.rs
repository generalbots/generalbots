use super::csrf::{CsrfConfig, CsrfToken, CsrfValidationResult};
use anyhow::{anyhow, Result};
use std::sync::Arc;

const CSRF_KEY_PREFIX: &str = "csrf:";

#[derive(Clone)]
pub struct RedisCsrfStore {
    client: Arc<redis::Client>,
    config: CsrfConfig,
}

impl std::fmt::Debug for RedisCsrfStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RedisCsrfStore")
            .finish_non_exhaustive()
    }
}

impl RedisCsrfStore {
    pub async fn new(redis_url: &str, config: CsrfConfig) -> Result<Self> {
        let client = redis::Client::open(redis_url)
            .map_err(|e| anyhow!("Failed to create Redis client ({:?})", e.kind()))?;

        let _ = client
            .get_multiplexed_async_connection()
            .await
            .map_err(|e| anyhow!("Redis connection error ({:?})", e.kind()))?;

        Ok(Self {
            client: Arc::new(client),
            config,
        })
    }

    fn token_key(&self, token: &str) -> String {
        format!("{}{}", CSRF_KEY_PREFIX, token)
    }
}

pub struct RedisCsrfManager {
    store: RedisCsrfStore,
}

impl RedisCsrfManager {
    pub async fn new(redis_url: &str, config: CsrfConfig, secret: &[u8]) -> Result<Self> {
        if secret.len() < 32 {
            return Err(anyhow!("CSRF secret must be at least 32 bytes"));
        }

        let store = RedisCsrfStore::new(redis_url, config).await?;

        Ok(Self { store })
    }

    pub async fn generate_token(&self) -> Result<CsrfToken> {
        self.store_token(CsrfToken::new(self.store.config.token_expiry_minutes))
            .await
    }

    pub async fn generate_token_with_session(&self, session_id: &str) -> Result<CsrfToken> {
        if session_id.is_empty() {
            return Err(anyhow!("CSRF session is missing"));
        }
        let token = CsrfToken::new(self.store.config.token_expiry_minutes)
            .with_session(session_id.to_string());
        self.store_token(token).await
    }

    async fn store_token(&self, token: CsrfToken) -> Result<CsrfToken> {
        let key = self.store.token_key(&token.token);
        let value = serde_json::to_string(&token)?;
        let mut conn = self
            .store
            .client
            .get_multiplexed_async_connection()
            .await
            .map_err(|_| anyhow!("Redis CSRF connection failed"))?;
        let ttl = (token.expires_at - chrono::Utc::now()).num_milliseconds();
        if ttl <= 0 {
            return Err(anyhow!("CSRF token expired before storage"));
        }
        redis::cmd("PSETEX")
            .arg(&key)
            .arg(ttl)
            .arg(&value)
            .query_async::<()>(&mut conn)
            .await
            .map_err(|_| anyhow!("Failed to create CSRF token"))?;
        Ok(token)
    }

    pub async fn validate_token(&self, token_value: &str) -> CsrfValidationResult {
        self.validate_stored_token(token_value, None).await
    }

    pub async fn validate_token_with_session(
        &self,
        token_value: &str,
        session_id: &str,
    ) -> CsrfValidationResult {
        self.validate_stored_token(token_value, Some(session_id))
            .await
    }

    async fn validate_stored_token(
        &self,
        token_value: &str,
        session_id: Option<&str>,
    ) -> CsrfValidationResult {
        if token_value.is_empty() {
            return CsrfValidationResult::Missing;
        }

        let client = self.store.client.clone();
        let key = self.store.token_key(token_value);

        let mut conn = match client.get_multiplexed_async_connection().await {
            Ok(c) => c,
            Err(_) => return CsrfValidationResult::Invalid,
        };

        let value: Option<String> = match redis::cmd("GET").arg(&key).query_async(&mut conn).await {
            Ok(v) => v,
            Err(_) => return CsrfValidationResult::Invalid,
        };

        let token = value
            .as_deref()
            .and_then(|raw| serde_json::from_str::<CsrfToken>(raw).ok());
        match token {
            Some(token) => token.validate_for(token_value, session_id),
            None => CsrfValidationResult::Invalid,
        }
    }

    pub async fn revoke_token(&self, token_value: &str) -> Result<()> {
        let client = self.store.client.clone();
        let key = self.store.token_key(token_value);

        let mut conn = client
            .get_multiplexed_async_connection()
            .await
            .map_err(|e| anyhow!("Redis connection error ({:?})", e.kind()))?;

        redis::cmd("DEL")
            .arg(&key)
            .query_async::<()>(&mut conn)
            .await
            .map_err(|e| anyhow!("Failed to revoke CSRF token ({:?})", e.kind()))?;

        Ok(())
    }

    pub async fn cleanup_expired(&self) -> Result<usize> {
        Ok(0)
    }
}
