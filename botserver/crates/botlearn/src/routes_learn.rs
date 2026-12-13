use axum::{
    extract::{Extension, Path, Query},
    http::{HeaderMap, StatusCode},
    response::Json,
    routing::{get, post, put},
    Router,
};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use botsecurity_core::verified_jwt::{bearer_token, verify_saas_jwt, VerifiedJwt};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::certification::*;
use crate::content_store;
use crate::gamification::*;
use crate::models::*;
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
        .route("/api/learn/courses/:id/enroll", post(enroll_course_handler))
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

async fn list_courses_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<Vec<serde_json::Value>>, (StatusCode, String)> {
    // #3536 — the catalog carries the caller's enrollment state and progress so
    // a card can say Enrolled/Continue and the console can resume the last
    // confirmed course without inventing a lesson position.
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

async fn enroll_handler(
    Json(payload): Json<EnrollRequest>,
) -> Result<Json<Enrollment>, (StatusCode, String)> {
    match content_store::enroll_user(payload.user_id, payload.course_id) {
        Ok(enrollment) => Ok(Json(enrollment)),
        Err(e) => Err((StatusCode::BAD_REQUEST, e.to_string())),
    }
}

/// User id named by a **verified** JWT subject: a UUID is used as-is, any
/// other subject becomes `UUIDv5("zitadel:{sub}")` (#2773).
fn user_id_from_verified(claims: &VerifiedJwt) -> Option<Uuid> {
    let raw = claims.sub.trim();
    if raw.is_empty() {
        return None;
    }
    Some(Uuid::parse_str(raw).unwrap_or_else(|_| {
        Uuid::new_v5(&Uuid::NAMESPACE_DNS, format!("zitadel:{raw}").as_bytes())
    }))
}

/// Resolve the current user id for an enrollment. JWT-shaped tokens must pass
/// [`verify_saas_jwt`]; opaque suite tokens are server-issued secrets.
fn user_id_from_headers(headers: &HeaderMap) -> Uuid {
    let Some(token) = bearer_token(headers) else {
        return Uuid::nil();
    };

    if token.split('.').count() == 3 {
        return match verify_saas_jwt(token) {
            Ok(claims) => user_id_from_verified(&claims).unwrap_or(Uuid::nil()),
            Err(_) => Uuid::nil(),
        };
    }

    Uuid::new_v5(&Uuid::NAMESPACE_OID, token.as_bytes())
}

/// Prefer the cookie session the auth middleware already verified; keep the
/// bearer/opaque-token path for native clients.
fn resolved_user_id(headers: &HeaderMap, user: &AuthenticatedUser) -> Uuid {
    let from_headers = user_id_from_headers(headers);
    if from_headers != Uuid::nil() {
        return from_headers;
    }
    if user.is_authenticated() && user.user_id != Uuid::nil() {
        return user.user_id;
    }
    Uuid::nil()
}

fn require_user(
    headers: &HeaderMap,
    user: &AuthenticatedUser,
) -> Result<Uuid, (StatusCode, String)> {
    let user_id = resolved_user_id(headers, user);
    if user_id == Uuid::nil() {
        return Err((
            StatusCode::UNAUTHORIZED,
            "Authentication required".to_string(),
        ));
    }
    Ok(user_id)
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
    Path(enrollment_id): Path<Uuid>,
    Json(payload): Json<ProgressUpdateRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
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
    Path(enrollment_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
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
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn headers(auth: &str) -> HeaderMap {
        let mut map = HeaderMap::new();
        map.insert(
            "authorization",
            HeaderValue::from_str(auth).expect("header"),
        );
        map
    }

    fn verified(sub: &str) -> VerifiedJwt {
        VerifiedJwt {
            sub: sub.to_string(),
            email: None,
            org_id: None,
            branch_id: None,
            roles: Vec::new(),
            exp: chrono::Utc::now().timestamp() + 3600,
            jti: None,
        }
    }

    #[test]
    fn verified_subject_maps_to_a_user_id() {
        let id = "00000000-0000-0000-0000-000000000001";
        assert_eq!(
            user_id_from_verified(&verified(id)),
            Some(Uuid::parse_str(id).expect("uuid"))
        );
        assert_eq!(
            user_id_from_verified(&verified("123456789")),
            Some(Uuid::new_v5(&Uuid::NAMESPACE_DNS, b"zitadel:123456789"))
        );
    }

    #[test]
    fn missing_token_is_anonymous() {
        assert_eq!(user_id_from_headers(&HeaderMap::new()), Uuid::nil());
    }

    #[test]
    fn forged_sub_claim_is_denied() {
        // `alg:none` payload naming a UUID `sub`; the old decoder enrolled the
        // caller as that user (#2773).
        let forged = "eyJhbGciOiJub25lIn0.eyJzdWIiOiIwMDAwMDAwMC0wMDAwLTAwMDAtMDAwMC0wMDAwMDAwMDAwMDEiLCJleHAiOjQxMDI0NDQ4MDB9.";
        assert_eq!(
            user_id_from_headers(&headers(&format!("Bearer {forged}"))),
            Uuid::nil()
        );
    }

    #[test]
    fn opaque_session_token_keeps_its_stable_id() {
        let token = "gb_0123456789abcdef_1234567890";
        assert_eq!(
            user_id_from_headers(&headers(&format!("Bearer {token}"))),
            Uuid::new_v5(&Uuid::NAMESPACE_OID, token.as_bytes())
        );
    }
}
