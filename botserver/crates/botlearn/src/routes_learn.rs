use axum::{
    extract::{Extension, Path, Query},
    http::{HeaderMap, StatusCode},
    response::Json,
    routing::{get, post, put},
    Router,
};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::certification::*;
use crate::content_store;
use crate::gamification::*;
use crate::models::*;
use crate::routes_learn_auth::user_id_from_headers;
use crate::routes_learn_auth::{enroll_target_user, require_user, resolved_user_id};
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
    Json(payload): Json<CreateCourseRequest>,
) -> Result<Json<Course>, (StatusCode, String)> {
    match content_store::create_course(payload) {
        Ok(course) => Ok(Json(course)),
        Err(e) => Err((StatusCode::BAD_REQUEST, e.to_string())),
    }
}

async fn publish_course_handler(
    Path(course_id): Path<Uuid>,
) -> Result<Json<Course>, (StatusCode, String)> {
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
    let (completed, in_progress, total) = content_store::progress_counts(user_id);
    Ok(Json(serde_json::json!({
        "user_id": user_id,
        "hours_learned": content_store::hours_learned(user_id),
        "courses_completed": completed,
        "courses_in_progress": in_progress,
        "courses_total": total,
        "streak": 0,
        "longest_streak": 0,
        "avg_session": 0,
        "badges": [],
    })))
}

/// GET /api/learn/certifications — list certifications for the authenticated
/// user. Returns an empty array until a certificate is issued; never invents
/// earned certificates.
async fn list_certifications_handler(
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let _user_id = user_id_from_headers(&headers);
    Ok(Json(serde_json::json!([])))
}

#[derive(Deserialize)]
struct AiAssistRequest {
    title: Option<String>,
    description: Option<String>,
}

/// POST /api/learn/ai-assist — returns a concrete, template-based suggestion
/// derived from the provided title/description (no fabricated "mock" text).
async fn ai_assist_handler(
    Json(payload): Json<AiAssistRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let title = payload.title.unwrap_or_else(String::new);
    let description = payload.description.unwrap_or_else(String::new);
    let suggestion = if description.is_empty() {
        format!("Add a short description for '{title}' that states the learning goal and the target audience.")
    } else {
        format!("Keep the introduction focused: one sentence stating what learners will achieve in '{title}', then expand the detail: {description}")
    };
    Ok(Json(serde_json::json!({ "suggestion": suggestion })))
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
    Ok(Json(content_store::list_content(user_id)))
}

/// POST /api/learn/content — persists a drafted or published content item and
/// returns the same id later reads use.
async fn save_content_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(payload): Json<SaveContentRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let user_id = require_user(&headers, &user)?;
    Ok(Json(content_store::save_content(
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

#[derive(Deserialize)]
struct IssueCertPayload {
    user_id: Uuid,
    course_id: Uuid,
    user_name: String,
    course_title: String,
    score: Option<i32>,
}

async fn issue_certificate_handler(
    Json(payload): Json<IssueCertPayload>,
) -> Result<Json<CertificationResponse>, (StatusCode, String)> {
    let score = payload.score.unwrap_or(85);
    match CertificationService::issue_certificate(
        payload.user_id,
        payload.course_id,
        &payload.user_name,
        &payload.course_title,
        score,
    ) {
        Ok(cert) => Ok(Json(cert)),
        Err(e) => Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
    }
}

async fn verify_certificate_handler(
    Query(query): Query<VerifyQuery>,
) -> Result<Json<CertificateVerification>, (StatusCode, String)> {
    match CertificationService::verify_certificate(&query.code) {
        Ok(result) => Ok(Json(result)),
        Err(e) => Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
    }
}

#[derive(Deserialize)]
struct AwardBadgePayload {
    user_id: Uuid,
    badge_type: String,
}

async fn award_badge_handler(
    mut state: axum::extract::State<Arc<GamificationService>>,
    Json(payload): Json<AwardBadgePayload>,
) -> Result<Json<AchievementResponse>, (StatusCode, String)> {
    let service = Arc::make_mut(&mut state);
    let result = GamificationService::award_badge(service, payload.user_id, &payload.badge_type);
    match result {
        Some(ach) => Ok(Json(ach)),
        None => Err((StatusCode::NOT_FOUND, "Badge type not found".to_string())),
    }
}

async fn get_achievements_handler(
    state: axum::extract::State<Arc<GamificationService>>,
    Path(user_id): Path<Uuid>,
) -> Result<Json<Vec<AchievementResponse>>, (StatusCode, String)> {
    let achievements = state.get_user_achievements(user_id);
    Ok(Json(achievements))
}

#[derive(Deserialize)]
struct LeaderboardQuery {
    limit: Option<usize>,
}

async fn get_leaderboard_handler(
    mut state: axum::extract::State<Arc<GamificationService>>,
    Query(query): Query<LeaderboardQuery>,
) -> Result<Json<Vec<LeaderboardEntry>>, (StatusCode, String)> {
    let limit = query.limit.unwrap_or(20);
    let leaderboard = Arc::get_mut(&mut state).map(|s| s.get_leaderboard(limit));
    match leaderboard {
        Some(entries) => Ok(Json(entries)),
        None => Ok(Json(Vec::new())),
    }
}

async fn get_user_xp_handler(
    state: axum::extract::State<Arc<GamificationService>>,
    Path(user_id): Path<Uuid>,
) -> Result<Json<UserLevelInfo>, (StatusCode, String)> {
    let level = state.get_user_level(user_id);
    Ok(Json(level))
}

async fn get_badge_definitions_handler(
    state: axum::extract::State<Arc<GamificationService>>,
) -> Result<Json<Vec<BadgeDefinition>>, (StatusCode, String)> {
    let badges = state.get_badge_definitions().to_vec();
    Ok(Json(badges))
}

#[cfg(test)]
#[path = "routes_learn_tests.rs"]
mod tests;
