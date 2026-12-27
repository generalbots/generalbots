//! #4442 — authorized publication of an internal vacancy.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::{NaiveDate, Utc};
use diesel::{OptionalExtension, RunQueryDsl};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::db;
use crate::handlers::resolve_branch;
use crate::recruitment_store as store;
use crate::storage::ensure_schema_sync;

#[derive(Debug, Default, Deserialize)]
pub struct PublishVacancyRequest {
    pub employer: Option<String>,
    pub description: Option<String>,
    pub location: Option<String>,
    pub work_mode: Option<String>,
    pub employment_type: Option<String>,
    pub duties: Option<String>,
    pub public_language: Option<String>,
    pub application_deadline: Option<String>,
}

#[derive(Debug)]
struct ValidatedVacancy {
    employer: String,
    description: String,
    location: String,
    work_mode: String,
    employment_type: String,
    duties: String,
    public_language: String,
    application_deadline: Option<NaiveDate>,
}

fn clean_text(
    raw: Option<&str>,
    max_chars: usize,
    empty: &'static str,
    too_long: &'static str,
) -> Result<String, &'static str> {
    let text = raw.unwrap_or("").trim();
    if text.is_empty() {
        return Err(empty);
    }
    if text.chars().count() > max_chars {
        return Err(too_long);
    }
    Ok(text.to_string())
}

fn normalize_work_mode(raw: Option<&str>) -> Result<String, &'static str> {
    let value = raw
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
        .replace('_', "-")
        .replace(' ', "-");
    match value.as_str() {
        "onsite" | "on-site" | "office" => Ok("onsite".to_string()),
        "hybrid" => Ok("hybrid".to_string()),
        "remote" => Ok("remote".to_string()),
        _ => Err("Choose on-site, hybrid or remote."),
    }
}

fn normalize_employment_type(raw: Option<&str>) -> Result<String, &'static str> {
    let value = raw
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
        .replace('_', "-")
        .replace(' ', "-");
    match value.as_str() {
        "full-time" | "fulltime" => Ok("full-time".to_string()),
        "part-time" | "parttime" => Ok("part-time".to_string()),
        "contractor" | "contract" => Ok("contractor".to_string()),
        "intern" | "internship" => Ok("intern".to_string()),
        "temporary" | "temp" => Ok("temporary".to_string()),
        _ => Err("Choose a supported employment type."),
    }
}

fn normalize_language(raw: Option<&str>) -> Result<String, &'static str> {
    let value = raw
        .unwrap_or("en")
        .trim()
        .replace('_', "-")
        .to_ascii_lowercase();
    match value.as_str() {
        "" | "en" => Ok("en".to_string()),
        "pt" | "pt-br" => Ok("pt-BR".to_string()),
        "es" => Ok("es".to_string()),
        "fr" => Ok("fr".to_string()),
        "de" => Ok("de".to_string()),
        "it" => Ok("it".to_string()),
        "ru" => Ok("ru".to_string()),
        "ja" => Ok("ja".to_string()),
        "ko" => Ok("ko".to_string()),
        "zh" | "zh-cn" => Ok("zh-CN".to_string()),
        _ => Err("Choose a supported public language."),
    }
}

fn parse_deadline(raw: Option<&str>) -> Result<Option<NaiveDate>, &'static str> {
    let text = raw.unwrap_or("").trim();
    if text.is_empty() {
        return Ok(None);
    }
    let date = NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .map_err(|_| "Enter the application deadline as YYYY-MM-DD.")?;
    if date < Utc::now().date_naive() {
        return Err("The application deadline cannot be in the past.");
    }
    Ok(Some(date))
}

fn validate_publication(
    request: &PublishVacancyRequest,
) -> Result<ValidatedVacancy, &'static str> {
    let employer = clean_text(
        request.employer.as_deref(),
        200,
        "Enter the employer name.",
        "The employer name is too long.",
    )?;
    let work_mode = normalize_work_mode(request.work_mode.as_deref())?;
    let raw_location = request.location.as_deref().unwrap_or("").trim();
    let location = if raw_location.is_empty() {
        if work_mode == "remote" {
            String::new()
        } else {
            return Err("Enter a location or choose remote.");
        }
    } else if raw_location.chars().count() > 200 {
        return Err("The location is too long.");
    } else {
        raw_location.to_string()
    };
    let description = clean_text(
        request.description.as_deref(),
        5_000,
        "Enter a description for the public page.",
        "The description is too long.",
    )?;
    let duties = clean_text(
        request.duties.as_deref(),
        5_000,
        "Enter the duties for the public page.",
        "The duties are too long.",
    )?;
    let employment_type = normalize_employment_type(request.employment_type.as_deref())?;
    let public_language = normalize_language(request.public_language.as_deref())?;
    let application_deadline = parse_deadline(request.application_deadline.as_deref())?;
    Ok(ValidatedVacancy {
        employer,
        description,
        location,
        work_mode,
        employment_type,
        duties,
        public_language,
        application_deadline,
    })
}

fn slugify(raw: &str, max_chars: usize) -> String {
    let mut slug = String::new();
    let mut pending_dash = false;
    for character in raw.chars() {
        if character.is_ascii_alphanumeric() {
            if pending_dash && !slug.is_empty() {
                slug.push('-');
            }
            pending_dash = false;
            slug.push(character.to_ascii_lowercase());
            if slug.chars().count() >= max_chars {
                break;
            }
        } else {
            pending_dash = true;
        }
    }
    slug.trim_matches('-').to_string()
}

fn short_id(id: Uuid) -> String {
    id.simple().to_string().chars().take(12).collect()
}

fn vacancy_slug(position: &str, id: Uuid) -> String {
    let base = slugify(position, 60);
    let prefix = if base.is_empty() {
        "vacancy".to_string()
    } else {
        base
    };
    format!("{prefix}-{}", short_id(id))
}

fn resolve_public_organization(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
) -> Result<String, (StatusCode, String)> {
    #[derive(diesel::QueryableByName)]
    struct OrgRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        slug: String,
    }
    let row = diesel::sql_query(
        "SELECT COALESCE(NULLIF(b.slug, ''), NULLIF(o.slug, ''), '') AS slug \
         FROM branches b LEFT JOIN organizations o ON o.org_id = b.org_id \
         WHERE b.id = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<OrgRow>(conn)
    .optional()
    .map_err(db::map_diesel_err)?;
    let candidate = row.map(|item| item.slug).unwrap_or_default();
    let slug = slugify(&candidate, 60);
    if !slug.is_empty() {
        return Ok(slug);
    }
    if branch.is_nil() {
        Ok("default".to_string())
    } else {
        Ok(format!("branch-{}", short_id(branch)))
    }
}

fn pool_connection() -> Result<diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<diesel::PgConnection>>, (StatusCode, String)> {
    let pool = db::pool()?;
    pool.get()
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {error}")))
}

pub async fn list_recruitment(
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let mut conn = pool_connection()?;
    let today = Utc::now().date_naive();
    let rows = store::list_by_branch(&mut conn, branch)?;
    let items: Vec<Value> = rows.iter().map(|row| store::item_json(row, today)).collect();
    let counts = crate::recruitment_stage::pipeline_counts(&mut conn, branch)?;
    let pipeline = if counts.total == 0 {
        // No stored applications yet: only the observed zero can be claimed.
        json!({
            "applied": 0,
            "screening": Value::Null,
            "interview": Value::Null,
            "hired": Value::Null,
        })
    } else {
        json!({
            "applied": counts.applied,
            "screening": counts.screening,
            "interview": counts.interview,
            "hired": counts.hired,
            "rejected": counts.rejected,
        })
    };
    Ok(Json(json!({
        "items": items,
        "pipeline": pipeline,
    })))
}

pub async fn publish_vacancy(
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(request): Json<PublishVacancyRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let validated = validate_publication(&request)
        .map_err(|message| (StatusCode::UNPROCESSABLE_ENTITY, message.to_string()))?;
    let mut conn = pool_connection()?;
    let existing = store::get_by_id_branch(&mut conn, id, branch)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Vacancy not found.".to_string()))?;
    if existing.closed_at.is_some() || existing.status.eq_ignore_ascii_case("closed") {
        return Err((
            StatusCode::CONFLICT,
            "Closed vacancies cannot be published again.".to_string(),
        ));
    }
    let public_organization = resolve_public_organization(&mut conn, branch)?;
    let public_slug = match existing.public_slug.as_deref().map(str::trim) {
        Some(slug) if !slug.is_empty() => slug.to_string(),
        _ => vacancy_slug(&existing.position, Uuid::new_v4()),
    };
    diesel::sql_query(
        "UPDATE hr_recruitment SET employer = $2, description = $3, location = $4, \
         work_mode = $5, employment_type = $6, duties = $7, public_language = $8, \
         application_deadline = $9, public_slug = $10, public_organization = $11, \
         published_at = COALESCE(published_at, NOW()), closed_at = NULL, \
         updated_at = NOW() \
         WHERE id = $1 AND branch_id = $12",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(&validated.employer)
    .bind::<diesel::sql_types::Text, _>(&validated.description)
    .bind::<diesel::sql_types::Text, _>(&validated.location)
    .bind::<diesel::sql_types::Text, _>(&validated.work_mode)
    .bind::<diesel::sql_types::Text, _>(&validated.employment_type)
    .bind::<diesel::sql_types::Text, _>(&validated.duties)
    .bind::<diesel::sql_types::Text, _>(&validated.public_language)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(validated.application_deadline)
    .bind::<diesel::sql_types::Text, _>(&public_slug)
    .bind::<diesel::sql_types::Text, _>(&public_organization)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    let updated = store::get_by_id_branch(&mut conn, id, branch)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Vacancy not found.".to_string()))?;
    Ok(Json(json!({
        "item": store::item_json(&updated, Utc::now().date_naive()),
    })))
}

pub async fn withdraw_vacancy(
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let mut conn = pool_connection()?;
    let changed = diesel::sql_query(
        "UPDATE hr_recruitment SET status = 'closed', closed_at = NOW(), updated_at = NOW() \
         WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    if changed == 0 {
        return Err((StatusCode::NOT_FOUND, "Vacancy not found.".to_string()));
    }
    let updated = store::get_by_id_branch(&mut conn, id, branch)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Vacancy not found.".to_string()))?;
    Ok(Json(json!({
        "item": store::item_json(&updated, Utc::now().date_naive()),
    })))
}

#[derive(diesel::QueryableByName)]
struct ApplicationRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    vacancy_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    full_name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    email: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    phone: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    cover_letter: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: chrono::DateTime<Utc>,
}

pub async fn list_vacancy_applications(
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let mut conn = pool_connection()?;
    let vacancy = store::get_by_id_branch(&mut conn, id, branch)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Vacancy not found.".to_string()))?;
    let rows: Vec<ApplicationRow> = diesel::sql_query(
        "SELECT id, vacancy_id, full_name, email, phone, cover_letter, status, created_at \
         FROM hr_job_applications WHERE vacancy_id = $1 AND branch_id = $2 \
         ORDER BY created_at DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(vacancy.id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<Value> = rows
        .into_iter()
        .map(|row| {
            json!({
                "id": row.id,
                "vacancy_id": row.vacancy_id,
                "full_name": row.full_name,
                "email": row.email,
                "phone": row.phone,
                "cover_letter": row.cover_letter,
                "status": row.status,
                "created_at": row.created_at,
            })
        })
        .collect();
    Ok(Json(json!({
        "vacancy_id": vacancy.id,
        "count": items.len(),
        "items": items,
    })))
}
