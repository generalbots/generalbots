//! KYC case creation, document intake, flagging and timeline endpoints.
//!
//! Every write is branch-scoped, runs inside one transaction when it touches
//! more than one table, and records the authenticated principal as the actor.
//! Keeping these flows beside `handlers.rs` lets the original decision path
//! stay small and regression-stable.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::{NaiveDate, Utc};
use diesel::prelude::*;
use diesel::{OptionalExtension, RunQueryDsl};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::commit::{http_error, KycUpdateError};
use crate::db;
use crate::handlers::resolve_branch;
use crate::lifecycle;
use crate::pack_store::validate_document_path;
use crate::storage::ensure_schema_sync;
use crate::verification::{self, Verification};

const DEFAULT_WORKFLOW: &str = "Identity and risk check";
const MAX_TEXT: usize = 200;
const MAX_DOCUMENT: usize = 100;

#[derive(Debug, Deserialize, Serialize)]
pub struct CreateVerification {
    #[serde(default)]
    pub profile_id: Option<Uuid>,
    #[serde(default)]
    pub legal_name: Option<String>,
    #[serde(default)]
    pub tax_id: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub workflow_name: Option<String>,
    #[serde(default)]
    pub document_type: Option<String>,
    #[serde(default)]
    pub document_number: Option<String>,
    #[serde(default)]
    pub document_expiry: Option<NaiveDate>,
    #[serde(default)]
    pub document_image: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct AddDocument {
    #[serde(default)]
    pub document_type: Option<String>,
    #[serde(default)]
    pub document_number: String,
    #[serde(default)]
    pub expiry_date: Option<NaiveDate>,
    #[serde(default)]
    pub image_url: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

pub(crate) fn clean(value: Option<&str>, max: usize) -> Option<String> {
    let trimmed = value?.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(max).collect())
}

fn normalize_document_type(value: Option<&str>) -> Result<String, KycUpdateError> {
    match clean(value, 30) {
        None => Ok("other".to_string()),
        Some(kind) => Ok(kind.to_lowercase().replace([' ', '-'], "_")),
    }
}

fn normalize_document_status(
    value: Option<&str>,
    expiry: Option<NaiveDate>,
) -> Result<String, KycUpdateError> {
    match clean(value, 30) {
        Some(status) => {
            let lowered = status.to_lowercase();
            match lowered.as_str() {
                "pending" | "verified" | "expired" | "missing" | "rejected" | "failed" => {
                    Ok(lowered)
                }
                "valid" | "approved" => Ok("verified".to_string()),
                _ => Err(http_error(
                    StatusCode::BAD_REQUEST,
                    format!("Unknown document status '{status}'"),
                )),
            }
        }
        None => {
            let today = Utc::now().date_naive();
            Ok(match expiry {
                Some(date) if date < today => "expired".to_string(),
                _ => "pending".to_string(),
            })
        }
    }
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
            "no active bot in this workspace: cannot create a KYC case",
        )
    })
}

fn append_step(existing: &serde_json::Value, document_number: Option<&str>) -> serde_json::Value {
    let mut list = lifecycle::documents_from_steps(existing);
    if let Some(number) = document_number {
        if !list.iter().any(|item| item == number) {
            list.push(number.to_string());
        }
    }
    serde_json::json!(list)
}

pub(crate) fn parse_case_id(id: &str) -> Result<Uuid, KycUpdateError> {
    Uuid::parse_str(id).map_err(|e| {
        http_error(
            StatusCode::BAD_REQUEST,
            format!("Invalid id '{id}': {e}"),
        )
    })
}

pub(crate) fn case_http(error: KycUpdateError) -> (StatusCode, String) {
    error.into_http()
}

/// `POST /api/kyc/verifications` — creates (or reuses) the identity profile,
/// opens a pending workflow and optionally records its first document.
pub async fn create_verification(
    headers: HeaderMap,
    Json(req): Json<CreateVerification>,
) -> Result<Json<Verification>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let legal_name = clean(req.legal_name.as_deref(), MAX_TEXT);
    let tax_id = clean(req.tax_id.as_deref(), 50).unwrap_or_default();
    let email = clean(req.email.as_deref(), 255);
    let phone = clean(req.phone.as_deref(), 50);
    let workflow_name = clean(req.workflow_name.as_deref(), 100)
        .unwrap_or_else(|| DEFAULT_WORKFLOW.to_string());
    let doc_type = req.document_type.as_deref().and_then(|v| clean(Some(v), 30));
    let doc_number = req.document_number.as_deref().and_then(|v| clean(Some(v), MAX_DOCUMENT));
    if doc_type.is_some() && doc_number.is_none() {
        return Err((
            StatusCode::BAD_REQUEST,
            "a document number is required when a document type is selected".to_string(),
        ));
    }
    let image_url = match req.document_image.as_deref().and_then(|v| clean(Some(v), 300)) {
        Some(path) if path.starts_with("/suite/") => Some(path),
        Some(path) => Some(validate_document_path(&path)?),
        None => None,
    };
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {e}"),
        )
    })?;
    let case_id = conn
        .transaction::<Uuid, KycUpdateError, _>(|tx| {
            let profile_id = match req.profile_id {
                Some(profile_id) => {
                    #[derive(diesel::QueryableByName)]
                    struct Row {
                        #[diesel(sql_type = diesel::sql_types::Uuid)]
                        id: Uuid,
                    }
                    diesel::sql_query(
                        "SELECT id FROM identity_profiles WHERE id = $1 AND branch_id = $2",
                    )
                    .bind::<diesel::sql_types::Uuid, _>(profile_id)
                    .bind::<diesel::sql_types::Uuid, _>(branch)
                    .get_result::<Row>(tx)
                    .optional()?
                    .ok_or_else(|| {
                        http_error(
                            StatusCode::NOT_FOUND,
                            format!("Profile {profile_id} not found"),
                        )
                    })?
                    .id
                }
                None => {
                    let name = legal_name.clone().ok_or_else(|| {
                        http_error(
                            StatusCode::BAD_REQUEST,
                            "legal_name is required to create a KYC profile",
                        )
                    })?;
                    let bot_id = active_bot(tx, branch)?;
                    let id = Uuid::new_v4();
                    diesel::sql_query(
                        "INSERT INTO identity_profiles \
                         (id, bot_id, person_id, branch_id, legal_name, tax_id, email, phone, \
                          kyc_status, created_at, updated_at) \
                         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'pending', NOW(), NOW())",
                    )
                    .bind::<diesel::sql_types::Uuid, _>(id)
                    .bind::<diesel::sql_types::Uuid, _>(bot_id)
                    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
                    .bind::<diesel::sql_types::Uuid, _>(branch)
                    .bind::<diesel::sql_types::Text, _>(&name)
                    .bind::<diesel::sql_types::Text, _>(&tax_id)
                    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(&email)
                    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(&phone)
                    .execute(tx)?;
                    id
                }
            };
            let bot_id = active_bot(tx, branch)?;
            let case_id = Uuid::new_v4();
            let status = "pending";
            let steps = append_step(&serde_json::json!([]), doc_number.as_deref());
            let total_steps = docs_total(&steps);
            diesel::sql_query(
                "INSERT INTO identity_kyc_workflows \
                 (id, bot_id, profile_id, branch_id, workflow_name, current_step, \
                  steps_completed, total_steps, status, started_at) \
                 VALUES ($1, $2, $3, $4, $5, 'document_review', $6, $7, $8, NOW())",
            )
            .bind::<diesel::sql_types::Uuid, _>(case_id)
            .bind::<diesel::sql_types::Uuid, _>(bot_id)
            .bind::<diesel::sql_types::Uuid, _>(profile_id)
            .bind::<diesel::sql_types::Uuid, _>(branch)
            .bind::<diesel::sql_types::Text, _>(&workflow_name)
            .bind::<diesel::sql_types::Jsonb, _>(steps)
            .bind::<diesel::sql_types::Integer, _>(total_steps)
            .bind::<diesel::sql_types::Text, _>(status)
            .execute(tx)?;
            if let Some(number) = doc_number.as_deref() {
                let kind = normalize_document_type(doc_type.as_deref())?;
                let doc_status = normalize_document_status(None, req.document_expiry)?;
                insert_document(
                    tx,
                    branch,
                    bot_id,
                    profile_id,
                    &kind,
                    number,
                    req.document_expiry,
                    image_url.as_deref(),
                    &doc_status,
                )?;
            }
            Ok(case_id)
        })
        .map_err(case_http)?;
    let case = verification::load_one(&mut conn, branch, case_id)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Verification {case_id} not found")))?;
    Ok(Json(case))
}

fn docs_total(steps: &serde_json::Value) -> i32 {
    let count = lifecycle::documents_from_steps(steps).len();
    i32::try_from(count.max(1)).unwrap_or(1)
}

fn insert_document(
    conn: &mut PgConnection,
    branch: Uuid,
    bot_id: Uuid,
    profile_id: Uuid,
    document_type: &str,
    document_number: &str,
    expiry: Option<NaiveDate>,
    image_url: Option<&str>,
    status: &str,
) -> Result<Uuid, KycUpdateError> {
    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO identity_documents \
         (id, bot_id, profile_id, branch_id, document_type, document_number, \
          expiry_date, front_image_url, verification_status, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Uuid, _>(profile_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(document_type)
    .bind::<diesel::sql_types::Text, _>(document_number)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(expiry)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(image_url)
    .bind::<diesel::sql_types::Text, _>(status)
    .execute(conn)?;
    Ok(id)
}

pub(crate) struct CaseScope {
    pub(crate) profile_id: Uuid,
    pub(crate) bot_id: Uuid,
    pub(crate) status: String,
    pub(crate) steps: serde_json::Value,
}

pub(crate) fn load_case_scope(
    conn: &mut PgConnection,
    branch: Uuid,
    case_id: Uuid,
) -> Result<CaseScope, KycUpdateError> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        profile_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        bot_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
        #[diesel(sql_type = diesel::sql_types::Jsonb)]
        steps_completed: serde_json::Value,
    }
    diesel::sql_query(
        "SELECT profile_id, bot_id, status, steps_completed \
         FROM identity_kyc_workflows WHERE id = $1 AND branch_id = $2 FOR UPDATE",
    )
    .bind::<diesel::sql_types::Uuid, _>(case_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<Row>(conn)
    .optional()?
    .map(|row| CaseScope {
        profile_id: row.profile_id,
        bot_id: row.bot_id,
        status: row.status,
        steps: row.steps_completed,
    })
    .ok_or_else(|| http_error(StatusCode::NOT_FOUND, format!("Verification {case_id} not found")))
}

/// `POST /api/kyc/verifications/:id/documents` — adds or refreshes one
/// document of the case and keeps the workflow's document reference list.
pub async fn add_document(
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<AddDocument>,
) -> Result<Json<Verification>, (StatusCode, String)> {
    let case_id = parse_case_id(&id).map_err(case_http)?;
    let number = clean(Some(req.document_number.as_str()), MAX_DOCUMENT).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "document_number is required".to_string(),
        )
    })?;
    let kind = normalize_document_type(req.document_type.as_deref()).map_err(case_http)?;
    let status =
        normalize_document_status(req.status.as_deref(), req.expiry_date).map_err(case_http)?;
    let image_url = match req.image_url.as_deref().and_then(|v| clean(Some(v), 300)) {
        Some(path) if path.starts_with("/suite/") => Some(path),
        Some(path) => Some(validate_document_path(&path)?),
        None => None,
    };
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {e}"),
        )
    })?;
    conn.transaction::<(), KycUpdateError, _>(|tx| {
        let scope = load_case_scope(tx, branch, case_id)?;
        if lifecycle::resolve_requested(&scope.status)
            .map(|state| state.is_terminal())
            .unwrap_or(false)
        {
            return Err(http_error(
                StatusCode::CONFLICT,
                format!("Verification {case_id} is closed"),
            ));
        }
        #[derive(diesel::QueryableByName)]
        struct DocRow {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            id: Uuid,
        }
        let existing = diesel::sql_query(
            "SELECT id FROM identity_documents \
             WHERE branch_id = $1 AND profile_id = $2 AND document_number = $3 LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Uuid, _>(scope.profile_id)
        .bind::<diesel::sql_types::Text, _>(&number)
        .get_result::<DocRow>(tx)
        .optional()?;
        if let Some(doc) = existing {
            diesel::sql_query(
                "UPDATE identity_documents SET document_type = $1, expiry_date = $2, \
                 front_image_url = COALESCE($3, front_image_url), verification_status = $4 \
                 WHERE id = $5 AND branch_id = $6 AND profile_id = $7",
            )
            .bind::<diesel::sql_types::Text, _>(&kind)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(req.expiry_date)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(image_url.as_deref())
            .bind::<diesel::sql_types::Text, _>(&status)
            .bind::<diesel::sql_types::Uuid, _>(doc.id)
            .bind::<diesel::sql_types::Uuid, _>(branch)
            .bind::<diesel::sql_types::Uuid, _>(scope.profile_id)
            .execute(tx)?;
        } else {
            insert_document(
                tx,
                branch,
                scope.bot_id,
                scope.profile_id,
                &kind,
                &number,
                req.expiry_date,
                image_url.as_deref(),
                &status,
            )?;
        }
        let steps = append_step(&scope.steps, Some(&number));
        let total_steps = docs_total(&steps);
        diesel::sql_query(
            "UPDATE identity_kyc_workflows SET steps_completed = $1, total_steps = $2 \
             WHERE id = $3 AND branch_id = $4",
        )
        .bind::<diesel::sql_types::Jsonb, _>(steps)
        .bind::<diesel::sql_types::Integer, _>(total_steps)
        .bind::<diesel::sql_types::Uuid, _>(case_id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(tx)?;
        Ok(())
    })
    .map_err(case_http)?;
    let case = verification::load_one(&mut conn, branch, case_id)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Verification {id} not found")))?;
    Ok(Json(case))
}
