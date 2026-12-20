use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::certification::*;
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
    user_name: String,
    course_title: String,
    score: Option<i32>,
}

pub(crate) async fn issue_certificate_handler(
    Json(payload): Json<IssueCertPayload>,
) -> Result<Json<CertificationResponse>, (StatusCode, String)> {
    let score = match payload.score {
        Some(value) => value,
        None => 85,
    };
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

pub async fn verify_certificate_handler(
    Query(query): Query<VerifyQuery>,
) -> Result<Json<CertificateVerification>, (StatusCode, String)> {
    match CertificationService::verify_certificate(&query.code) {
        Ok(result) => Ok(Json(result)),
        Err(e) => Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
    }
}

#[derive(Deserialize)]
pub(super) struct AwardBadgePayload {
    user_id: Uuid,
    badge_type: String,
}

pub(crate) async fn award_badge_handler(
    mut state: State<Arc<GamificationService>>,
    Json(payload): Json<AwardBadgePayload>,
) -> Result<Json<AchievementResponse>, (StatusCode, String)> {
    let service = Arc::make_mut(&mut state);
    let result = GamificationService::award_badge(service, payload.user_id, &payload.badge_type);
    match result {
        Some(ach) => Ok(Json(ach)),
        None => Err((StatusCode::NOT_FOUND, "Badge type not found".to_string())),
    }
}

pub async fn get_achievements_handler(
    state: State<Arc<GamificationService>>,
    Path(user_id): Path<Uuid>,
) -> Result<Json<Vec<AchievementResponse>>, (StatusCode, String)> {
    let achievements = state.get_user_achievements(user_id);
    Ok(Json(achievements))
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
