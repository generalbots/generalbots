//! Signature and certificate endpoints (moved out of `handlers.rs` so each
//! module stays small; behaviour is unchanged).

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use diesel::{OptionalExtension, RunQueryDsl};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db;
use crate::handlers::resolve_branch;
use crate::storage::ensure_schema_sync;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Signature {
    pub id: Uuid,
    pub document_id: Uuid,
    pub signer_name: String,
    pub signer_email: String,
    pub status: String,
    pub signed_at: Option<chrono::DateTime<Utc>>,
    pub created_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Certificate {
    pub id: Uuid,
    pub subject: String,
    pub issuer: String,
    pub serial: String,
    pub valid_from: chrono::DateTime<Utc>,
    pub valid_until: chrono::DateTime<Utc>,
    pub status: String,
}

pub async fn list_signatures(headers: HeaderMap) -> Result<Json<Vec<Signature>>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)] document_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] signature_data: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] signed_at: chrono::DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, document_id, signature_data, signed_at
         FROM identity_signatures WHERE branch_id = $1 ORDER BY signed_at DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(rows.into_iter().map(|r| Signature {
        id: r.id,
        document_id: r.document_id,
        signer_name: r.signature_data,
        signer_email: String::new(),
        status: "signed".to_string(),
        signed_at: Some(r.signed_at),
        created_at: r.signed_at,
    }).collect()))
}

pub async fn sign_document(headers: HeaderMap, Path(id): Path<String>) -> Result<Json<Signature>, (StatusCode, String)> {
    let parsed = Uuid::parse_str(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id '{id}': {e}")))?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let now = Utc::now();
    let n = diesel::sql_query(
        "UPDATE identity_signatures SET signed_at = $1 WHERE id = $2 AND branch_id = $3",
    )
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    if n == 0 {
        return Err((StatusCode::NOT_FOUND, format!("Signature {id} not found")));
    }
    Ok(Json(Signature {
        id: parsed, document_id: Uuid::nil(), signer_name: String::new(), signer_email: String::new(),
        status: "signed".to_string(), signed_at: Some(now), created_at: now,
    }))
}

pub async fn list_certificates(headers: HeaderMap) -> Result<Json<Vec<Certificate>>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    // The identity_certificates table is not created by any migration yet,
    // so guard with to_regclass and return an empty list instead of 500ing.
    #[derive(diesel::QueryableByName)]
    struct RegRow {
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        exists: Option<String>,
    }
    let rows: Vec<RegRow> = diesel::sql_query(
        "SELECT to_regclass('public.identity_certificates')::text AS exists",
    )
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    if rows.is_empty() || rows[0].exists.is_none() {
        return Ok(Json(Vec::<Certificate>::new()));
    }
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] subject: String,
        #[diesel(sql_type = diesel::sql_types::Text)] issuer: String,
        #[diesel(sql_type = diesel::sql_types::Text)] serial: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] valid_from: chrono::DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] valid_until: chrono::DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, subject, issuer, serial, valid_from, valid_until, status
         FROM identity_certificates WHERE branch_id = $1 ORDER BY subject ASC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(rows.into_iter().map(|r| Certificate {
        id: r.id, subject: r.subject, issuer: r.issuer, serial: r.serial,
        valid_from: r.valid_from, valid_until: r.valid_until, status: r.status,
    }).collect()))
}

#[derive(Debug, Deserialize)]
pub struct RenewCertificate {
    #[serde(default)]
    pub validity_days: Option<i64>,
}

/// `POST /api/kyc/certificates/:id/renew` — extends one certificate of the
/// caller branch. The validity is clamped so a client cannot mint a
/// century-long certificate.
pub async fn renew_certificate(
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<RenewCertificate>,
) -> Result<Json<Certificate>, (StatusCode, String)> {
    let parsed = Uuid::parse_str(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id '{id}': {e}")))?;
    let days = req.validity_days.unwrap_or(365).clamp(1, 3650);
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] subject: String,
        #[diesel(sql_type = diesel::sql_types::Text)] issuer: String,
        #[diesel(sql_type = diesel::sql_types::Text)] serial: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] valid_from: chrono::DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] valid_until: chrono::DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
    }
    let row = diesel::sql_query(
        "UPDATE identity_certificates \
         SET valid_from = NOW(), valid_until = NOW() + ($1 || ' days')::interval, status = 'valid' \
         WHERE id = $2 AND branch_id = $3 \
         RETURNING id, subject, issuer, serial, valid_from, valid_until, status",
    )
    .bind::<diesel::sql_types::Text, _>(days.to_string())
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<Row>(&mut conn)
    .optional()
    .map_err(db::map_diesel_err)?
    .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Certificate {id} not found")))?;
    Ok(Json(Certificate {
        id: row.id,
        subject: row.subject,
        issuer: row.issuer,
        serial: row.serial,
        valid_from: row.valid_from,
        valid_until: row.valid_until,
        status: row.status,
    }))
}
