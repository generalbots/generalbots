//! Pairing the browser extension with the signed-in web account.
//!
//! The web UI creates a short-lived code for the authenticated person. The
//! extension posts that code to `/api/ai-accounts/free/pair` and receives a
//! fresh suite session token, so the user never copies a JWT by hand.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use botcore::shared::state::AppState;
use diesel::RunQueryDsl;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

const CODE_TTL_SECS: i64 = 10 * 60;

struct Pairing {
    user_id: Uuid,
    expires_at: i64,
}

static PAIRINGS: LazyLock<Mutex<HashMap<String, Pairing>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn normalize_code(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn prune(now: i64) {
    if let Ok(mut pairings) = PAIRINGS.lock() {
        pairings.retain(|_, pairing| pairing.expires_at > now);
    }
}

fn new_code() -> String {
    let raw = Uuid::new_v4().simple().to_string().to_uppercase();
    format!("{}-{}-{}", &raw[0..4], &raw[4..8], &raw[8..12])
}

/// Creates a single active pairing code for `user_id`, invalidating older
/// codes that belonged to the same person.
pub(super) fn create_pairing_code(user_id: Uuid) -> String {
    let now = now();
    prune(now);
    let code = new_code();
    if let Ok(mut pairings) = PAIRINGS.lock() {
        pairings.retain(|_, pairing| pairing.user_id != user_id);
        pairings.insert(
            normalize_code(&code),
            Pairing {
                user_id,
                expires_at: now + CODE_TTL_SECS,
            },
        );
    }
    code
}

pub(super) fn active_pairing_code(user_id: Uuid) -> Option<String> {
    let now = now();
    prune(now);
    let pairings = PAIRINGS.lock().ok()?;
    pairings.iter().find_map(|(code, pairing)| {
        (pairing.user_id == user_id).then(|| {
            format!("{}-{}-{}", &code[0..4], &code[4..8], &code[8..12])
        })
    })
}

pub(super) fn clear_pairing_for_user(user_id: Uuid) {
    if let Ok(mut pairings) = PAIRINGS.lock() {
        pairings.retain(|_, pairing| pairing.user_id != user_id);
    }
}

#[derive(Debug, Deserialize)]
pub struct PairBody {
    pub code: String,
}

fn pair_error(status: StatusCode, message: &str) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "error": message })))
}

fn user_email(state: &AppState, user_id: Uuid) -> String {
    #[derive(diesel::QueryableByName)]
    struct EmailRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        email: String,
    }
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(_) => return "user@localhost".to_string(),
    };
    diesel::sql_query("SELECT email FROM users WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result::<EmailRow>(&mut conn)
        .map(|row| row.email)
        .unwrap_or_else(|_| "user@localhost".to_string())
}

/// POST /api/ai-accounts/free/pair — redeem a pairing code for a suite token.
pub async fn pair_free(
    State(state): State<Arc<AppState>>,
    Json(body): Json<PairBody>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let code = normalize_code(&body.code);
    if code.is_empty() {
        return Err(pair_error(
            StatusCode::BAD_REQUEST,
            "Enter the pairing code shown in General Bots Settings.",
        ));
    }
    let now = now();
    prune(now);
    let pairing = match PAIRINGS.lock() {
        Ok(mut pairings) => pairings.remove(&code),
        Err(_) => {
            return Err(pair_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Pairing is unavailable right now.",
            ))
        }
    };
    let Some(pairing) = pairing else {
        return Err(pair_error(
            StatusCode::BAD_REQUEST,
            "This pairing code is invalid or already used.",
        ));
    };
    if pairing.expires_at <= now {
        return Err(pair_error(
            StatusCode::BAD_REQUEST,
            "This pairing code expired. Generate a new one in Settings.",
        ));
    }
    let email = user_email(&state, pairing.user_id);
    let role = crate::security::user_role::resolve_user_role(&state.conn, pairing.user_id);
    let token = crate::main_module::routes::cloud_sso_handler::session::create_suite_session(
        &email,
        &pairing.user_id.to_string(),
        None,
        vec![role],
        None,
    )
    .await;
    Ok(Json(json!({
        "success": true,
        "access_token": token,
        "user_id": pairing.user_id,
        "email": email,
    })))
}
