//! HTTP handlers for persisted sample workday runs, colleague credentials,
//! working Drive copies, workflow transitions and live refresh (#4244).

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use botcore::shared::state::AppState;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use super::workday_ops::run_summary;
use super::workday_store::{
    self, load_run, resolve_sample_session, sign_in_participant, SampleSession, SignInFailure,
};

#[derive(Clone)]
pub(super) enum Actor {
    Owner { user_id: Uuid },
    Colleague { session: SampleSession },
}

impl Actor {
    pub(super) fn role(&self) -> &str {
        match self {
            Actor::Owner { .. } => "learner",
            Actor::Colleague { session } => &session.role,
        }
    }

    pub(super) fn owner_user_id(&self) -> Option<Uuid> {
        match self {
            Actor::Owner { user_id } => Some(*user_id),
            Actor::Colleague { .. } => None,
        }
    }

    pub(super) fn participant_id(&self) -> Option<Uuid> {
        match self {
            Actor::Owner { .. } => None,
            Actor::Colleague { session } => Some(session.participant_id),
        }
    }

    pub(super) fn email(&self) -> Option<&str> {
        match self {
            Actor::Owner { .. } => None,
            Actor::Colleague { session } => Some(session.email.as_str()),
        }
    }
}

pub(super) fn bearer(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer ").or_else(|| value.strip_prefix("bearer ")))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub(super) fn cookie_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|cookies| {
            cookies.split(';').find_map(|pair| {
                let (name, value) = pair.trim().split_once('=')?;
                (name == "gb-access-token" && !value.is_empty()).then(|| value.trim().to_string())
            })
        })
}

pub(super) fn resolve_actor(
    state: &AppState,
    headers: &HeaderMap,
    token_override: Option<&str>,
) -> Option<Actor> {
    // One credential per request: an explicit query/header token wins; only
    // when neither is present do we read the ordinary same-origin cookie.
    let token = token_override
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| bearer(headers))
        .or_else(|| cookie_token(headers))?;
    if token.starts_with("gbs_") {
        // Training colleague credentials never enter ordinary owner auth.
        return resolve_sample_session(&state.conn, &token)
            .ok()
            .flatten()
            .map(|session| Actor::Colleague { session });
    }
    let mut copy = headers.clone();
    let value = HeaderValue::from_str(&format!("Bearer {}", token.trim())).ok()?;
    copy.insert(header::AUTHORIZATION, value);
    let user_id = super::super::custom_instructions::authed_user(&copy)?;
    Some(Actor::Owner { user_id })
}

pub(super) fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({"error": "unauthorized", "message": "authentication required"})),
    )
        .into_response()
}

pub(super) fn forbidden(message: &str) -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(json!({"error": "forbidden", "message": message})),
    )
        .into_response()
}

pub(super) fn not_found(message: &str) -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(json!({"error": "not_found", "message": message})),
    )
        .into_response()
}

pub(super) fn bad_request(error: &str, message: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({"error": error, "message": message})),
    )
        .into_response()
}

pub(super) fn parse_run_id(raw: &str) -> Result<Uuid, Response> {
    Uuid::parse_str(raw).map_err(|_| not_found("sample run was not found"))
}

pub(super) fn parse_participant_id(raw: &str) -> Result<Uuid, Response> {
    Uuid::parse_str(raw).map_err(|_| not_found("sample participant was not found"))
}

pub(super) fn authorize_run(state: &AppState, actor: &Actor, run_id: Uuid) -> Result<workday_store::RunRow, Response> {
    let run = load_run(&state.conn, run_id)
        .ok()
        .flatten()
        .ok_or_else(|| not_found("sample run was not found"))?;
    match actor {
        Actor::Owner { user_id } => {
            if run.owner_user_id != *user_id {
                return Err(forbidden("this sample run belongs to another user"));
            }
            if run.status != "active" {
                return Err(forbidden("sample run is not active"));
            }
            Ok(run)
        }
        Actor::Colleague { session } => {
            if session.run_id == run.id && run.status == "active" {
                Ok(run)
            } else {
                Err(forbidden("colleague access is not valid for this run"))
            }
        }
    }
}

pub(super) fn require_owner(actor: &Actor) -> Result<Uuid, Response> {
    match actor {
        Actor::Owner { user_id } => Ok(*user_id),
        Actor::Colleague { .. } => Err(forbidden("only the run owner may perform this action")),
    }
}

pub(super) fn no_store_json(status: StatusCode, body: serde_json::Value) -> Response {
    let mut response = (status, Json(body)).into_response();
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store, no-cache, must-revalidate, private"),
    );
    response.headers_mut().insert(
        header::PRAGMA,
        HeaderValue::from_static("no-cache"),
    );
    response
}

pub(super) fn idempotency_key(headers: &HeaderMap) -> Option<String> {
    headers
        .get("Idempotency-Key")
        .or_else(|| headers.get("X-Idempotency-Key"))
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 200)
        .map(str::to_string)
}

pub async fn handle_status(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(run_raw): Path<String>,
) -> Response {
    let Some(actor) = resolve_actor(&state, &headers, None) else {
        return unauthorized();
    };
    let run_id = match parse_run_id(&run_raw) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let run = match authorize_run(&state, &actor, run_id) {
        Ok(run) => run,
        Err(response) => return response,
    };
    let summary = run_summary(&state, run.owner_user_id, &run);
    let run_value = summary.clone();
    let mut payload = summary;
    if let Some(obj) = payload.as_object_mut() {
        obj.insert("ok".to_string(), json!(true));
        obj.insert("role".to_string(), json!(actor.role()));
        obj.insert("run".to_string(), run_value);
    }
    (StatusCode::OK, Json(payload)).into_response()
}

#[derive(Deserialize)]
pub struct SignInBody {
    pub email: String,
    pub password: String,
}

pub async fn handle_sign_in(
    State(state): State<Arc<AppState>>,
    Json(body): Json<SignInBody>,
) -> Response {
    if body.email.trim().is_empty() || body.password.is_empty() {
        return bad_request("invalid_credentials", "email and password are required");
    }
    match sign_in_participant(&state.conn, body.email.trim(), &body.password) {
        Ok((session, token)) => no_store_json(
            StatusCode::OK,
            json!({
                "ok": true,
                "token": token,
                "run_id": session.run_id,
                "participant_id": session.participant_id,
                "role": session.role,
                "display_name": session.display_name,
                "email": session.email,
                "expires_in": workday_model_session_ttl()
            }),
        ),
        Err(SignInFailure::Invalid) => (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "invalid_credentials", "message": "Invalid email or password"})),
        )
            .into_response(),
        Err(SignInFailure::Expired) => (
            StatusCode::FORBIDDEN,
            Json(json!({"error": "credential_expired", "message": "The training credential expired or was revoked. Ask the run owner to issue a new one."})),
        )
            .into_response(),
        Err(SignInFailure::Storage(error)) => {
            log::warn!("sample-workday sign-in storage error: {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error": "service_unavailable", "message": "Sample sign-in is unavailable"})),
            )
                .into_response()
        }
    }
}

fn workday_model_session_ttl() -> i64 {
    super::workday_model::SESSION_TTL_SECS
}

pub use super::workday_route_credentials::{
    handle_credentials, handle_reset, handle_revoke, ResetBody,
};
pub use super::workday_route_drive::{
    handle_drive_content, handle_drive_list, handle_drive_update, DriveQuery, DriveUpdateBody,
};
pub use super::workday_route_events::{handle_events, EventsQuery};
pub use super::workday_route_records::{
    handle_records, handle_transition, RecordsQuery, TransitionBody,
};
