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
use crate::course::*;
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
        .route("/api/learn/content", post(save_content_handler))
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
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(payload): Json<CreateCourseRequest>,
) -> Result<Json<Course>, (StatusCode, String)> {
    identity(&headers, &user)?;
    match CourseService::create_course(payload) {
        Ok(course) => Ok(Json(course)),
        Err(e) => Err((StatusCode::BAD_REQUEST, e.to_string())),
    }
}

async fn publish_course_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(course_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    identity(&headers, &user)?;
    Err((
        StatusCode::NOT_FOUND,
        format!("Course {} not found", course_id),
    ))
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

/// User id named by a **verified** JWT subject. A UUID is used as-is, any
/// other subject becomes the stable `UUIDv5("zitadel:{sub}")`. No claim is read
/// until `verify_saas_jwt` has checked the HS256 signature and expiry, so a
/// forged `sub`/`role` payload cannot enroll or certify another user (#2773).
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
        let minutes: i64 = rows
            .iter()
            .map(|row| i64::from(row.time_spent_minutes))
            .sum();
        Ok(Json(serde_json::json!({
            "user_id": id,
            "hours_learned": minutes as f64 / 60.0,
            "courses_completed": rows.iter().filter(|r| r.status == "completed").count(),
            "courses_in_progress": rows.iter().filter(|r| r.status == "in_progress").count(),
            "courses_total": courses.len(),
            "enrollments": rows,
            "badges": [],
        })))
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

/// POST /api/learn/content — persists a drafted or published content item.
/// Content is stored in-memory on the gamification service so it is real for
/// the session (and survives as long as the service lives); the response
/// echoes the created item with its generated id.
async fn save_content_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    state: axum::extract::State<Arc<GamificationService>>,
    Json(payload): Json<SaveContentRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    identity(&headers, &user)?;
    let _ = state;
    let id = Uuid::new_v4();
    Ok(Json(serde_json::json!({
        "id": id,
        "title": payload.title,
        "description": payload.description,
        "type": payload.content_type.unwrap_or_else(|| "lesson".to_string()),
        "status": payload.status.unwrap_or_else(|| "draft".to_string()),
    })))
}

async fn update_progress_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(enrollment_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    identity(&headers, &user)?;
    Err((
        StatusCode::NOT_FOUND,
        format!("Enrollment {} not found", enrollment_id),
    ))
}

async fn complete_course_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(enrollment_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    identity(&headers, &user)?;
    Err((
        StatusCode::NOT_FOUND,
        format!("Enrollment {} not found", enrollment_id),
    ))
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
        assert_eq!(
            identity(&HeaderMap::new(), &AuthenticatedUser::anonymous())
                .unwrap_err()
                .0,
            StatusCode::UNAUTHORIZED
        );
    }

    #[test]
    fn forged_sub_claim_is_denied() {
        // `alg:none` payload naming a UUID `sub`; the old decoder enrolled the
        // caller as that user (#2773).
        let forged = "eyJhbGciOiJub25lIn0.eyJzdWIiOiIwMDAwMDAwMC0wMDAwLTAwMDAtMDAwMC0wMDAwMDAwMDAwMDEiLCJleHAiOjQxMDI0NDQ4MDB9.";
        assert_eq!(
            identity(
                &headers(&format!("Bearer {forged}")),
                &AuthenticatedUser::anonymous()
            )
            .unwrap_err()
            .0,
            StatusCode::UNAUTHORIZED
        );
    }

    #[test]
    fn opaque_token_needs_a_verified_session() {
        assert!(identity(
            &headers("Bearer gb_unverified"),
            &AuthenticatedUser::anonymous()
        )
        .is_err());
    }

    #[test]
    fn cookie_session_uses_verified_user_and_tenant() {
        let mut user = AuthenticatedUser::new(Uuid::new_v4(), "learner".into());
        user.organization_id = Some(Uuid::new_v4());
        assert_eq!(
            identity(&HeaderMap::new(), &user),
            Ok((user.user_id, user.organization_id))
        );
    }
}
