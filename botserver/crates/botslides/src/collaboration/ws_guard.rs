//! Authorization and presence bookkeeping shared by the Slides live socket.

use crate::access::can_join_deck_collab;
use crate::auth::SlidesUser;
use crate::storage::DriveOps;
use crate::SlidesState;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

use super::{get_presence, UserPresence};

fn forbidden_deck() -> Response {
    (
        StatusCode::FORBIDDEN,
        [
            ("x-auth-error", "forbidden_resource"),
            ("x-auth-reason", "deck_access_denied"),
        ],
        axum::Json(serde_json::json!({
            "error": "deck_access_denied",
            "code": "slides_ws_forbidden",
            "reason": "deck_access_denied",
        })),
    )
        .into_response()
}

pub(super) async fn authorize_slides_ws<D: DriveOps + Send + Sync + 'static>(
    state: &SlidesState<D>,
    presentation_id: &str,
    identity: &(String, String),
) -> Result<(), Response> {
    let user = SlidesUser::verified(identity.0.clone(), identity.1.clone());
    let allowed = match user {
        Some(user) => can_join_deck_collab(state, presentation_id, &user).await,
        None => false,
    };
    if allowed {
        Ok(())
    } else {
        log::warn!("slides ws refused for presentation {presentation_id}: deck_access_denied");
        Err(forbidden_deck())
    }
}

pub(super) async fn register_slides_presence(
    presentation_id: &str,
    user_id: &str,
    user_name: &str,
    user_color: &str,
) {
    let mut presence = get_presence().write().await;
    let users = presence.entry(presentation_id.to_string()).or_default();
    users.retain(|member| member.user_id != user_id);
    users.push(UserPresence {
        user_id: user_id.to_string(),
        user_name: user_name.to_string(),
        user_color: user_color.to_string(),
        current_slide: Some(0),
        current_element: None,
        last_active: chrono::Utc::now(),
        status: "active".to_string(),
    });
}

pub(super) async fn mark_slides_presence_active(presentation_id: &str, user_id: &str) {
    let mut presence = get_presence().write().await;
    if let Some(users) = presence.get_mut(presentation_id) {
        for user in users.iter_mut().filter(|u| u.user_id == user_id) {
            user.last_active = chrono::Utc::now();
        }
    }
}
