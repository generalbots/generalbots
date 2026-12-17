//! #4442 — shared reads for internal vacancies and their public page.

use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use diesel::{OptionalExtension, RunQueryDsl};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::db;

const VACANCY_SELECT: &str = "SELECT v.id, v.branch_id, v.position, v.department, v.status, \
    v.public_slug, v.public_organization, v.employer, v.description, v.location, \
    v.work_mode, v.employment_type, v.duties, v.public_language, v.published_at, \
    v.closed_at, v.application_deadline, v.opened_at, \
    (SELECT COUNT(*) FROM hr_job_applications a \
      WHERE a.vacancy_id = v.id AND a.branch_id = v.branch_id) AS candidates \
    FROM hr_recruitment v";

const LIVE_CONDITION: &str = "v.published_at IS NOT NULL AND v.closed_at IS NULL \
    AND lower(v.status) = 'open' AND v.public_slug IS NOT NULL \
    AND NULLIF(v.public_slug, '') IS NOT NULL \
    AND v.public_organization IS NOT NULL \
    AND NULLIF(v.public_organization, '') IS NOT NULL \
    AND (v.application_deadline IS NULL OR v.application_deadline >= CURRENT_DATE)";

#[derive(Debug, Clone, diesel::QueryableByName)]
pub(crate) struct VacancyRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub position: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub department: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub status: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub public_slug: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub public_organization: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub employer: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub description: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub location: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub work_mode: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub employment_type: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub duties: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub public_language: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    pub published_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    pub closed_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)]
    pub application_deadline: Option<NaiveDate>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub opened_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    pub candidates: i64,
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    count: i64,
}

/// True only while the published vacancy accepts applications.
pub(crate) fn is_live(row: &VacancyRow, today: NaiveDate) -> bool {
    row.published_at.is_some()
        && row.closed_at.is_none()
        && row.status.eq_ignore_ascii_case("open")
        && row
            .public_slug
            .as_deref()
            .is_some_and(|slug| !slug.trim().is_empty())
        && row
            .public_organization
            .as_deref()
            .is_some_and(|organization| !organization.trim().is_empty())
        && row
            .application_deadline
            .as_ref()
            .map_or(true, |deadline| *deadline >= today)
}

pub(crate) fn public_url(row: &VacancyRow) -> Option<String> {
    let organization = row.public_organization.as_deref()?.trim();
    let slug = row.public_slug.as_deref()?.trim();
    if organization.is_empty() || slug.is_empty() {
        return None;
    }
    Some(format!("/careers/{organization}/{slug}"))
}

pub(crate) fn item_json(row: &VacancyRow, today: NaiveDate) -> Value {
    let live = is_live(row, today);
    let url = if live { public_url(row) } else { None };
    let public_state = if live {
        "published"
    } else if row.public_slug.is_some() {
        "closed"
    } else {
        "internal"
    };
    json!({
        "id": row.id,
        "position": &row.position,
        "department": &row.department,
        "status": &row.status,
        "visibility": if live { "public" } else { "internal" },
        "public_state": public_state,
        "public_url": url,
        "public_slug": row.public_slug.as_deref(),
        "public_organization": row.public_organization.as_deref(),
        "employer": &row.employer,
        "description": &row.description,
        "location": &row.location,
        "work_mode": &row.work_mode,
        "employment_type": &row.employment_type,
        "duties": &row.duties,
        "public_language": &row.public_language,
        "application_deadline": row.application_deadline.as_ref().map(|date| date.to_string()),
        "published_at": row.published_at.as_ref(),
        "closed_at": row.closed_at.as_ref(),
        "opened_at": &row.opened_at,
        "candidates": row.candidates,
        "applications": row.candidates,
    })
}

pub(crate) fn get_by_id_branch(
    conn: &mut diesel::PgConnection,
    id: Uuid,
    branch: Uuid,
) -> Result<Option<VacancyRow>, (StatusCode, String)> {
    let sql = format!(
        "{} WHERE v.id = $1 AND v.branch_id = $2 LIMIT 1",
        VACANCY_SELECT
    );
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<VacancyRow>(conn)
        .optional()
        .map_err(db::map_diesel_err)
}

pub(crate) fn get_public(
    conn: &mut diesel::PgConnection,
    organization: &str,
    slug: &str,
) -> Result<Option<VacancyRow>, (StatusCode, String)> {
    let sql = format!(
        "{} WHERE v.public_organization = $1 AND v.public_slug = $2 LIMIT 1",
        VACANCY_SELECT
    );
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Text, _>(organization)
        .bind::<diesel::sql_types::Text, _>(slug)
        .get_result::<VacancyRow>(conn)
        .optional()
        .map_err(db::map_diesel_err)
}

pub(crate) fn list_by_branch(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
) -> Result<Vec<VacancyRow>, (StatusCode, String)> {
    let sql = format!(
        "{} WHERE v.branch_id = $1 ORDER BY v.opened_at DESC LIMIT 500",
        VACANCY_SELECT
    );
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .load::<VacancyRow>(conn)
        .map_err(db::map_diesel_err)
}

pub(crate) fn list_live_by_org(
    conn: &mut diesel::PgConnection,
    organization: &str,
) -> Result<Vec<VacancyRow>, (StatusCode, String)> {
    let sql = format!(
        "{} WHERE v.public_organization = $1 AND {} \
         ORDER BY v.published_at DESC, v.opened_at DESC LIMIT 200",
        VACANCY_SELECT, LIVE_CONDITION
    );
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Text, _>(organization)
        .load::<VacancyRow>(conn)
        .map_err(db::map_diesel_err)
}

pub(crate) fn list_live_all(
    conn: &mut diesel::PgConnection,
) -> Result<Vec<VacancyRow>, (StatusCode, String)> {
    let sql = format!(
        "{} WHERE {} \
         ORDER BY v.public_organization ASC, v.published_at DESC LIMIT 500",
        VACANCY_SELECT, LIVE_CONDITION
    );
    diesel::sql_query(sql)
        .load::<VacancyRow>(conn)
        .map_err(db::map_diesel_err)
}

pub(crate) fn count_branch_applications(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
) -> Result<i64, (StatusCode, String)> {
    diesel::sql_query(
        "SELECT COUNT(*) AS count FROM hr_job_applications WHERE branch_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<CountRow>(conn)
    .map(|row| row.count)
    .map_err(db::map_diesel_err)
}
