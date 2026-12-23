//! Locked conversations (#1682): PIN hashing, short-lived unlock grants and
//! the lock/unlock endpoints. Split from `chat_history.rs` to keep both files
//! inside the repository's size limit.

use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use argon2::password_hash::{
    rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString,
};
use argon2::Argon2;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
    routing::post,
    Router,
};
use diesel::prelude::*;
use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};
use tokio::sync::Semaphore;
use uuid::Uuid;

use botcore::shared::state::AppState;

use super::chat_history::{bearer_user, db_error, HandlerError};

/// Idle lifetime of an unlock grant; the conversation re-locks itself after
/// this window without further reads (#1682).
const UNLOCK_TTL_SECS: i64 = 300;

// The ordinary API quota is too generous for PIN verification. Share one
// budget across a user's conversations, including concurrently open tabs.
fn check_pin_budget(user: Uuid) -> Result<(), HandlerError> {
    static LIMITER: std::sync::OnceLock<DefaultKeyedRateLimiter<Uuid>> = std::sync::OnceLock::new();
    static CHECKS: AtomicUsize = AtomicUsize::new(0);
    let limiter = LIMITER.get_or_init(|| {
        let attempts = NonZeroU32::new(5).unwrap_or(NonZeroU32::MIN);
        RateLimiter::keyed(Quota::per_minute(attempts))
    });
    if CHECKS.fetch_add(1, Ordering::Relaxed) % 256 == 255 {
        limiter.retain_recent();
    }
    limiter.check_key(&user).map_err(|_| {
        (
            StatusCode::TOO_MANY_REQUESTS,
            "Too many unlock attempts".to_string(),
        )
    })
}

// Keep memory-intensive PIN operations off async workers. The permit stays
// with the actual work if the client disconnects while it is running.
async fn run_pin_task<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, HandlerError> + Send + 'static,
) -> Result<T, HandlerError> {
    static WORKERS: Semaphore = Semaphore::const_new(4);
    let unavailable = || {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "PIN service busy".to_string(),
        )
    };
    let permit = WORKERS.try_acquire().map_err(|_| unavailable())?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        work()
    })
    .await
    .map_err(|_| unavailable())?
}

#[derive(Clone)]
struct UnlockGrant {
    session_id: Uuid,
    user_id: Uuid,
    // A new salt is generated whenever the PIN is set. Bind the grant to
    // that exact revision even across processes sharing the database.
    lock_revision: String,
    expires_at: chrono::DateTime<chrono::Utc>,
}

impl UnlockGrant {
    fn permits(&self, session_id: Uuid, user_id: Uuid, revision: &str) -> bool {
        self.session_id == session_id && self.user_id == user_id && self.lock_revision == revision
    }
}

fn unlock_grants() -> &'static std::sync::Mutex<HashMap<String, UnlockGrant>> {
    static GRANTS: std::sync::OnceLock<std::sync::Mutex<HashMap<String, UnlockGrant>>> =
        std::sync::OnceLock::new();
    GRANTS.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

/// Validates an unlock token for one session/user and extends its idle window.
pub(super) fn unlock_token_valid(
    token: &str,
    session_id: Uuid,
    user_id: Uuid,
    revision: &str,
) -> bool {
    let Ok(mut grants) = unlock_grants().lock() else {
        return false;
    };
    let now = chrono::Utc::now();
    grants.retain(|_, grant| grant.expires_at > now);
    match grants.get_mut(token) {
        Some(grant) if grant.permits(session_id, user_id, revision) => {
            grant.expires_at = now + chrono::Duration::seconds(UNLOCK_TTL_SECS);
            true
        }
        _ => false,
    }
}

#[derive(serde::Deserialize)]
struct LockSessionBody {
    pin: String,
}

fn pin_is_valid(pin: &str) -> bool {
    (4..=8).contains(&pin.len()) && pin.chars().all(|character| character.is_ascii_digit())
}

fn hash_pin(pin: &str) -> Result<String, HandlerError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(pin.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| {
            log::error!("PIN hash failed: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not store the conversation PIN".to_string(),
            )
        })
}

fn verify_pin(pin: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(pin.as_bytes(), &parsed)
        .is_ok()
}

async fn read_lock_body(request: axum::extract::Request) -> Result<LockSessionBody, HandlerError> {
    let bytes = axum::body::to_bytes(request.into_body(), 16 * 1024)
        .await
        .map_err(|_| (StatusCode::BAD_REQUEST, "bad body".to_string()))?;
    let body: LockSessionBody = serde_json::from_slice(&bytes)
        .map_err(|_| (StatusCode::BAD_REQUEST, "bad json".to_string()))?;
    if !pin_is_valid(&body.pin) {
        return Err((
            StatusCode::BAD_REQUEST,
            "PIN must be 4-8 digits".to_string(),
        ));
    }
    Ok(body)
}

fn set_session_lock(
    state: &Arc<AppState>,
    session_id: Uuid,
    user_uuid: Uuid,
    pin_hash: &str,
) -> Result<bool, HandlerError> {
    use botcoresession::schema::user_sessions;
    let mut conn = state.conn.get().map_err(|error| {
        log::error!("Chat lock DB pool error: {error}");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Database unavailable".to_string(),
        )
    })?;
    let updated = diesel::update(
        user_sessions::table
            .filter(user_sessions::id.eq(session_id))
            .filter(user_sessions::locked.eq(false))
            .filter(user_sessions::user_id.eq(user_uuid.to_string())),
    )
    .set((
        user_sessions::locked.eq(true),
        user_sessions::lock_pin_hash.eq(Some(pin_hash)),
        user_sessions::updated_at.eq(chrono::Utc::now()),
    ))
    .execute(&mut conn)
    .map_err(|error| db_error("set session lock", error.to_string()))?;
    Ok(updated > 0)
}

/// Locks one conversation behind a PIN (#1682). The PIN is Argon2-hashed; the
/// content itself stays encrypted at rest and hidden from every listing.
pub async fn handle_lock_chat_history_session(
    State(state): State<Arc<AppState>>,
    Path(session_id): Path<Uuid>,
    request: axum::extract::Request,
) -> Result<Json<serde_json::Value>, HandlerError> {
    let user_uuid = bearer_user(&request)?;
    let body = read_lock_body(request).await?;
    let updated = run_pin_task(move || {
        let hash = hash_pin(&body.pin)?;
        set_session_lock(&state, session_id, user_uuid, &hash)
    })
    .await?;
    if !updated {
        return Err((StatusCode::NOT_FOUND, "Conversation not found".to_string()));
    }
    Ok(Json(serde_json::json!({
        "locked": true,
        "session_id": session_id,
    })))
}

/// Unlocks a conversation after verifying the PIN. The listing stays filtered;
/// the client supplies the short-lived grant in X-GB-Conversation-Grant.
pub async fn handle_unlock_chat_history_session(
    State(state): State<Arc<AppState>>,
    Path(session_id): Path<Uuid>,
    request: axum::extract::Request,
) -> Result<Json<serde_json::Value>, HandlerError> {
    let user_uuid = bearer_user(&request)?;
    let body = read_lock_body(request).await?;
    check_pin_budget(user_uuid)?;
    let session = botcoresession::run_session_task(&state.session_manager, move |sm| {
        sm.get_session_by_id(session_id)
    })
    .await
    .map_err(|error| db_error("load session", error))?;
    let Some(sess) = session else {
        return Err((StatusCode::NOT_FOUND, "Conversation not found".to_string()));
    };
    if sess.user_id != user_uuid || !sess.locked {
        return Err((StatusCode::NOT_FOUND, "Conversation not found".to_string()));
    }
    let Some(lock_revision) = run_pin_task(move || {
        Ok(sess
            .lock_pin_hash
            .filter(|hash| verify_pin(&body.pin, hash)))
    })
    .await?
    else {
        return Err((StatusCode::FORBIDDEN, "Incorrect PIN".to_string()));
    };
    // The conversation stays locked in storage; the PIN only mints a
    // short-lived grant for reading it (idle re-lock).
    let token = Uuid::new_v4().to_string();
    if let Ok(mut grants) = unlock_grants().lock() {
        let now = chrono::Utc::now();
        grants.retain(|_, grant| grant.expires_at > now);
        grants.insert(
            token.clone(),
            UnlockGrant {
                session_id,
                user_id: user_uuid,
                lock_revision,
                expires_at: now + chrono::Duration::seconds(UNLOCK_TTL_SECS),
            },
        );
    } else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "Unlock unavailable".to_string(),
        ));
    }
    Ok(Json(serde_json::json!({
        "unlocked": true,
        "session_id": session_id,
        "unlock_token": token,
        "expires_in": UNLOCK_TTL_SECS,
    })))
}

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/chat/history/sessions/:session_id/lock",
            post(handle_lock_chat_history_session),
        )
        .route(
            "/api/chat/history/sessions/:session_id/unlock",
            post(handle_unlock_chat_history_session),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_attempts_share_a_user_budget_without_blocking_other_accounts() {
        let user = Uuid::new_v4();
        for _ in 0..5 {
            assert!(check_pin_budget(user).is_ok());
        }
        assert!(matches!(
            check_pin_budget(user),
            Err((StatusCode::TOO_MANY_REQUESTS, _))
        ));
        assert!(check_pin_budget(Uuid::new_v4()).is_ok());
    }

    #[test]
    fn pin_input_is_bounded_and_ascii_only() {
        for valid in ["0123", "12345678"] {
            assert!(pin_is_valid(valid));
        }
        for invalid in ["123", "123456789", "12 4", "1234\n", "１２３４"] {
            assert!(!pin_is_valid(invalid));
        }
    }

    #[test]
    fn grants_are_scoped_to_the_owner_conversation_and_lock_revision() {
        let session = Uuid::new_v4();
        let user = Uuid::new_v4();
        let grant = UnlockGrant {
            session_id: session,
            user_id: user,
            lock_revision: "first".into(),
            expires_at: chrono::Utc::now() + chrono::Duration::seconds(UNLOCK_TTL_SECS),
        };
        assert!(grant.permits(session, user, "first"));
        assert!(!grant.permits(session, user, "second"));
        assert!(!grant.permits(Uuid::new_v4(), user, "first"));
        assert!(!grant.permits(session, Uuid::new_v4(), "first"));
    }
}
