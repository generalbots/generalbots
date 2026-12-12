//! Leads endpoints for the Sales XRM suite app.

use axum::extract::Json;
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use diesel::RunQueryDsl;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::branch::resolve_branch;
use crate::db;
use crate::storage::ensure_schema_sync;
use crate::values::{lead_score, status_or_default};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Lead {
    pub id: Uuid,
    pub name: String,
    pub company: String,
    pub source: String,
    pub score: i32,
    pub status: String,
    pub owner: String,
    pub created_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct NewLead {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub company: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub score: Option<i32>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub owner: String,
}

pub async fn list_leads(
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let branch = resolve_branch(&headers, pool);
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        company: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        source: String,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        score: i32,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        owner: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        created_at: chrono::DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, name, company, source, score, status, owner, created_at
         FROM sales_leads WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id, "name": r.name, "company": r.company, "source": r.source,
                "score": r.score, "status": r.status, "owner": r.owner, "created_at": r.created_at,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({ "items": items })))
}

pub async fn create_lead(
    headers: HeaderMap,
    Json(req): Json<NewLead>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    if req.name.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "lead name is required".to_string()));
    }
    let pool = db::pool()?;
    let branch = resolve_branch(&headers, pool);
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let id = Uuid::new_v4();
    let now = Utc::now();
    diesel::sql_query(
        "INSERT INTO sales_leads (id, name, company, source, score, status, owner, created_at, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(&req.name)
    .bind::<diesel::sql_types::Text, _>(&req.company)
    .bind::<diesel::sql_types::Text, _>(&req.source)
    .bind::<diesel::sql_types::Integer, _>(lead_score(req.score))
    .bind::<diesel::sql_types::Text, _>(status_or_default(&req.status, "new"))
    .bind::<diesel::sql_types::Text, _>(&req.owner)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(
        serde_json::json!({ "item": { "id": id, "created_at": now } }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_lead_payload_tolerates_missing_optional_fields() {
        let parsed: Result<NewLead, _> = serde_json::from_str(r#"{"name":"Ada"}"#);
        assert!(parsed.is_ok(), "a lead with only a name must deserialize");
        if let Ok(lead) = parsed {
            assert_eq!(lead.name, "Ada");
            assert_eq!(lead.score, None);
            assert!(lead.company.is_empty());
            assert!(lead.status.is_empty());
        }
    }
}
