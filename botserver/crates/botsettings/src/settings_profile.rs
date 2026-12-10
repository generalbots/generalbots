use axum::{
    extract::State,
    http::StatusCode,
    response::{Html, IntoResponse},
};
use diesel::prelude::*;
use serde::Deserialize;
use std::sync::Arc;

use botcore::shared::state::AppState;

use crate::settings_api::{get_conn, read_pref, resolve_user_id, write_pref};

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// GET /api/user/profile — the caller's own profile (fix #830: resolved from
/// the bearer session, never the first user row).
pub async fn user_profile_get(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let mut conn = match get_conn(&state) {
        Some(c) => c,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Html("Database unavailable".to_string()),
            )
        }
    };

    let user_id = match resolve_user_id(&state, &headers) {
        Ok(id) => id,
        Err(e) => return e,
    };

    #[derive(Debug, diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct UserRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        username: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        email: String,
    }

    let user: Option<UserRow> =
        match diesel::sql_query("SELECT username, email FROM users WHERE id = $1")
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .get_result::<UserRow>(&mut conn)
        {
            Ok(u) => Some(u),
            Err(e) => {
                log::debug!("user lookup failed: {e}");
                None
            }
        };

    let display_name = read_pref(&mut conn, user_id, "display_name")
        .as_str()
        .unwrap_or("")
        .to_string();
    let bio = read_pref(&mut conn, user_id, "bio")
        .as_str()
        .unwrap_or("")
        .to_string();
    let phone = read_pref(&mut conn, user_id, "phone")
        .as_str()
        .unwrap_or("")
        .to_string();
    let location = read_pref(&mut conn, user_id, "location")
        .as_str()
        .unwrap_or("")
        .to_string();
    let website = read_pref(&mut conn, user_id, "website")
        .as_str()
        .unwrap_or("")
        .to_string();
    let timezone = read_pref(&mut conn, user_id, "timezone")
        .as_str()
        .unwrap_or("UTC")
        .to_string();

    match user {
        Some(u) => (
            StatusCode::OK,
            Html(format!(
                r#"<div class="profile-fields">
    <div class="form-group"><label>Username</label><input type="text" name="username" value="{username}" readonly></div>
    <div class="form-group"><label>Email</label><input type="email" name="email" value="{email}"></div>
    <div class="form-group"><label>Display Name</label><input type="text" name="display_name" value="{display_name}"></div>
    <div class="form-group"><label>Bio</label><textarea name="bio" rows="3">{bio}</textarea></div>
    <div class="form-group"><label>Phone</label><input type="text" name="phone" value="{phone}"></div>
    <div class="form-group"><label>Location</label><input type="text" name="location" value="{location}"></div>
    <div class="form-group"><label>Website</label><input type="text" name="website" value="{website}"></div>
    <div class="form-group"><label>Timezone</label><input type="text" name="timezone" value="{timezone}"></div>
</div>"#,
                username = html_escape(&u.username),
                email = html_escape(&u.email),
                display_name = html_escape(&display_name),
                bio = html_escape(&bio),
                phone = html_escape(&phone),
                location = html_escape(&location),
                website = html_escape(&website),
                timezone = html_escape(&timezone),
            )),
        ),
        None => (StatusCode::OK, Html(String::new())),
    }
}

#[derive(Deserialize)]
pub struct ProfileForm {
    pub username: Option<String>,
    pub email: Option<String>,
    pub display_name: Option<String>,
    pub bio: Option<String>,
    pub phone: Option<String>,
    pub location: Option<String>,
    pub website: Option<String>,
    pub timezone: Option<String>,
}

/// PUT /api/user/profile — persists the caller's editable profile fields.
pub async fn user_profile_put(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    axum::extract::Form(form): axum::extract::Form<ProfileForm>,
) -> impl IntoResponse {
    let mut conn = match get_conn(&state) {
        Some(c) => c,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Html("Database unavailable".to_string()),
            )
        }
    };

    let user_id = match resolve_user_id(&state, &headers) {
        Ok(id) => id,
        Err(e) => return e,
    };

    if let Some(email) = form.email.as_deref() {
        let email = email.trim();
        if !email.is_empty() {
            // #1943 — `users.email` is UNIQUE. Guard the write so an address
            // already owned by another row is skipped with a clear log instead
            // of raising a raw `users_email_key` violation every profile save.
            let updated = diesel::sql_query(
                "UPDATE users SET email = $1, updated_at = NOW() \
                 WHERE id = $2 AND NOT EXISTS ( \
                   SELECT 1 FROM users other \
                   WHERE other.id <> $2 AND lower(other.email) = lower($1))",
            )
            .bind::<diesel::sql_types::Text, _>(email)
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .execute(&mut conn);

            // #3009/#3010 — CodeQL rust/cleartext-logging: the botlog facade
            // scrubs the identifier and the address before they are emitted.
            match updated {
                Ok(0) => botlog::safe_warn!(
                    "Profile email update skipped for user {user_id}: {email} is already in use"
                ),
                Ok(_) => {}
                Err(e) => {
                    botlog::safe_warn!("Profile email update failed for user {user_id}: {e}")
                }
            }
        }
    }

    for (key, value) in [
        ("display_name", form.display_name.as_deref()),
        ("bio", form.bio.as_deref()),
        ("phone", form.phone.as_deref()),
        ("location", form.location.as_deref()),
        ("website", form.website.as_deref()),
        ("timezone", form.timezone.as_deref()),
    ] {
        if let Some(v) = value {
            if !v.trim().is_empty() {
                write_pref(&mut conn, user_id, key, &serde_json::json!(v));
            }
        }
    }

    (StatusCode::OK, Html("Profile updated".to_string()))
}

#[derive(Deserialize)]
pub struct PasswordForm {
    pub current_password: Option<String>,
    pub new_password: Option<String>,
    pub confirm_password: Option<String>,
}

/// POST /api/user/password — the Settings form. One change updates the login
/// password (directory) and every local mailbox (Stalwart + the sealed row), so
/// the two credentials a person owns cannot drift apart.
pub async fn user_password(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    axum::extract::Form(form): axum::extract::Form<PasswordForm>,
) -> axum::response::Response {
    let current = form.current_password.unwrap_or_else(String::new);
    if current.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Html("Current password is required".to_string()),
        )
            .into_response();
    }

    let new_pass = form.new_password.unwrap_or_else(String::new);
    let confirm = form.confirm_password.unwrap_or_else(String::new);
    if new_pass.len() < 8 {
        return (
            StatusCode::BAD_REQUEST,
            Html("Password must be at least 8 characters".to_string()),
        )
            .into_response();
    }
    if new_pass != confirm {
        return (
            StatusCode::BAD_REQUEST,
            Html("Passwords do not match".to_string()),
        )
            .into_response();
    }

    // The Settings app sends the bearer token; a direct form post can carry
    // only the HttpOnly suite cookie. Resolve both through the session store.
    let session = botcoredirectory::auth_routes::resolve_headers_user(&headers);
    let (email, directory_id) = match session {
        Some(user) if !user.email.trim().is_empty() => (user.email.clone(), Some(user.user_id)),
        _ => match resolve_user_id(&state, &headers) {
            Ok(user_id) => match user_email(&state, user_id) {
                Some(email) => (email, None),
                None => {
                    return (
                        StatusCode::UNAUTHORIZED,
                        Html("Sign in again to change your password".to_string()),
                    )
                        .into_response()
                }
            },
            Err(error) => return error.into_response(),
        },
    };

    match botcoredirectory::auth_routes::change_credentials(
        &state,
        &email,
        directory_id.as_deref().filter(|id| !id.is_empty()),
        &current,
        &new_pass,
    )
    .await
    {
        Ok(change) => {
            let mailboxes = change.mailboxes_updated;
            let body = if mailboxes == 0 {
                "Password updated for login.".to_string()
            } else {
                format!("Password updated for login and {mailboxes} mailbox(es).")
            };
            let mut response = (StatusCode::OK, Html(body)).into_response();
            if let Ok(value) = axum::http::HeaderValue::from_str(&mailboxes.to_string()) {
                response.headers_mut().insert("X-Mailboxes-Updated", value);
            }
            response
        }
        Err(error) => {
            let status = match &error {
                botcoredirectory::auth_routes::CredentialError::DirectoryUnavailable
                | botcoredirectory::auth_routes::CredentialError::MailUnavailable(_) => {
                    StatusCode::SERVICE_UNAVAILABLE
                }
                botcoredirectory::auth_routes::CredentialError::Storage => {
                    StatusCode::INTERNAL_SERVER_ERROR
                }
                _ => StatusCode::BAD_REQUEST,
            };
            (status, Html(error.message().to_string())).into_response()
        }
    }
}

/// The account's address, used when the token has no session payload.
fn user_email(state: &Arc<AppState>, user_id: uuid::Uuid) -> Option<String> {
    let mut conn = get_conn(state)?;
    #[derive(diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct EmailRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        email: String,
    }
    diesel::sql_query("SELECT email FROM users WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result::<EmailRow>(&mut conn)
        .ok()
        .map(|row| row.email)
}

#[derive(Deserialize)]
pub struct DesktopsState {
    pub desktops: Option<serde_json::Value>,
    pub current: Option<i64>,
    pub windows: Option<serde_json::Value>,
}

/// #1434 — GET /api/user/desktops: the caller's persisted virtual-desktop
/// state (desktops, active index, window assignments + deep-link params) so
/// a reload, a new device or a relogin restores the session.
pub async fn user_desktops_get(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    let Some(mut conn) = get_conn(&state) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Html("Database unavailable".to_string()),
        )
            .into_response();
    };
    let user_id = match resolve_user_id(&state, &headers) {
        Ok(id) => id,
        Err(e) => return e.into_response(),
    };
    let raw = read_pref(&mut conn, user_id, "gb-desktops");
    if raw.is_null() {
        return axum::Json(serde_json::json!({ "found": false })).into_response();
    }
    axum::Json(serde_json::json!({ "found": true, "state": raw })).into_response()
}

/// #1434 — PUT /api/user/desktops: persists the caller's virtual-desktop
/// state keyed per user (survives reloads/relogins); the frontend mirrors it
/// debounced on every open/move/close.
pub async fn user_desktops_put(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    axum::Json(body): axum::Json<DesktopsState>,
) -> axum::response::Response {
    let Some(mut conn) = get_conn(&state) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Html("Database unavailable".to_string()),
        )
            .into_response();
    };
    let user_id = match resolve_user_id(&state, &headers) {
        Ok(id) => id,
        Err(e) => return e.into_response(),
    };
    let mut state_value = serde_json::Map::new();
    if let Some(desktops) = body.desktops {
        state_value.insert("desktops".to_string(), desktops);
    }
    if let Some(current) = body.current {
        state_value.insert("current".to_string(), serde_json::json!(current));
    }
    if let Some(windows) = body.windows {
        state_value.insert("windows".to_string(), windows);
    }
    if state_value.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Html("Nothing to persist".to_string()),
        )
            .into_response();
    }
    write_pref(
        &mut conn,
        user_id,
        "gb-desktops",
        &serde_json::Value::Object(state_value),
    );
    (StatusCode::OK, Html("Desktops updated".to_string())).into_response()
}
