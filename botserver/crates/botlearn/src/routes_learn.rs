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
use crate::course::CourseService;
use crate::enrollment;
use crate::gamification::*;
use crate::models::*;
use crate::types::*;
use botlib::db_pool::DbPool;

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
    Extension(pool): Extension<DbPool>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<Vec<Course>>, (StatusCode, String)> {
    let org = identity(&headers, &user).ok().and_then(|(_, org)| org);
    enrollment::run(pool, move |conn| enrollment::catalog(conn, org))
        .await
        .map(Json)
}

async fn create_course_handler(
    Extension(pool): Extension<DbPool>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(payload): Json<CreateCourseRequest>,
) -> Result<Json<Course>, (StatusCode, String)> {
    let (id, org) = identity(&headers, &user)?;
    let mut course = CourseService::create_course(payload)
        .map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    course.created_by = Some(id);
    course.organization_id = org;
    enrollment::run(pool, move |conn| enrollment::create(conn, &course))
        .await
        .map(Json)
}

async fn publish_course_handler(
    Extension(pool): Extension<DbPool>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(course_id): Path<Uuid>,
) -> Result<Json<Course>, (StatusCode, String)> {
    let (id, org) = identity(&headers, &user)?;
    enrollment::run(pool, move |conn| enrollment::publish(conn, id, org, course_id))
        .await?
        .map(Json)
        .map_err(|error| (StatusCode::BAD_REQUEST, error))
}

async fn enroll_handler(
    Extension(pool): Extension<DbPool>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(payload): Json<EnrollRequest>,
) -> Result<Json<Enrollment>, (StatusCode, String)> {
    let (id, org) = identity(&headers, &user)?;
    if id != payload.user_id {
        return Err((StatusCode::FORBIDDEN, "Cannot enroll another user".into()));
    }
    enrollment::run(pool, move |conn| {
        enrollment::enroll(conn, id, org, payload.course_id)
    })
    .await
    .map(Json)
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

/// Opaque tokens require the same verified middleware principal as cookies.
/// Never derive an identity from client-supplied bytes.
fn identity(
    headers: &HeaderMap,
    user: &AuthenticatedUser,
) -> Result<(Uuid, Option<Uuid>), (StatusCode, String)> {
    if user.is_authenticated() && !user.user_id.is_nil() {
        return Ok((user.user_id, user.organization_id));
    }
    bearer_token(headers)
        .and_then(|token| verify_saas_jwt(token).ok())
        .and_then(|claims| user_id_from_verified(&claims).map(|id| (id, claims.org_id)))
        .filter(|(id, _)| !id.is_nil())
        .ok_or_else(|| (StatusCode::UNAUTHORIZED, "Authentication required".into()))
}

async fn enroll_course_handler(
    Extension(pool): Extension<DbPool>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(course_id): Path<Uuid>,
) -> Result<Json<Enrollment>, (StatusCode, String)> {
    let (id, org) = identity(&headers, &user)?;
    enrollment::run(pool, move |conn| {
        enrollment::enroll(conn, id, org, course_id)
    })
    .await
    .map(Json)
}

async fn list_progress_handler(
    Extension(pool): Extension<DbPool>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (id, org) = identity(&headers, &user)?;
    enrollment::run(pool, move |conn| {
        let courses = enrollment::catalog(conn, org)?;
        let ids: Vec<_> = courses.iter().map(|c| c.id).collect();
        let rows = enrollment::records(conn, id, &ids)?;
        Ok(Json(content_store::progress_summary(id, courses.len(), &rows)))
    })
    .await
}

async fn list_certifications_handler(
    Extension(pool): Extension<DbPool>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    use crate::schema::learn_certificates as certs;
    use diesel::prelude::*;
    let (id, org) = identity(&headers, &user)?;
    enrollment::run(pool, move |conn| {
        let courses = enrollment::catalog(conn, org)?;
        let ids: Vec<_> = courses.iter().map(|c| c.id).collect();
        let rows = certs::table.filter(certs::user_id.eq(id)).filter(certs::course_id.eq_any(&ids))
            .select((certs::course_id, certs::issued_at)).load::<(Uuid, chrono::DateTime<chrono::Utc>)>(conn)?;
        let entries: Vec<_> = rows.into_iter().filter_map(|(course, issued)| {
            let c = courses.iter().find(|c| c.id == course)?;
            Some(serde_json::json!({"name": c.title, "earned": true, "earned_date": issued.date_naive()}))
        }).collect();
        Ok(Json(serde_json::Value::Array(entries)))
    }).await
}

#[derive(Deserialize)]
struct AiAssistRequest {
    title: Option<String>,
    description: Option<String>,
}

/// POST /api/learn/ai-assist — returns a concrete, template-based suggestion
/// derived from the provided title/description (no fabricated "mock" text).
async fn ai_assist_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(payload): Json<AiAssistRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    identity(&headers, &user)?;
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
    let owner = identity(&headers, &user)?;
    Ok(Json(content_store::list_content(owner)))
}

/// POST /api/learn/content — persists a drafted or published content item and
/// returns the same id later reads use.
async fn save_content_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(payload): Json<SaveContentRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let owner = identity(&headers, &user)?;
    Ok(Json(content_store::save_content(
        owner,
        payload.title,
        payload.description,
        payload.content_type,
        payload.status,
    )))
}

async fn update_progress_handler(
    Extension(pool): Extension<DbPool>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(enrollment_id): Path<Uuid>,
    Json(payload): Json<ProgressUpdateRequest>,
) -> Result<Json<Enrollment>, (StatusCode, String)> {
    let (id, org) = identity(&headers, &user)?;
    enrollment::run(pool, move |conn| {
        enrollment::update(conn, id, org, enrollment_id, payload.progress_percent)
    })
    .await
    .map(Json)
}

async fn complete_course_handler(
    Extension(pool): Extension<DbPool>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(enrollment_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (id, org) = identity(&headers, &user)?;
    let mut enrollment = enrollment::run(pool, move |conn| {
        enrollment::update(conn, id, org, enrollment_id, 100.0)
    })
    .await?;
    // Only the admin endpoint can issue a credential for another user.
    let certificate = CourseService::complete_course(&mut enrollment)
        .map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    Ok(Json(serde_json::json!({
        "enrollment": enrollment,
        "certificate": certificate,
    })))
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
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(payload): Json<IssueCertPayload>,
) -> Result<Json<CertificationResponse>, (StatusCode, String)> {
    identity(&headers, &user)?;
    if !user.is_admin() {
        return Err((
            StatusCode::FORBIDDEN,
            "Administrator permission required".into(),
        ));
    }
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
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    mut state: axum::extract::State<Arc<GamificationService>>,
    Json(payload): Json<AwardBadgePayload>,
) -> Result<Json<AchievementResponse>, (StatusCode, String)> {
    identity(&headers, &user)?;
    if !user.is_admin() {
        return Err((
            StatusCode::FORBIDDEN,
            "Administrator permission required".into(),
        ));
    }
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
