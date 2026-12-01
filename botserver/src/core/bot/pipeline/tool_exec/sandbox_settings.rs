//! Where a run's sandbox selection comes from (#3101).
//!
//! Three layers decide, most specific first: a per-run override carried by the
//! run request, the session's setting, the agent's setting. When none is set
//! the configured default applies, which the registry owns.
//!
//! The session setting lives in the same Valkey shape the composer's Agent/VM
//! toggle uses, so a conversation is the single source of truth for its own
//! backend and switching backend mid-run records the new backend on the next
//! step. The agent setting is a normal bot-config key read through
//! `ConfigManager`, so an operator sets it once per bot and every session of
//! that bot inherits it.
//!
//! Nothing here resolves a name. A blank, unknown or misspelled value travels
//! into [`SandboxSelection`] untouched and `selection.rs` decides, so the
//! refusal names the layer that carried the bad value instead of silently
//! landing on `local`.

use std::sync::Arc;

use botcore::config::ConfigManager;
use botcore::shared::state::AppState;
use uuid::Uuid;

use crate::core::sandbox::selection::SandboxSelection;

/// Bot-config key carrying the agent's backend choice.
pub const AGENT_CONFIG_KEY: &str = "sandbox-backend";

/// Valkey key of one session's backend choice. It mirrors the
/// `chat_controls:{user}:{session}` shape: one small JSON per conversation.
fn session_key(user_id: Uuid, session_id: &str) -> String {
    format!("sandbox_session:{user_id}:{session_id}")
}

/// The agent's setting, when the bot configures one.
async fn agent_backend(state: &Arc<AppState>, bot_id: Uuid) -> Option<String> {
    let config = ConfigManager::new(state.conn.clone());
    match config.get_bot_config_value(&bot_id, AGENT_CONFIG_KEY) {
        Ok(value) if !value.trim().is_empty() => Some(value.trim().to_string()),
        Ok(_) => None,
        Err(error) => {
            botlog::safe_debug!("no agent sandbox backend for bot {bot_id}: {error}");
            None
        }
    }
}

/// The session's setting, when the conversation picked one.
#[cfg(feature = "cache")]
async fn session_backend(state: &Arc<AppState>, user_id: Uuid, session_id: &str) -> Option<String> {
    use super::super::turn_watch::{bounded, REDIS_STEP_LIMIT};
    let cache = state.cache.as_ref()?;
    let key = session_key(user_id, session_id);
    let raw = bounded("sandbox session read", REDIS_STEP_LIMIT, async {
        let mut conn = cache.get_multiplexed_async_connection().await.ok()?;
        let raw: Option<String> = redis::cmd("GET")
            .arg(&key)
            .query_async(&mut conn)
            .await
            .ok()?;
        raw
    })
    .await
    .flatten()?;
    let payload: serde_json::Value = serde_json::from_str(&raw).ok()?;
    payload
        .get("backend")
        .and_then(|value| value.as_str())
        .map(str::to_string)
}

/// A node without a cache keeps no per-session state, so the agent setting or
/// the configured default applies. The call still names what it could not
/// read, so a debug run explains why a session layer was skipped.
#[cfg(not(feature = "cache"))]
async fn session_backend(state: &Arc<AppState>, user_id: Uuid, session_id: &str) -> Option<String> {
    let bucket = state.bucket_name.clone();
    botlog::safe_debug!(
        "no cache on this node (bucket {bucket}); the sandbox session layer of session \
         {session_id} for user {user_id} is skipped"
    );
    None
}

/// The three layers for one run, in the order [`SandboxSelection`] reads them.
///
/// `run_override` is the per-run override a run request carries; it wins over
/// every stored setting and is recorded on the step next to the backend that
/// actually ran.
pub async fn selection_for(
    state: &Arc<AppState>,
    bot_id: Uuid,
    user_id: Option<Uuid>,
    session_id: Option<&str>,
    run_override: Option<&str>,
) -> SandboxSelection {
    let session = match (user_id, session_id) {
        (Some(user_id), Some(session_id)) => session_backend(state, user_id, session_id).await,
        _ => None,
    };
    SandboxSelection {
        agent: agent_backend(state, bot_id).await,
        session,
        run: run_override.map(str::to_string),
    }
}

/// Stores the session's choice. `None` clears it, so the agent setting or the
/// configured default applies again.
///
/// Returns `false` when this node keeps no per-session state, which the caller
/// reports instead of pretending the switch stuck.
pub async fn write_session_backend(
    state: &Arc<AppState>,
    user_id: Uuid,
    session_id: &str,
    backend: Option<&str>,
) -> bool {
    let chosen = backend.unwrap_or("the configured default");
    #[cfg(feature = "cache")]
    {
        use super::super::turn_watch::{bounded, REDIS_STEP_LIMIT};
        let Some(cache) = state.cache.as_ref() else {
            botlog::safe_info!(
                "no cache configured; the sandbox backend '{chosen}' for session {session_id} was not stored"
            );
            return false;
        };
        let key = session_key(user_id, session_id);
        let payload = match backend {
            Some(backend) => serde_json::json!({ "backend": backend }).to_string(),
            None => String::new(),
        };
        bounded("sandbox session write", REDIS_STEP_LIMIT, async {
            let Ok(mut conn) = cache.get_multiplexed_async_connection().await else {
                return;
            };
            let written: Result<(), redis::RedisError> = if payload.is_empty() {
                redis::cmd("DEL").arg(&key).query_async(&mut conn).await
            } else {
                redis::cmd("SET")
                    .arg(&key)
                    .arg(&payload)
                    .query_async(&mut conn)
                    .await
            };
            if let Err(error) = written {
                botlog::safe_warn!("sandbox session write failed for {key}: {error}");
            }
        })
        .await;
        true
    }
    #[cfg(not(feature = "cache"))]
    {
        let registry = super::sandbox::registry(state).await;
        botlog::safe_info!(
            "no cache on this node; the sandbox backend '{chosen}' for session {session_id} \
             of user {user_id} was not stored (registry available: {})",
            registry.is_some()
        );
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{session_key, AGENT_CONFIG_KEY};

    #[test]
    fn the_session_key_is_scoped_to_one_user_and_one_conversation() {
        let user = uuid::Uuid::nil();
        let key = session_key(user, "abc");
        assert!(key.starts_with("sandbox_session:"));
        assert!(key.ends_with(":abc"));
        assert_ne!(session_key(user, "abc"), session_key(user, "abd"));
    }

    #[test]
    fn the_agent_key_is_a_plain_config_key() {
        assert_eq!(AGENT_CONFIG_KEY, "sandbox-backend");
    }
}
