pub(crate) use anyhow::{anyhow, Result};
pub(crate) use chrono::{DateTime, Duration, Utc};
pub(crate) use serde::{Deserialize, Serialize};
pub(crate) use std::collections::HashMap;
pub(crate) use std::sync::Arc;
pub(crate) use tokio::sync::RwLock;
pub(crate) use tracing::{debug, info};
pub(crate) use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionConfig {
    pub idle_timeout_minutes: i64,
    pub absolute_timeout_hours: i64,
    pub max_concurrent_sessions: usize,
    /// Generated base62 identifiers are bounded to 22..=256 characters.
    pub session_id_length: usize,
    pub cookie_name: String,
    pub cookie_secure: bool,
    /// Retained for configuration compatibility. Credential cookies are
    /// always HttpOnly, including the logout response.
    pub cookie_http_only: bool,
    pub cookie_same_site: SameSite,
    pub enable_device_tracking: bool,
    pub enable_ip_tracking: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SameSite {
    Strict,
    Lax,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionStatus {
    Active,
    Expired,
    Revoked,
    Invalidated,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct DeviceInfo {
    pub user_agent: Option<String>,
    pub device_type: Option<String>,
    pub os: Option<String>,
    pub browser: Option<String>,
    pub fingerprint: Option<String>,
}

impl std::fmt::Debug for DeviceInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceInfo")
            .field("has_user_agent", &self.user_agent.is_some())
            .field("has_fingerprint", &self.fingerprint.is_some())
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub user_id: Uuid,
    pub status: SessionStatus,
    pub created_at: DateTime<Utc>,
    pub last_accessed_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub absolute_expires_at: DateTime<Utc>,
    pub ip_address: Option<String>,
    pub device_info: Option<DeviceInfo>,
    pub remember_me: bool,
    pub metadata: HashMap<String, String>,
}

// The ID is a cookie credential. Metadata can also contain the previous ID.
impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("status", &self.status)
            .field("expires_at", &self.expires_at)
            .field("absolute_expires_at", &self.absolute_expires_at)
            .finish_non_exhaustive()
    }
}

pub trait SessionStore: Send + Sync {
    fn create(&self, session: Session) -> impl std::future::Future<Output = Result<()>> + Send;
    /// Backends with an atomic eviction primitive can override the default
    /// list-and-delete sequence used by remote stores.
    fn create_with_limit(
        &self,
        session: Session,
        limit: usize,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        async move {
            if limit == 0 || session.id.is_empty() || !session.is_valid() {
                return Err(anyhow!("Invalid session or concurrency limit"));
            }
            let existing = self.get_user_sessions(session.user_id).await?;
            if existing.iter().any(|stored| stored.id == session.id) {
                return Err(anyhow!("Duplicate session"));
            }
            for id in create::evictions(existing.iter(), &session, limit) {
                self.delete(&id).await?;
            }
            self.create(session).await
        }
    }
    fn get(&self, session_id: &str) -> impl std::future::Future<Output = Result<Option<Session>>> + Send;
    fn update(&self, session: &Session) -> impl std::future::Future<Output = Result<()>> + Send;
    /// Consume one active session and publish its replacement atomically.
    /// A missing or no longer valid source returns false.
    fn replace_active(
        &self,
        _old_id: &str,
        _replacement: Session,
    ) -> impl std::future::Future<Output = Result<bool>> + Send {
        async { Err(anyhow!("Atomic session replacement is unsupported")) }
    }
    fn delete(&self, session_id: &str) -> impl std::future::Future<Output = Result<()>> + Send;
    fn get_user_sessions(&self, user_id: Uuid) -> impl std::future::Future<Output = Result<Vec<Session>>> + Send;
    fn delete_user_sessions(&self, user_id: Uuid) -> impl std::future::Future<Output = Result<usize>> + Send;
    fn cleanup_expired(&self) -> impl std::future::Future<Output = Result<usize>> + Send;
}

#[derive(Clone)]
pub struct InMemorySessionStore {
    sessions: Arc<RwLock<HashMap<String, Session>>>,
}

impl std::fmt::Debug for InMemorySessionStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InMemorySessionStore").finish_non_exhaustive()
    }
}

pub struct SessionManager<S: SessionStore> {
    store: S,
    config: SessionConfig,
}

#[cfg(test)]
mod lifecycle_tests;

#[cfg(test)]
mod tests {
    use super::*;



    #[tokio::test]
    async fn test_session_credentials_stay_out_of_diagnostics() -> Result<()> {
        let store = InMemorySessionStore::new();
        let session = Session::new(Uuid::new_v4(), &SessionConfig::default())
            .with_metadata("regenerated_from".into(), "previous-cookie".into());
        let error = store.update(&session).await.unwrap_err();
        store.create(session.clone()).await?;
        let diagnostics = format!("{session:?} {store:#?} {error}");
        assert!(!diagnostics.contains(&session.id));
        assert!(!diagnostics.contains("previous-cookie"));
        assert!(diagnostics.contains("Active"));
        Ok(())
    }

    #[test]
    fn test_session_touch() {
        let config = SessionConfig {
            max_concurrent_sessions: 2,
            ..Default::default()
        };
        let user_id = Uuid::new_v4();
        let mut session = Session::new(user_id, &config);
        let original_expires = session.expires_at;

        std::thread::sleep(std::time::Duration::from_millis(10));
        session.touch(config.idle_timeout_minutes);

        assert!(session.expires_at > original_expires);
    }

    #[test]
    fn test_session_revoke() {
        let config = SessionConfig {
            ..Default::default()
        };
        let user_id = Uuid::new_v4();
        let mut session = Session::new(user_id, &config);

        assert!(session.is_valid());
        session.revoke();
        assert!(!session.is_valid());
        assert_eq!(session.status, SessionStatus::Revoked);
    }

    #[test]
    fn test_device_info_parsing() {
        let ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/120.0.0.0";
        let device = DeviceInfo::from_user_agent(ua);

        assert_eq!(device.os, Some("Windows".into()));
        assert_eq!(device.browser, Some("Chrome".into()));
        assert_eq!(device.device_type, Some("Desktop".into()));
    }

    #[test]
    fn test_device_info_mobile() {
        let ua = "Mozilla/5.0 (Linux; Android 13) AppleWebKit/537.36 Mobile Safari/537.36";
        let device = DeviceInfo::from_user_agent(ua);

        assert_eq!(device.os, Some("Android".into()));
        assert_eq!(device.device_type, Some("Mobile".into()));
    }

    #[test]
    fn test_generate_session_id() {
        let id1 = generate_session_id(32);
        let id2 = generate_session_id(32);

        assert_eq!(id1.len(), 32);
        assert_eq!(id2.len(), 32);
        assert_ne!(id1, id2);
    }

    #[test]
    fn test_session_id_length_bounds_preserve_normal_configuration() {
        for (configured, expected) in [(0, 22), (1, 22), (32, 32), (64, 64), (usize::MAX, 256)] {
            let id = generate_session_id(configured);
            assert_eq!(id.len(), expected);
            assert!(id.bytes().all(|byte| byte.is_ascii_alphanumeric()));
        }
    }

    #[test]
    fn test_extract_session_from_cookie() {
        let cookie = "gb_session=abc123xyz; other=value";
        let session_id = extract_session_id_from_cookie(cookie, "gb_session");

        assert_eq!(session_id, Some("abc123xyz".into()));
    }

    #[test]
    fn test_session_config_defaults() {
        let config = SessionConfig::default();

        assert_eq!(config.idle_timeout_minutes, 30);
        assert_eq!(config.absolute_timeout_hours, 24);
        assert_eq!(config.max_concurrent_sessions, 5);
        assert!(config.cookie_secure);
        assert!(config.cookie_http_only);
    }

    #[test]
    fn test_remember_me_extends_session() {
        let config = SessionConfig::default();
        let user_id = Uuid::new_v4();
        let session_normal = Session::new(user_id, &config);
        let session_remember = Session::new(user_id, &config).with_remember_me(true);

        assert!(session_remember.absolute_expires_at > session_normal.absolute_expires_at);
    }

    #[test]
    fn test_same_site_as_str() {
        assert_eq!(SameSite::Strict.as_str(), "Strict");
        assert_eq!(SameSite::Lax.as_str(), "Lax");
        assert_eq!(SameSite::None.as_str(), "None");
    }

    #[tokio::test]
    async fn test_in_memory_store() {
        let store = InMemorySessionStore::new();
        let config = SessionConfig::default();
        let user_id = Uuid::new_v4();
        let session = Session::new(user_id, &config);
        let session_id = session.id.clone();

        store.create(session.clone()).await.expect("Create failed");

        let retrieved = store.get(&session_id).await.expect("Get failed");
        assert!(retrieved.is_some());
        assert_eq!(retrieved.as_ref().map(|s| &s.id), Some(&session_id));

        store.delete(&session_id).await.expect("Delete failed");
        let deleted = store.get(&session_id).await.expect("Get failed");
        assert!(deleted.is_none());
    }

    #[tokio::test]
    async fn test_session_manager_create() {
        let store = InMemorySessionStore::new();
        let config = SessionConfig::default();
        let manager = SessionManager::new(store, config);
        let user_id = Uuid::new_v4();

        let session = manager
            .create_session(user_id, Some("127.0.0.1".into()), Some("Test Agent"), false)
            .await
            .expect("Create failed");

        assert_eq!(session.user_id, user_id);
        assert!(session.is_valid());
    }

    #[tokio::test]
    async fn test_session_manager_validate() {
        let store = InMemorySessionStore::new();
        let config = SessionConfig::default();
        let manager = SessionManager::new(store, config);
        let user_id = Uuid::new_v4();

        let session = manager
            .create_session(user_id, None, None, false)
            .await
            .expect("Create failed");

        let validated = manager
            .validate_session(&session.id)
            .await
            .expect("Validate failed");
        assert!(validated.is_some());

        let invalid = manager
            .validate_session("nonexistent")
            .await
            .expect("Validate failed");
        assert!(invalid.is_none());
    }

    #[tokio::test]
    async fn test_session_manager_revoke() {
        let store = InMemorySessionStore::new();
        let config = SessionConfig::default();
        let manager = SessionManager::new(store, config);
        let user_id = Uuid::new_v4();

        let session = manager
            .create_session(user_id, None, None, false)
            .await
            .expect("Create failed");

        let revoked = manager
            .revoke_session(&session.id)
            .await
            .expect("Revoke failed");
        assert!(revoked);

        let validated = manager
            .validate_session(&session.id)
            .await
            .expect("Validate failed");
        assert!(validated.is_none());
    }

    #[tokio::test]
    async fn test_concurrent_session_limit() {
        let store = InMemorySessionStore::new();
        let config = SessionConfig {
            max_concurrent_sessions: 2,
            ..Default::default()
        };
        let manager = SessionManager::new(store, config);
        let user_id = Uuid::new_v4();

        let s1 = manager
            .create_session(user_id, None, None, false)
            .await
            .expect("Create failed");
        let s2 = manager
            .create_session(user_id, None, None, false)
            .await
            .expect("Create failed");
        let s3 = manager
            .create_session(user_id, None, None, false)
            .await
            .expect("Create failed");

        let sessions = manager
            .get_user_sessions(user_id)
            .await
            .expect("Get sessions failed");
        assert_eq!(sessions.len(), 2);

        let ids: Vec<_> = sessions.iter().map(|s| s.id.clone()).collect();
        assert!(!ids.contains(&s1.id));
        assert!(ids.contains(&s2.id));
        assert!(ids.contains(&s3.id));
    }
}

mod session_config;
mod same_site;
mod from_user_agent;
mod with_ip;
mod create;
#[cfg(feature = "cache")]
pub(crate) use create::evictions;
mod create_session;

pub use create_session::*;
