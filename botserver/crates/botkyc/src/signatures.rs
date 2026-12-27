//! Signature requests: list, create, inspect, sign and decline.
//!
//! A request is attached to one branch-scoped document. Signing requires an
//! explicit review confirmation, stores the captured stroke image and appends
//! the signed-document hash record; repeating the same accepted signature is a
//! read of the already-signed request, never a second row.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::{OptionalExtension, RunQueryDsl};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::commit::{http_error, KycUpdateError};
use crate::db;
use crate::handlers::resolve_branch;
use crate::storage::ensure_schema_sync;

const LIST_LIMIT: i64 = 500;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Signature {
    pub id: Uuid,
    pub document_id: Uuid,
    pub document_name: String,
    pub document_type: String,
    pub signer_name: String,
    pub signer_email: String,
    /// Convenience alias used by the review/signing UI.
    pub signer: String,
    pub status: String,
    pub requested_at: DateTime<Utc>,
    pub signed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct CreateSignature {
    #[serde(default)]
    pub document_id: Option<Uuid>,
    #[serde(default)]
    pub profile_id: Option<Uuid>,
    #[serde(default)]
    pub document_type: Option<String>,
    #[serde(default)]
    pub document_name: Option<String>,
    #[serde(default)]
    pub signer_name: String,
    #[serde(default)]
    pub signer_email: String,
}

#[derive(diesel::QueryableByName)]
struct SignatureRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    document_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    document_name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    document_type: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    signer_name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    signer_email: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    signed_at: Option<DateTime<Utc>>,
}

impl From<SignatureRow> for Signature {
    fn from(row: SignatureRow) -> Self {
        Self {
            id: row.id,
            document_id: row.document_id,
            document_name: row.document_name,
            document_type: row.document_type,
            signer: row.signer_name.clone(),
            signer_name: row.signer_name,
            signer_email: row.signer_email,
            status: row.status,
            requested_at: row.created_at,
            created_at: row.created_at,
            signed_at: row.signed_at,
        }
    }
}

const SELECT_SIGNATURE: &str = "\
    s.id, s.document_id, \
    COALESCE(d.document_number, '') AS document_name, \
    COALESCE(d.document_type, 'other') AS document_type, \
    COALESCE(s.signer_name, '') AS signer_name, \
    COALESCE(s.signer_email, '') AS signer_email, \
    COALESCE(s.status, 'pending') AS status, \
    s.created_at, s.signed_at";

pub(crate) fn internal(error: impl std::fmt::Display) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}

pub(crate) fn load_one(
    conn: &mut PgConnection,
    branch: Uuid,
    id: Uuid,
) -> QueryResult<Option<Signature>> {
    let row: Option<SignatureRow> = diesel::sql_query(format!(
        "SELECT {SELECT_SIGNATURE} FROM identity_signatures s \
         LEFT JOIN identity_documents d ON d.id = s.document_id AND d.branch_id = s.branch_id \
         WHERE s.branch_id = $1 AND s.id = $2"
    ))
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(id)
    .get_result(conn)
    .optional()?;
    Ok(row.map(Signature::from))
}

pub async fn list_signatures(
    headers: HeaderMap,
) -> Result<Json<Vec<Signature>>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(internal)?;
    let rows: Vec<SignatureRow> = diesel::sql_query(format!(
        "SELECT {SELECT_SIGNATURE} FROM identity_signatures s \
         LEFT JOIN identity_documents d ON d.id = s.document_id AND d.branch_id = s.branch_id \
         WHERE s.branch_id = $1 \
         ORDER BY COALESCE(s.signed_at, s.created_at) DESC LIMIT $2"
    ))
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::BigInt, _>(LIST_LIMIT)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(rows.into_iter().map(Signature::from).collect()))
}

pub async fn get_signature(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Signature>, (StatusCode, String)> {
    let parsed = parse_id(&id)?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(internal)?;
    let signature = load_one(&mut conn, branch, parsed)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Signature {id} not found")))?;
    Ok(Json(signature))
}

pub(crate) fn parse_id(id: &str) -> Result<Uuid, (StatusCode, String)> {
    Uuid::parse_str(id).map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id '{id}': {e}")))
}

pub(crate) fn clean(value: &str, max: usize) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(max).collect())
}

fn active_bot(conn: &mut PgConnection, branch: Uuid) -> Result<Uuid, KycUpdateError> {
    #[derive(diesel::QueryableByName)]
    struct BotRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    diesel::sql_query(
        "SELECT id FROM bots WHERE branch_id = $1 AND is_active = true \
         ORDER BY is_default_for_branch DESC, created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<BotRow>(conn)
    .optional()?
    .map(|row| row.id)
    .ok_or_else(|| {
        http_error(
            StatusCode::CONFLICT,
            "no active bot in this workspace: cannot create a signature request",
        )
    })
}

/// `POST /api/kyc/signatures` — opens a pending signature request. When no
/// document is given, a branch-scoped document row is created so the request
/// is immediately usable by the signing pad.
pub async fn create_signature(
    headers: HeaderMap,
    Json(req): Json<CreateSignature>,
) -> Result<Json<Signature>, (StatusCode, String)> {
    let signer_name = clean(&req.signer_name, 200).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "signer_name is required".to_string(),
        )
    })?;
    let signer_email = clean(&req.signer_email, 255).unwrap_or_default();
    let document_name = clean(req.document_name.as_deref().unwrap_or(""), 100)
        .unwrap_or_else(|| "Signature request".to_string());
    let document_type = clean(req.document_type.as_deref().unwrap_or(""), 30)
        .map(|value| value.to_lowercase().replace([' ', '-'], "_"))
        .unwrap_or_else(|| "other".to_string());
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(internal)?;
    let signature_id = conn
        .transaction::<Uuid, KycUpdateError, _>(|tx| {
            let bot_id = active_bot(tx, branch)?;
            #[derive(diesel::QueryableByName)]
            struct DocRow {
                #[diesel(sql_type = diesel::sql_types::Uuid)]
                profile_id: Uuid,
            }
            let (profile_id, document_id) = match req.document_id {
                Some(document_id) => {
                    let doc = diesel::sql_query(
                        "SELECT profile_id FROM identity_documents \
                         WHERE id = $1 AND branch_id = $2",
                    )
                    .bind::<diesel::sql_types::Uuid, _>(document_id)
                    .bind::<diesel::sql_types::Uuid, _>(branch)
                    .get_result::<DocRow>(tx)
                    .optional()?
                    .ok_or_else(|| {
                        http_error(
                            StatusCode::NOT_FOUND,
                            format!("Document {document_id} not found"),
                        )
                    })?;
                    (doc.profile_id, document_id)
                }
                None => {
                    let profile_id = resolve_profile(
                        tx,
                        branch,
                        bot_id,
                        req.profile_id,
                        &signer_name,
                        &signer_email,
                    )?;
                    let id = Uuid::new_v4();
                    diesel::sql_query(
                        "INSERT INTO identity_documents \
                         (id, bot_id, profile_id, branch_id, document_type, document_number, \
                          verification_status, created_at) \
                         VALUES ($1, $2, $3, $4, $5, $6, 'pending', NOW())",
                    )
                    .bind::<diesel::sql_types::Uuid, _>(id)
                    .bind::<diesel::sql_types::Uuid, _>(bot_id)
                    .bind::<diesel::sql_types::Uuid, _>(profile_id)
                    .bind::<diesel::sql_types::Uuid, _>(branch)
                    .bind::<diesel::sql_types::Text, _>(&document_type)
                    .bind::<diesel::sql_types::Text, _>(&document_name)
                    .execute(tx)?;
                    (profile_id, id)
                }
            };
            let id = Uuid::new_v4();
            diesel::sql_query(
                "INSERT INTO identity_signatures \
                 (id, bot_id, profile_id, document_id, branch_id, signature_data, \
                  signer_name, signer_email, status, signed_at, created_at) \
                 VALUES ($1, $2, $3, $4, $5, '', $6, $7, 'pending', NULL, NOW())",
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(bot_id)
            .bind::<diesel::sql_types::Uuid, _>(profile_id)
            .bind::<diesel::sql_types::Uuid, _>(document_id)
            .bind::<diesel::sql_types::Uuid, _>(branch)
            .bind::<diesel::sql_types::Text, _>(&signer_name)
            .bind::<diesel::sql_types::Text, _>(&signer_email)
            .execute(tx)?;
            Ok(id)
        })
        .map_err(KycUpdateError::into_http)?;
    let signature = load_one(&mut conn, branch, signature_id)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Signature not found".to_string()))?;
    Ok(Json(signature))
}

fn resolve_profile(
    conn: &mut PgConnection,
    branch: Uuid,
    bot_id: Uuid,
    requested: Option<Uuid>,
    signer_name: &str,
    signer_email: &str,
) -> Result<Uuid, KycUpdateError> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    if let Some(profile_id) = requested {
        let row = diesel::sql_query(
            "SELECT id FROM identity_profiles WHERE id = $1 AND branch_id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(profile_id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<Row>(conn)
        .optional()?
        .ok_or_else(|| http_error(StatusCode::NOT_FOUND, format!("Profile {profile_id} not found")))?;
        return Ok(row.id);
    }
    if let Some(row) = diesel::sql_query(
        "SELECT id FROM identity_profiles WHERE branch_id = $1 \
         ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<Row>(conn)
    .optional()?
    {
        return Ok(row.id);
    }
    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO identity_profiles \
         (id, bot_id, person_id, branch_id, legal_name, tax_id, email, \
          kyc_status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, '', $6, 'pending', NOW(), NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(signer_name)
    .bind::<diesel::sql_types::Text, _>(signer_email)
    .execute(conn)?;
    Ok(id)
}

/// `POST /api/kyc/signatures/:id/decline` — refuses an open request.
pub async fn decline_signature(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Signature>, (StatusCode, String)> {
    let parsed = parse_id(&id)?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(internal)?;
    let existing = load_one(&mut conn, branch, parsed)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Signature {id} not found")))?;
    if existing.status == "signed" {
        return Err((
            StatusCode::CONFLICT,
            format!("Signature {id} is already signed"),
        ));
    }
    diesel::sql_query(
        "UPDATE identity_signatures SET status = 'declined' \
         WHERE id = $1 AND branch_id = $2 AND status <> 'signed'",
    )
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    let signature = load_one(&mut conn, branch, parsed)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Signature {id} not found")))?;
    Ok(Json(signature))
}
