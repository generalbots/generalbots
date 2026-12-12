//! #3328 — the company business plan lives inside Goals as a versioned view.
//! One current row per `(org_id, language)`; the partial unique index in
//! migration `6.9.39-xrm-categories-intel` enforces it, and [`select_current`]
//! documents the rule for callers/tests.

use axum::{
    extract::{Query, State},
    Json,
};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::{AuthenticatedUser, DbPool, GetBotContextFn};

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = crate::schema::business_plans)]
pub struct BusinessPlan {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub legacy_id: Option<String>,
    pub version: i32,
    pub language: String,
    pub title: String,
    pub body: String,
    pub is_current: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Serialize)]
pub struct BusinessPlanView {
    pub language: String,
    pub current: Option<BusinessPlan>,
    pub versions: Vec<BusinessPlan>,
}

#[derive(Debug, Deserialize)]
pub struct BusinessPlanQuery {
    pub language: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PutBusinessPlan {
    pub language: Option<String>,
    pub title: String,
    pub body: String,
}

fn db_error<E: std::fmt::Display>(e: E) -> (axum::http::StatusCode, String) {
    (
        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        format!("DB error: {e}"),
    )
}

/// The current plan is the single `is_current` row of a language; a newer
/// version always supersedes it. Kept pure so the uniqueness rule is testable
/// without a database.
pub fn select_current<'a>(plans: &'a [BusinessPlan], language: &str) -> Option<&'a BusinessPlan> {
    let mut candidates: Vec<&BusinessPlan> = plans
        .iter()
        .filter(|p| p.language == language && p.is_current)
        .collect();
    candidates.sort_by(|a, b| b.version.cmp(&a.version));
    candidates.first().copied()
}

/// `GET /api/goals/business-plan?language=`
pub async fn get_business_plan(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    Query(query): Query<BusinessPlanQuery>,
) -> Result<Json<BusinessPlanView>, (axum::http::StatusCode, String)> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let language = query.language.unwrap_or_else(|| "en".to_string());
    let mut conn = pool.get().map_err(db_error)?;

    let mut versions: Vec<BusinessPlan> = crate::schema::business_plans::table
        .filter(crate::schema::business_plans::branch_id.eq(branch_id))
        .filter(crate::schema::business_plans::org_id.eq(org_id))
        .filter(crate::schema::business_plans::language.eq(&language))
        .order(crate::schema::business_plans::version.desc())
        .load(&mut conn)
        .map_err(db_error)?;
    versions.sort_by(|a, b| b.version.cmp(&a.version));
    let current = select_current(&versions, &language).cloned();
    Ok(Json(BusinessPlanView {
        language,
        current,
        versions,
    }))
}

/// `PUT /api/goals/business-plan` — admin-only; writes a new current version.
pub async fn put_business_plan(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Json(req): Json<PutBusinessPlan>,
) -> Result<Json<BusinessPlanView>, (axum::http::StatusCode, String)> {
    if !user.is_admin() {
        return Err((
            axum::http::StatusCode::FORBIDDEN,
            "only an admin may edit the business plan".to_string(),
        ));
    }
    let title = req.title.trim();
    if title.is_empty() {
        return Err((
            axum::http::StatusCode::BAD_REQUEST,
            "title is required".to_string(),
        ));
    }
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let language = req.language.unwrap_or_else(|| "en".to_string());
    let mut conn = pool.get().map_err(db_error)?;

    let next_version: i32 = crate::schema::business_plans::table
        .filter(crate::schema::business_plans::org_id.eq(org_id))
        .filter(crate::schema::business_plans::language.eq(&language))
        .select(diesel::dsl::max(crate::schema::business_plans::version))
        .first::<Option<i32>>(&mut conn)
        .map_err(db_error)?
        .unwrap_or(0)
        + 1;

    // Retire the previous current row first so the partial unique index holds.
    diesel::update(
        crate::schema::business_plans::table
            .filter(crate::schema::business_plans::org_id.eq(org_id))
            .filter(crate::schema::business_plans::language.eq(&language))
            .filter(crate::schema::business_plans::is_current.eq(true)),
    )
    .set(crate::schema::business_plans::is_current.eq(false))
    .execute(&mut conn)
    .map_err(db_error)?;

    let now = chrono::Utc::now();
    let row = BusinessPlan {
        id: Uuid::new_v4(),
        org_id,
        branch_id,
        legacy_id: None,
        version: next_version,
        language,
        title: title.to_string(),
        body: req.body,
        is_current: true,
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(crate::schema::business_plans::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_error)?;

    get_business_plan(
        State((pool, get_bot_context)),
        Query(BusinessPlanQuery {
            language: Some(row.language),
        }),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn plan(version: i32, language: &str, current: bool) -> BusinessPlan {
        BusinessPlan {
            id: Uuid::new_v4(),
            org_id: Uuid::nil(),
            branch_id: Uuid::nil(),
            legacy_id: None,
            version,
            language: language.to_string(),
            title: format!("Plan v{version}"),
            body: String::new(),
            is_current: current,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn test_current_plan_is_unique_per_language() {
        let plans = vec![
            plan(1, "en", false),
            plan(2, "en", true),
            plan(2, "pt-BR", true),
        ];
        assert_eq!(
            select_current(&plans, "en").map(|p| p.version),
            Some(2),
            "exactly the current English version is selected"
        );
        assert_eq!(select_current(&plans, "pt-BR").map(|p| p.version), Some(2));
        assert!(select_current(&plans, "fr").is_none());
    }

    #[test]
    fn test_newest_current_wins_if_data_predates_the_index() {
        let plans = vec![plan(1, "en", true), plan(2, "en", true)];
        assert_eq!(select_current(&plans, "en").map(|p| p.version), Some(2));
    }
}
