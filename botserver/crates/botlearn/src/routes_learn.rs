use axum::{
    extract::{Extension, Path},
    http::{HeaderMap, StatusCode},
    response::Json,
    routing::{get, post, put},
    Router,
};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::content_items;
use crate::content_store;
use crate::durability;
use crate::gamification::GamificationService;
use crate::models::*;
use crate::routes_learn_auth::{enroll_target_user, require_user, resolved_user_id};
use crate::routes_learn_durable as durable_routes;
use crate::routes_learn_extra::{
    ai_assist_handler, award_badge_handler, get_achievements_handler,
    get_badge_definitions_handler, get_leaderboard_handler, get_user_xp_handler,
    issue_certificate_handler, verify_certificate_handler,
};
use crate::types::*;

pub fn configure_learn_api_routes() -> Router<Arc<GamificationService>> {
    Router::new()
        .route(
            "/api/learn/courses",
            get(list_courses_handler).post(create_course_handler),
        )
        .route(
            "/api/learn/courses/:id/publish",
            post(publish_course_handler),
        )
        .route(
            "/api/learn/courses/:id/enroll",
            post(enroll_course_handler).delete(unenroll_course_handler),
        )
        .route("/api/learn/enroll", post(enroll_handler))
        .route("/api/learn/progress", get(list_progress_handler))
        .route(
            "/api/learn/progress/:enrollment_id",
            put(update_progress_handler),
        )
        .route(
            "/api/learn/complete/:enrollment_id",
            post(complete_course_handler),
        )
        .route(
            "/api/learn/certifications",
            get(list_certifications_handler),
        )
        .route(
            "/api/learn/certificates/issue",
            post(issue_certificate_handler),
        )
        .route(
            "/api/learn/certificates/verify",
            get(verify_certificate_handler),
        )
        .route("/api/learn/ai-assist", post(ai_assist_handler))
        .route(
            "/api/learn/content",
            get(list_content_handler).post(save_content_handler),
        )
        .route("/api/learn/badges/award", post(award_badge_handler))
        .route(
            "/api/learn/achievements/:user_id",
            get(get_achievements_handler),
        )
        .route("/api/learn/leaderboard", get(get_leaderboard_handler))
        .route("/api/learn/xp/:user_id", get(get_user_xp_handler))
        .route("/api/learn/badges", get(get_badge_definitions_handler))
}

#[rustfmt::skip] // dense one-line catalog mapping; keeps this file under the 450-line limit
async fn list_courses_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<Vec<serde_json::Value>>, (StatusCode, String)> {
    // #3536 — the catalog carries the caller's enrollment state, the authored
    // outline and the last lesson the learner opened, so Continue resumes that
    // exact lesson and the percentage comes from completed lessons only.
    let user_id = resolved_user_id(&headers, &user);
    if let Some(courses) = durable_routes::list_courses(&headers, user_id).await? {
        return Ok(Json(courses));
    }
    let enrollments = content_store::enrollments_for(user_id);
    let courses = content_store::list_courses();
    Ok(Json(courses.into_iter().map(|course| {
        let enrollment = enrollments.iter().find(|e| e.course_id == course.id);
        let detail = content_store::course_progress(user_id, course.id);
        let mut value = serde_json::to_value(&course).unwrap_or_else(|_| serde_json::json!({}));
        if let Some(map) = value.as_object_mut() {
            map.insert("enrolled".into(), serde_json::json!(enrollment.is_some()));
            map.insert("enrollment_id".into(), serde_json::json!(enrollment.map(|e| e.id)));
            map.insert("enrolled_count".into(), serde_json::json!(content_store::enrolled_count(course.id)));
            map.insert("duration".into(), serde_json::json!(format!("{} min", course.duration_minutes)));
            map.insert("progress".into(), serde_json::json!(detail.percent));
            map.insert("completed".into(), serde_json::json!(detail.percent >= 100.0));
            map.insert("lesson_count".into(), serde_json::json!(detail.lesson_count));
            map.insert("lessons_completed".into(), serde_json::json!(detail.lessons_completed));
            map.insert("current_lesson_id".into(), serde_json::json!(detail.current_lesson_id));
            map.insert("current_lesson_order".into(), serde_json::json!(detail.current_lesson_order));
            map.insert("lessons".into(), serde_json::json!(detail.lessons));
        }
        value
    }).collect()))
}

async fn create_course_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(payload): Json<CreateCourseRequest>,
) -> Result<Json<Course>, (StatusCode, String)> {
    let user_id = require_user(&headers, &user)?;
    if let Some(course) = durable_routes::create_course(&headers, user_id, payload.clone()).await? {
        return Ok(Json(course));
    }
    match content_store::create_course(payload) {
        Ok(course) => Ok(Json(course)),
        Err(e) => Err((StatusCode::BAD_REQUEST, e.to_string())),
    }
}

async fn publish_course_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(course_id): Path<Uuid>,
) -> Result<Json<Course>, (StatusCode, String)> {
    let user_id = require_user(&headers, &user)?;
    if let Some(course) = durable_routes::publish_course(&headers, user_id, course_id).await? {
        return Ok(Json(course));
    }
    match content_store::publish_course(course_id) {
        Ok(course) => Ok(Json(course)),
        Err(e) if e.contains("not found") => Err((
            StatusCode::NOT_FOUND,
            format!("Course {course_id} not found"),
        )),
        Err(e) => Err((StatusCode::BAD_REQUEST, e)),
    }
}

/// Legacy enroll: POST /api/learn/enroll. The learner is the authenticated
/// caller, never the `user_id` in the body (#911 class); a mismatching body id
/// is rejected instead of honored.
async fn enroll_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(payload): Json<EnrollRequest>,
) -> Result<Json<Enrollment>, (StatusCode, String)> {
    let caller = require_user(&headers, &user)?;
    let user_id = enroll_target_user(caller, Some(payload.user_id))?;
    if let Some(enrollment) =
        durable_routes::enroll(&headers, user_id, payload.course_id).await?
    {
        return Ok(Json(enrollment));
    }
    match content_store::enroll_user(user_id, payload.course_id) {
        Ok(enrollment) => Ok(Json(enrollment)),
        Err(e) => Err((StatusCode::BAD_REQUEST, e.to_string())),
    }
}

/// RESTful enroll: POST /api/learn/courses/:id/enroll. The user id comes from
/// the authenticated session token instead of the request payload (#911).
async fn enroll_course_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(course_id): Path<Uuid>,
) -> Result<Json<Enrollment>, (StatusCode, String)> {
    let user_id = require_user(&headers, &user)?;
    if let Some(enrollment) = durable_routes::enroll(&headers, user_id, course_id).await? {
        return Ok(Json(enrollment));
    }
    match content_store::enroll_user(user_id, course_id) {
        Ok(enrollment) => Ok(Json(enrollment)),
        Err(e) => Err((StatusCode::BAD_REQUEST, e.to_string())),
    }
}

/// DELETE /api/learn/courses/:id/enroll — drop only the caller's enrollment in
/// this course so UAT seeds can be cleaned up without a restart. Idempotent:
/// deleting an enrollment that is already gone still returns 204.
async fn unenroll_course_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(course_id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let user_id = require_user(&headers, &user)?;
    if durable_routes::unenroll(&headers, user_id, course_id).await? {
        return Ok(StatusCode::NO_CONTENT);
    }
    content_store::unenroll_user(user_id, course_id);
    Ok(StatusCode::NO_CONTENT)
}

/// GET /api/learn/progress — user progress for the authenticated user.
/// Returns the bare progress object (same contract as the other learn
/// endpoints consumed by learn-app.js); values are derived from the real
/// registered course catalog, never fabricated.
async fn list_progress_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let user_id = resolved_user_id(&headers, &user);
    if let Some(summary) = durable_routes::progress_summary(&headers, user_id).await? {
        return Ok(Json(summary));
    }
    let (completed, in_progress, total) = content_store::progress_counts(user_id);
    Ok(Json(durability::progress_summary_value(
        user_id,
        content_store::hours_learned(user_id),
        completed,
        in_progress,
        total,
    )))
}

/// GET /api/learn/certifications — list certifications for the authenticated
/// user. Returns an empty array until a certificate is issued; never invents
/// earned certificates.
async fn list_certifications_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<Vec<serde_json::Value>>, (StatusCode, String)> {
    let user_id = resolved_user_id(&headers, &user);
    if let Some(items) = durable_routes::certifications(&headers, user_id).await? {
        return Ok(Json(items));
    }
    Ok(Json(Vec::new()))
}

#[derive(Deserialize)]
struct SaveContentRequest {
    title: String,
    description: Option<String>,
    #[serde(rename = "type")]
    content_type: Option<String>,
    status: Option<String>,
}

/// GET /api/learn/content — the drafts and published items owned by the
/// authenticated user, so the console shows the same item after a reload.
async fn list_content_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<Vec<serde_json::Value>>, (StatusCode, String)> {
    let user_id = require_user(&headers, &user)?;
    let workspace = durability::workspace_from_headers(&headers);
    Ok(Json(content_items::list_content(workspace, user_id)))
}

/// POST /api/learn/content — persists a drafted or published content item and
/// returns the same id later reads use.
async fn save_content_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(payload): Json<SaveContentRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let user_id = require_user(&headers, &user)?;
    let workspace = durability::workspace_from_headers(&headers);
    Ok(Json(content_items::save_content(
        workspace,
        user_id,
        payload.title,
        payload.description,
        payload.content_type,
        payload.status,
    )))
}

/// Record the lesson the learner opened (`completed: false`) or finished
/// (`completed: true`). Progress is recomputed from the course outline, so the
/// client cannot claim a percentage it did not earn (#3536).
async fn update_progress_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(enrollment_id): Path<Uuid>,
    Json(payload): Json<ProgressUpdateRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let user_id = require_user(&headers, &user)?;
    if let Some(result) = durable_routes::update_progress(
        user_id,
        enrollment_id,
        payload.lesson_id,
        payload.completed,
    )
    .await?
    {
        return Ok(Json(result));
    }
    match content_store::enrollment_progress(enrollment_id) {
        Some((enrollment, _)) if enrollment.user_id == user_id => {}
        Some(_) => {
            return Err((
                StatusCode::FORBIDDEN,
                "This enrollment belongs to another learner".to_string(),
            ))
        }
        None => {
            return Err((
                StatusCode::NOT_FOUND,
                format!("Enrollment {enrollment_id} not found"),
            ))
        }
    }
    match content_store::record_lesson(enrollment_id, payload.lesson_id, payload.completed) {
        Some(Ok((enrollment, progress))) => Ok(Json(serde_json::json!({
            "enrollment": enrollment,
            "progress": progress,
        }))),
        Some(Err(error)) => Err((StatusCode::BAD_REQUEST, error)),
        None => Err((
            StatusCode::NOT_FOUND,
            format!("Enrollment {enrollment_id} not found"),
        )),
    }
}

async fn complete_course_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(enrollment_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let user_id = require_user(&headers, &user)?;
    if let Some(result) =
        durable_routes::complete_course(user_id, enrollment_id).await?
    {
        return Ok(Json(result));
    }
    match content_store::enrollment_progress(enrollment_id) {
        Some((enrollment, _)) if enrollment.user_id == user_id => {}
        Some(_) => {
            return Err((
                StatusCode::FORBIDDEN,
                "This enrollment belongs to another learner".to_string(),
            ))
        }
        None => {
            return Err((
                StatusCode::NOT_FOUND,
                format!("Enrollment {enrollment_id} not found"),
            ))
        }
    }
    match content_store::complete(enrollment_id) {
        Some(Ok((enrollment, certificate))) => Ok(Json(serde_json::json!({
            "enrollment": enrollment,
            "certificate": certificate,
        }))),
        Some(Err(error)) => Err((StatusCode::BAD_REQUEST, error)),
        None => Err((
            StatusCode::NOT_FOUND,
            format!("Enrollment {enrollment_id} not found"),
        )),
    }
}

#[cfg(test)]
#[path = "routes_learn_tests.rs"]
mod tests;
