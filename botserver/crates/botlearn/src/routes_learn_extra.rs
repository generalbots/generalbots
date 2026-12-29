use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::certification::VerifyQuery;
use crate::durability::{catalog, completion, journey, progress, LearnError};
use crate::routes_learner::learner;
use crate::gamification::*;
use crate::models::*;
use crate::types::*;

#[derive(Deserialize)]
pub(super) struct AiAssistRequest {
    title: Option<String>,
    description: Option<String>,
}

/// POST /api/learn/ai-assist — returns a concrete, template-based suggestion
/// derived from the provided title/description (no fabricated "mock" text).
pub(crate) async fn ai_assist_handler(
    Json(payload): Json<AiAssistRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let title = match payload.title {
        Some(value) => value,
        None => String::new(),
    };
    let description = match payload.description {
        Some(value) => value,
        None => String::new(),
    };
    let suggestion = if description.is_empty() {
        format!("Add a short description for '{title}' that states the learning goal and the target audience.")
    } else {
        format!("Keep the introduction focused: one sentence stating what learners will achieve in '{title}', then expand the detail: {description}")
    };
    Ok(Json(serde_json::json!({ "suggestion": suggestion })))
}

#[derive(Deserialize)]
pub(super) struct IssueCertPayload {
    user_id: Uuid,
    course_id: Uuid,
}

pub(crate) async fn issue_certificate_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(payload): Json<IssueCertPayload>,
) -> Result<Json<CertificationResponse>, (StatusCode, String)> {
    learner(&user, &headers, |db, id, scope| {
        if payload.user_id != id {
            return Err(LearnError::NotFound("Enrollment not found".into()));
        }
        let course = catalog::load_accessible_course(db, payload.course_id, id, scope)?
            .ok_or_else(|| LearnError::NotFound("Course not found".into()))?;
        let lessons = catalog::lessons_for_course(db, course.id)?;
        let enrollment = progress::enrollment_for(db, id, course.id, &lessons)?
            .ok_or_else(|| LearnError::Conflict("Enrollment required".into()))?;
        let (_, cert) = completion::complete(db, enrollment.id, id, scope)?;
        Ok(CertificationResponse {
            id: cert.id,
            user_id: id,
            user_name: user.username.clone(),
            course_id: course.id,
            course_title: course.title,
            issued_at: cert.issued_at,
            valid_until: cert.valid_until,
            credential_url: cert.credential_url,
            verification_code: cert.verification_code,
            is_valid: cert.valid_until.is_none_or(|end| end > chrono::Utc::now()),
        })
    })
}

pub async fn verify_certificate_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Query(query): Query<VerifyQuery>,
) -> Result<Json<CertificateVerification>, (StatusCode, String)> {
    learner(&user, &headers, |db, id, scope| {
        completion::verify(db, id, scope, &query.code, &user.username)
    })
}

#[derive(Deserialize)]
pub(super) struct AwardBadgePayload {
    user_id: Uuid,
    badge_type: String,
}

pub(crate) async fn award_badge_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(payload): Json<AwardBadgePayload>,
) -> Result<Json<AchievementResponse>, (StatusCode, String)> {
    learner(&user, &headers, |db, id, scope| {
        if payload.user_id != id {
            return Err(LearnError::NotFound("Learner not found".into()));
        }
        journey::achievements(db, id, scope)?.into_iter()
            .find(|award| award.badge_type == payload.badge_type)
            .ok_or_else(|| LearnError::Conflict("Badge has not been earned".into()))
    })
}

pub async fn get_achievements_handler(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(user_id): Path<Uuid>,
) -> Result<Json<Vec<AchievementResponse>>, (StatusCode, String)> {
    learner(&user, &headers, |db, id, scope| {
        if user_id != id {
            return Err(LearnError::NotFound("Learner not found".into()));
        }
        journey::achievements(db, id, scope)
    })
}

#[derive(Deserialize)]
pub(super) struct LeaderboardQuery {
    limit: Option<usize>,
}

pub(crate) async fn get_leaderboard_handler(
    mut state: State<Arc<GamificationService>>,
    Query(query): Query<LeaderboardQuery>,
) -> Result<Json<Vec<LeaderboardEntry>>, (StatusCode, String)> {
    let limit = match query.limit {
        Some(value) => value,
        None => 20,
    };
    let leaderboard = Arc::get_mut(&mut state).map(|s| s.get_leaderboard(limit));
    match leaderboard {
        Some(entries) => Ok(Json(entries)),
        None => Ok(Json(Vec::new())),
    }
}

pub async fn get_user_xp_handler(
    state: State<Arc<GamificationService>>,
    Path(user_id): Path<Uuid>,
) -> Result<Json<UserLevelInfo>, (StatusCode, String)> {
    let level = state.get_user_level(user_id);
    Ok(Json(level))
}

pub async fn get_badge_definitions_handler(
    state: State<Arc<GamificationService>>,
) -> Result<Json<Vec<BadgeDefinition>>, (StatusCode, String)> {
    let badges = state.get_badge_definitions().to_vec();
    Ok(Json(badges))
}
