//! Grading API (#3248).
//!
//! * `GET  /api/goals/objectives/:id/grade` — score, pace, badge, overrides and
//!   the pace-derived suggestion (a read never writes).
//! * `PUT  /api/goals/objectives/:id/grade` — store a manual score/status
//!   override, validated and audited.
//! * `GET  /api/goals/key-results/:id/grade` — one key result's score in the
//!   context of its objective.
//!
//! The score is always derived from the key results; a manual override only
//! replaces the published number and is marked `manual`.

use super::grade_store::{
    grade_view, load_grade, load_objective, load_objective_key_results, GradeChange, GradeContext,
};
use super::grade_write::write_grade;
use super::metric_pace::{derive_pace, Pace};
use super::*;

/// One key result on the 0–1 scale.
#[derive(Debug, Clone, Serialize)]
pub struct KeyResultGrade {
    pub key_result_id: Uuid,
    pub title: String,
    pub scoring_type: ScoringType,
    pub weight: f32,
    pub start_value: f64,
    pub target_value: f64,
    pub current_value: f64,
    pub score: f32,
    /// Weighted share of the objective score (`score * weight / total weight`).
    pub contribution: f32,
}

/// The graded objective as the API publishes it.
#[derive(Debug, Clone, Serialize)]
pub struct ObjectiveGrade {
    pub objective_id: Uuid,
    pub title: String,
    pub period: String,
    pub period_start: Option<NaiveDate>,
    pub period_end: Option<NaiveDate>,
    pub score: f32,
    pub derived_score: f32,
    pub score_source: ScoreSource,
    pub status: ObjectiveStatus,
    pub status_source: StatusSource,
    pub pace: Option<f32>,
    pub grade: Option<f32>,
    pub suggestion: Option<GradeSuggestion>,
    pub key_results: Vec<KeyResultGrade>,
    /// Why and by whom the score was overridden.
    pub override_reason: Option<String>,
    pub override_by: Option<Uuid>,
    pub override_at: Option<DateTime<Utc>>,
    /// Why and by whom the status was overridden.
    pub status_reason: Option<String>,
    pub status_by: Option<Uuid>,
    pub status_at: Option<DateTime<Utc>>,
    pub pinned_at: Option<DateTime<Utc>>,
}

/// A key result grade plus the objective it belongs to.
#[derive(Debug, Clone, Serialize)]
pub struct KeyResultGradeDetail {
    pub key_result: KeyResultGrade,
    pub objective_id: Uuid,
    pub objective_title: String,
    pub objective_score: f32,
    pub objective_derived_score: f32,
    pub objective_status: ObjectiveStatus,
    pub objective_score_source: ScoreSource,
    pub objective_pace: Option<f32>,
    pub objective_grade: Option<f32>,
    pub period_start: Option<NaiveDate>,
    pub period_end: Option<NaiveDate>,
    /// The key result's own linear pace, as the detail read already exposes.
    pub pace: Option<Pace>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GradeRequest {
    /// `null` clears the override, a number sets it, absent leaves it alone.
    #[serde(default, deserialize_with = "double_option")]
    pub score: Option<Option<f32>>,
    /// `null` clears the override, a label sets it, absent leaves it alone.
    #[serde(default, deserialize_with = "double_option")]
    pub status: Option<Option<ObjectiveStatus>>,
    /// Required whenever an override is set: the "why" of the audit row.
    #[serde(default)]
    pub reason: Option<String>,
}

fn double_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

pub async fn get_objective_grade(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(objective_id): Path<Uuid>,
) -> Result<Json<ObjectiveGrade>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let viewer_id = user.user_id;
    let is_admin = user.is_admin();
    let grade = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        load_grade_response(
            &mut conn,
            org_id,
            branch_id,
            objective_id,
            viewer_id,
            is_admin,
        )
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(grade))
}

pub async fn set_objective_grade(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(objective_id): Path<Uuid>,
    Json(req): Json<GradeRequest>,
) -> Result<Json<ObjectiveGrade>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let user_id = user.user_id;
    let viewer_id = user.user_id;
    let is_admin = user.is_admin();
    let context = GradeContext {
        org_id,
        branch_id,
        user_id,
        today: Utc::now().date_naive(),
    };
    let change = normalize_change(&req)?;
    let reason = req.reason.unwrap_or_default().trim().to_string();
    let overriding = change.set_score.is_some() || change.set_status.is_some();
    if overriding && reason.is_empty() {
        return Err(GoalsError::Validation(
            "override_reason_required".to_string(),
        ));
    }
    if change.is_empty() {
        return Err(GoalsError::Validation("grade_change_required".to_string()));
    }

    let grade = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        conn.transaction::<(), GoalsError, _>(|conn| {
            write_grade(conn, &context, objective_id, &change, &reason).map(|_| ())
        })?;
        load_grade_response(
            &mut conn,
            org_id,
            branch_id,
            objective_id,
            viewer_id,
            is_admin,
        )
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    info!("Graded objective: {objective_id}");
    Ok(Json(grade))
}

pub async fn get_key_result_grade(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key_result_id): Path<Uuid>,
) -> Result<Json<KeyResultGradeDetail>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let viewer_id = user.user_id;
    let is_admin = user.is_admin();
    let detail = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        if !super::target_visible(
            &mut conn,
            super::ActivityTarget::KeyResult(key_result_id),
            org_id,
            branch_id,
            viewer_id,
            is_admin,
        )? {
            return Err(GoalsError::NotFound("Key result not found".to_string()));
        }
        let record = okr_key_results::table
            .find(key_result_id)
            .filter(okr_key_results::org_id.eq(org_id))
            .filter(okr_key_results::branch_id.eq(branch_id))
            .first::<KeyResultRecord>(&mut conn)
            .optional()
            .map_err(|error| GoalsError::Database(error.to_string()))?
            .ok_or_else(|| GoalsError::NotFound("Key result not found".to_string()))?;
        let objective = load_objective(&mut conn, org_id, branch_id, record.objective_id)?
            .ok_or_else(|| GoalsError::NotFound("Objective not found".to_string()))?;
        let key_results = load_objective_key_results(&mut conn, org_id, branch_id, objective.id)?;
        let grade = load_grade(
            &mut conn,
            org_id,
            branch_id,
            objective.id,
            &objective.period,
        )?;
        let today = Utc::now().date_naive();
        let view = grade_view(&objective, &key_results, grade.as_ref(), today);
        let pace = derive_pace(
            objective.period_start,
            objective.period_end,
            record.start_value.to_f64().unwrap_or(0.0),
            record.target_value.to_f64().unwrap_or(0.0),
            record.current_value.to_f64().unwrap_or(0.0),
            today,
        );
        let total_weight = scoring_weight_total(&key_results);
        Ok::<_, GoalsError>(KeyResultGradeDetail {
            key_result: key_result_grade(&record, total_weight),
            objective_id: objective.id,
            objective_title: objective.title.clone(),
            objective_score: view.score,
            objective_derived_score: view.derived_score,
            objective_status: view.status,
            objective_score_source: view.score_source,
            objective_pace: view.pace,
            objective_grade: view.grade,
            period_start: objective.period_start,
            period_end: objective.period_end,
            pace,
        })
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(detail))
}

/// Load, authorize and project one objective as a grade response.
fn load_grade_response(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objective_id: Uuid,
    viewer_id: Uuid,
    is_admin: bool,
) -> Result<ObjectiveGrade, GoalsError> {
    if !super::target_visible(
        conn,
        super::ActivityTarget::Objective(objective_id),
        org_id,
        branch_id,
        viewer_id,
        is_admin,
    )? {
        return Err(GoalsError::NotFound("Objective not found".to_string()));
    }
    let objective = load_objective(conn, org_id, branch_id, objective_id)?
        .ok_or_else(|| GoalsError::NotFound("Objective not found".to_string()))?;
    let key_results = load_objective_key_results(conn, org_id, branch_id, objective_id)?;
    let grade = load_grade(conn, org_id, branch_id, objective_id, &objective.period)?;
    let view = grade_view(
        &objective,
        &key_results,
        grade.as_ref(),
        Utc::now().date_naive(),
    );
    let total_weight = scoring_weight_total(&key_results);
    Ok(ObjectiveGrade {
        objective_id: objective.id,
        title: objective.title,
        period: objective.period,
        period_start: objective.period_start,
        period_end: objective.period_end,
        score: view.score,
        derived_score: view.derived_score,
        score_source: view.score_source,
        status: view.status,
        status_source: view.status_source,
        pace: view.pace,
        grade: view.grade,
        suggestion: view.suggestion,
        key_results: key_results
            .iter()
            .map(|record| key_result_grade(record, total_weight))
            .collect(),
        override_reason: grade.as_ref().and_then(|row| row.override_reason.clone()),
        override_by: grade.as_ref().and_then(|row| row.override_by),
        override_at: grade.as_ref().and_then(|row| row.override_at),
        status_reason: grade.as_ref().and_then(|row| row.status_reason.clone()),
        status_by: grade.as_ref().and_then(|row| row.status_by),
        status_at: grade.as_ref().and_then(|row| row.status_at),
        pinned_at: grade.as_ref().and_then(|row| row.pinned_at),
    })
}

fn scoring_weight_total(key_results: &[KeyResultRecord]) -> f64 {
    key_results
        .iter()
        .filter_map(|record| {
            let weight = record.weight.to_f64().unwrap_or(1.0);
            if weight.is_finite() && weight > 0.0 {
                Some(weight)
            } else {
                None
            }
        })
        .sum()
}

fn key_result_grade(record: &KeyResultRecord, total_weight: f64) -> KeyResultGrade {
    let input = KeyResultScoreInput::from_record(record);
    let score = key_result_score(&input);
    let contribution = if total_weight > 0.0 && input.weight.is_finite() && input.weight > 0.0 {
        round_score(f64::from(score) * input.weight / total_weight)
    } else {
        0.0
    };
    KeyResultGrade {
        key_result_id: record.id,
        title: record.title.clone(),
        scoring_type: input.scoring_type,
        weight: record.weight.to_f32().unwrap_or(1.0),
        start_value: input.start_value,
        target_value: input.target_value,
        current_value: input.current_value,
        score,
        contribution,
    }
}

/// Turn a request into the normalized change the store applies.
fn normalize_change(req: &GradeRequest) -> Result<GradeChange, GoalsError> {
    let set_score = match req.score {
        Some(Some(value)) => Some(
            manual_score(value).map_err(|_| GoalsError::Validation("invalid_score".to_string()))?,
        ),
        _ => None,
    };
    let clear_score = matches!(req.score, Some(None));
    let set_status = match req.status {
        Some(Some(status)) => Some(status),
        _ => None,
    };
    let clear_status = matches!(req.status, Some(None));
    Ok(GradeChange {
        set_score,
        clear_score,
        set_status,
        clear_status,
    })
}

#[cfg(test)]
#[path = "grade_api_tests.rs"]
mod grade_api_tests;
