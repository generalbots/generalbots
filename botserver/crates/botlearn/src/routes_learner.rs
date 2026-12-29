use axum::{
    extract::{Extension, Path},
    http::{HeaderMap, StatusCode},
    Json,
};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde_json::Value;
use uuid::Uuid;

use crate::durability::{self, assessments, journey, LearnError};
use crate::routes_learn_auth::require_user;
use crate::types::QuizSubmission;

type Response<T> = Result<Json<T>, (StatusCode, String)>;

pub(crate) fn learner<T>(
    user: &AuthenticatedUser,
    headers: &HeaderMap,
    action: impl FnOnce(&mut diesel::PgConnection, Uuid, Option<Uuid>) -> Result<T, LearnError>,
) -> Response<T> {
    let id = require_user(headers, user)?;
    if !durability::configured().map_err(LearnError::into_http)? {
        return Err((StatusCode::SERVICE_UNAVAILABLE, "Learn storage unavailable".into()));
    }
    let mut conn = durability::connection().map_err(LearnError::into_http)?;
    let scope = durability::workspace_from_headers(headers, &mut conn);
    action(&mut conn, id, scope).map(Json).map_err(LearnError::into_http)
}

pub(crate) async fn quizzes(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(course): Path<Uuid>,
) -> Response<Vec<Value>> {
    learner(&user, &headers, |db, id, scope| assessments::list(db, id, scope, course))
}

pub(crate) async fn start(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(quiz): Path<Uuid>,
) -> Response<Value> {
    learner(&user, &headers, |db, id, scope| assessments::attempt(db, id, scope, quiz, None))
}

pub(crate) async fn submit(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(quiz): Path<Uuid>,
    Json(payload): Json<QuizSubmission>,
) -> Response<Value> {
    learner(&user, &headers, |db, id, scope| assessments::attempt(db, id, scope, quiz, Some(payload)))
}

pub(crate) async fn paths(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Response<Vec<Value>> {
    learner(&user, &headers, journey::paths)
}
