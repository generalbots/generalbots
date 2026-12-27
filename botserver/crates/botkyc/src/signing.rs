//! Reviewed signature capture and the signed-document hash record.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use diesel::prelude::*;
use diesel::{OptionalExtension, RunQueryDsl};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::commit::{http_error, KycUpdateError};
use crate::db;
use crate::handlers::resolve_branch;
use crate::signatures::{clean, internal, load_one, parse_id, Signature};
use crate::storage::ensure_schema_sync;

const MAX_SIGNATURE: usize = 2_000_000;

#[derive(Debug, Deserialize, Serialize)]
pub struct SignRequest {
    #[serde(default)]
    pub signature: String,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub document_revision: Option<String>,
    #[serde(default)]
    pub reviewed: bool,
}

pub(crate) fn stable_hash(input: &str) -> String {
    fn pass(bytes: &[u8], seed: u64) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64 ^ seed;
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }
    format!(
        "{:016x}{:016x}",
        pass(input.as_bytes(), 0),
        pass(input.as_bytes(), 0x9e37_79b9_7f4a_7c15)
    )
}

/// `POST /api/kyc/signatures/:id/sign` — records an explicitly reviewed
/// signature and the signed-document hash.
pub async fn sign_document(
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Option<Json<SignRequest>>,
) -> Result<Json<Signature>, (StatusCode, String)> {
    let parsed = parse_id(&id)?;
    let request = body.map(|Json(body)| body).unwrap_or(SignRequest {
        signature: String::new(),
        method: None,
        document_revision: None,
        reviewed: false,
    });
    if !request.reviewed {
        return Err((
            StatusCode::BAD_REQUEST,
            "confirm the document review before signing".to_string(),
        ));
    }
    let signature_data = request.signature.trim();
    if signature_data.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "signature data is required".to_string(),
        ));
    }
    if signature_data.chars().count() > MAX_SIGNATURE {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "signature data is too large".to_string(),
        ));
    }
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(internal)?;
    conn.transaction::<(), KycUpdateError, _>(|tx| {
        #[derive(diesel::QueryableByName)]
        struct LockRow {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            document_id: Uuid,
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            bot_id: Uuid,
            #[diesel(sql_type = diesel::sql_types::Text)]
            status: String,
        }
        let locked = diesel::sql_query(
            "SELECT document_id, bot_id, COALESCE(status, 'pending') AS status \
             FROM identity_signatures WHERE id = $1 AND branch_id = $2 FOR UPDATE",
        )
        .bind::<diesel::sql_types::Uuid, _>(parsed)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<LockRow>(tx)
        .optional()?
        .ok_or_else(|| http_error(StatusCode::NOT_FOUND, format!("Signature {id} not found")))?;
        if locked.status == "signed" {
            return Ok(());
        }
        if locked.status == "declined" {
            return Err(http_error(
                StatusCode::CONFLICT,
                format!("Signature {id} was declined"),
            ));
        }
        #[derive(diesel::QueryableByName)]
        struct DocNameRow {
            #[diesel(sql_type = diesel::sql_types::Text)]
            document_name: String,
        }
        let document_name = diesel::sql_query(
            "SELECT document_number AS document_name FROM identity_documents \
             WHERE id = $1 AND branch_id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(locked.document_id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<DocNameRow>(tx)
        .optional()?
        .map(|row| row.document_name)
        .unwrap_or_else(|| "Document".to_string());
        diesel::sql_query(
            "UPDATE identity_signatures SET signature_data = $1, status = 'signed', \
             signed_at = NOW() WHERE id = $2 AND branch_id = $3",
        )
        .bind::<diesel::sql_types::Text, _>(signature_data)
        .bind::<diesel::sql_types::Uuid, _>(parsed)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(tx)?;
        let method = clean(request.method.as_deref().unwrap_or("draw"), 15)
            .unwrap_or_else(|| "draw".to_string());
        let hash_source = format!(
            "{}|{}|{}|{}",
            locked.document_id,
            document_name,
            request.document_revision.as_deref().unwrap_or(""),
            signature_data
        );
        diesel::sql_query(
            "INSERT INTO identity_signed_documents \
             (id, bot_id, signature_id, branch_id, document_hash, document_name, \
              signature_algorithm, signed_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())",
        )
        .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
        .bind::<diesel::sql_types::Uuid, _>(locked.bot_id)
        .bind::<diesel::sql_types::Uuid, _>(parsed)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Text, _>(stable_hash(&hash_source))
        .bind::<diesel::sql_types::Text, _>(&document_name)
        .bind::<diesel::sql_types::Text, _>(format!("canvas-v1:{method}"))
        .execute(tx)?;
        diesel::sql_query(
            "UPDATE identity_documents SET verification_status = 'verified' \
             WHERE id = $1 AND branch_id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(locked.document_id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(tx)?;
        Ok(())
    })
    .map_err(KycUpdateError::into_http)?;
    let signature = load_one(&mut conn, branch, parsed)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Signature {id} not found")))?;
    Ok(Json(signature))
}

#[cfg(test)]
mod tests {
    use super::stable_hash;

    #[test]
    fn hash_is_stable_and_bounded() {
        let first = stable_hash("doc|name|rev|ink");
        let second = stable_hash("doc|name|rev|ink");
        assert_eq!(first, second);
        assert_eq!(first.len(), 32);
        assert_ne!(first, stable_hash("doc|name|rev|other"));
    }
}
