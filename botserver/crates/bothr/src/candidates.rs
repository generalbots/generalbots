//! Read-only recruiting projection. An imported profile isn't an application.
//! Do not expose private fields, contact data or the underlying metadata.
use axum::{extract::Query, http::{HeaderMap, StatusCode}, Json};
use diesel::{RunQueryDsl, sql_types::{BigInt, Bool, Text}};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{db, handlers::resolve_branch};

#[derive(Deserialize)]
pub(crate) struct Filter {
    review: Option<bool>,
    q: Option<String>,
    offset: Option<i64>,
}

#[derive(diesel::QueryableByName)]
struct Entry {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    title: String,
    #[diesel(sql_type = BigInt)]
    total: i64,
}

pub(crate) async fn list_candidates(
    headers: HeaderMap,
    Query(query): Query<Filter>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let review = query.review.unwrap_or(false);
    let offset = query.offset.unwrap_or(0).clamp(0, 1_000_000);
    let term = query.q.unwrap_or_default().trim().chars().take(120).collect::<String>();
    let rows = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "HR unavailable".to_owned()))?;
        diesel::sql_query(
            "WITH profiles AS (
                SELECT p.id, btrim(concat_ws(' ', p.first_name, p.last_name)) AS name,
                    coalesce(p.job_title, '') AS title,
                    (lower(coalesce(p.custom_fields->>'kind', '')) IN ('candidate','applicant')
                     OR lower(coalesce(p.custom_fields->>'status','')) IN ('applied','applicant','candidate','screening','interview')
                     OR coalesce(p.custom_fields->>'application_id','') <> '') AS applicant,
                    (p.hire_date IS NULL AND p.user_id IS NULL
                     AND (p.custom_fields ? 'legacy_id' OR p.custom_fields ? 'legacy_uuid'
                          OR lower(coalesce(p.custom_fields->>'source','')) IN ('legacy-xrm','legacy_xrm','xrm'))
                     AND NOT EXISTS (SELECT 1 FROM hr_employees e WHERE e.branch_id = p.branch_id
                       AND (e.id = p.id OR (nullif(btrim(p.email),'') IS NOT NULL AND lower(e.email) = lower(p.email))))) AS unverified
                FROM people p WHERE p.branch_id = $1 AND p.is_active
             ) SELECT id, name, title, count(*) OVER () AS total FROM profiles
             WHERE name <> '' AND (CASE WHEN $2 THEN unverified AND NOT applicant ELSE applicant END)
             AND strpos(lower(name || ' ' || title), lower($3)) > 0
             ORDER BY lower(name), id LIMIT 25 OFFSET $4"
        ).bind::<diesel::sql_types::Uuid, _>(branch)
            .bind::<Bool, _>(review)
            .bind::<Text, _>(term)
            .bind::<BigInt, _>(offset)
            .load::<Entry>(&mut conn)
            .map_err(db::map_diesel_err)
    }).await.map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "HR unavailable".to_owned()))??;
    let total = rows.first().map_or(0, |row| row.total);
    let items: Vec<_> = rows.into_iter().map(|row| json!({
        "id": row.id, "name": row.name, "title": row.title
    })).collect();
    Ok(Json(json!({ "items": items, "total": total })))
}
