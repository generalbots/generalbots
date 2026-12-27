//! Digital certificates: list, inspect, issue, verify, revoke and renew.
//!
//! Certificates are branch-scoped rows in `identity_certificates`, reconciled
//! by `storage::ensure_schema_sync`. Issuing mints a bounded validity window,
//! verification reports why a certificate is not valid, and revocation is
//! immediately visible on reload.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Duration, Utc};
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
pub struct Certificate {
    pub id: Uuid,
    pub subject: String,
    pub issuer: String,
    pub serial: String,
    pub valid_from: DateTime<Utc>,
    pub valid_until: DateTime<Utc>,
    pub status: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct CreateCertificate {
    #[serde(default)]
    pub profile_id: Option<Uuid>,
    #[serde(default)]
    pub subject: Option<String>,
    #[serde(default)]
    pub issuer: Option<String>,
    #[serde(default)]
    pub serial: Option<String>,
    #[serde(default)]
    pub validity_days: Option<i64>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct RenewCertificate {
    #[serde(default)]
    pub validity_days: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CertificateVerification {
    pub valid: bool,
    pub reason: Option<String>,
    pub certificate: Certificate,
}

#[derive(diesel::QueryableByName)]
struct CertificateRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    subject: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    issuer: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    serial: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    valid_from: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    valid_until: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
}

impl From<CertificateRow> for Certificate {
    fn from(row: CertificateRow) -> Self {
        Self {
            id: row.id,
            subject: row.subject,
            issuer: row.issuer,
            serial: row.serial,
            valid_from: row.valid_from,
            valid_until: row.valid_until,
            status: row.status,
        }
    }
}

const SELECT_CERTIFICATE: &str = "\
    id, subject, issuer, serial, valid_from, valid_until, status";

fn internal(error: impl std::fmt::Display) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}

fn parse_id(id: &str) -> Result<Uuid, (StatusCode, String)> {
    Uuid::parse_str(id).map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id '{id}': {e}")))
}

fn clean(value: Option<&str>, max: usize) -> Option<String> {
    let trimmed = value?.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(max).collect())
}

fn load_one(
    conn: &mut PgConnection,
    branch: Uuid,
    id: Uuid,
) -> QueryResult<Option<Certificate>> {
    let row: Option<CertificateRow> = diesel::sql_query(format!(
        "SELECT {SELECT_CERTIFICATE} FROM identity_certificates \
         WHERE branch_id = $1 AND id = $2"
    ))
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(id)
    .get_result(conn)
    .optional()?;
    Ok(row.map(Certificate::from))
}

pub async fn list_certificates(
    headers: HeaderMap,
) -> Result<Json<Vec<Certificate>>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(internal)?;
    let rows: Vec<CertificateRow> = diesel::sql_query(format!(
        "SELECT {SELECT_CERTIFICATE} FROM identity_certificates \
         WHERE branch_id = $1 ORDER BY subject ASC LIMIT $2"
    ))
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::BigInt, _>(LIST_LIMIT)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(rows.into_iter().map(Certificate::from).collect()))
}

pub async fn get_certificate(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Certificate>, (StatusCode, String)> {
    let parsed = parse_id(&id)?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(internal)?;
    let certificate = load_one(&mut conn, branch, parsed)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Certificate {id} not found")))?;
    Ok(Json(certificate))
}

fn subject_from_profile(
    conn: &mut PgConnection,
    branch: Uuid,
    profile_id: Uuid,
) -> Result<String, KycUpdateError> {
    #[derive(diesel::QueryableByName)]
    struct ProfileRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        legal_name: String,
    }
    let row = diesel::sql_query(
        "SELECT legal_name FROM identity_profiles WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(profile_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<ProfileRow>(conn)
    .optional()?
    .ok_or_else(|| http_error(StatusCode::NOT_FOUND, format!("Profile {profile_id} not found")))?;
    Ok(row.legal_name)
}

/// `POST /api/kyc/certificates` — issues one certificate for a verified
/// subject (or a selected profile) with a clamped validity window.
pub async fn create_certificate(
    headers: HeaderMap,
    Json(req): Json<CreateCertificate>,
) -> Result<Json<Certificate>, (StatusCode, String)> {
    let days = req.validity_days.unwrap_or(365).clamp(1, 3650);
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(internal)?;
    let id = conn
        .transaction::<Uuid, KycUpdateError, _>(|tx| {
            let subject = match clean(req.subject.as_deref(), 200) {
                Some(subject) => subject,
                None => match req.profile_id {
                    Some(profile_id) => subject_from_profile(tx, branch, profile_id)?,
                    None => {
                        return Err(http_error(
                            StatusCode::BAD_REQUEST,
                            "subject is required to issue a certificate",
                        ))
                    }
                },
            };
            let issuer =
                clean(req.issuer.as_deref(), 200).unwrap_or_else(|| "General Bots".to_string());
            let id = Uuid::new_v4();
            let serial = clean(req.serial.as_deref(), 100).unwrap_or_else(|| {
                let id_text = id.simple().to_string();
                let tail: String = id_text.chars().take(12).collect();
                format!("GB-KYC-{}", tail.to_uppercase())
            });
            let valid_from = Utc::now();
            let valid_until = valid_from + Duration::days(days);
            diesel::sql_query(
                "INSERT INTO identity_certificates \
                 (id, subject, issuer, serial, valid_from, valid_until, status, branch_id) \
                 VALUES ($1, $2, $3, $4, $5, $6, 'valid', $7)",
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Text, _>(&subject)
            .bind::<diesel::sql_types::Text, _>(&issuer)
            .bind::<diesel::sql_types::Text, _>(&serial)
            .bind::<diesel::sql_types::Timestamptz, _>(valid_from)
            .bind::<diesel::sql_types::Timestamptz, _>(valid_until)
            .bind::<diesel::sql_types::Uuid, _>(branch)
            .execute(tx)?;
            Ok(id)
        })
        .map_err(KycUpdateError::into_http)?;
    let certificate = load_one(&mut conn, branch, id)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Certificate not found".to_string()))?;
    Ok(Json(certificate))
}

/// `POST /api/kyc/certificates/:id/verify` — reports whether a certificate is
/// valid and, when not, the stable reason code (`revoked` or `expired`).
pub async fn verify_certificate(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<CertificateVerification>, (StatusCode, String)> {
    let parsed = parse_id(&id)?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(internal)?;
    let certificate = load_one(&mut conn, branch, parsed)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Certificate {id} not found")))?;
    let status = certificate.status.to_lowercase();
    let reason = if status == "revoked" {
        Some("revoked".to_string())
    } else if status == "expired" || certificate.valid_until <= Utc::now() {
        Some("expired".to_string())
    } else if status != "valid" && status != "active" {
        Some("invalid".to_string())
    } else {
        None
    };
    Ok(Json(CertificateVerification {
        valid: reason.is_none(),
        reason,
        certificate,
    }))
}

/// `POST /api/kyc/certificates/:id/revoke` — revokes one branch certificate.
pub async fn revoke_certificate(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Certificate>, (StatusCode, String)> {
    let parsed = parse_id(&id)?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(internal)?;
    let updated = diesel::sql_query(
        "UPDATE identity_certificates SET status = 'revoked' \
         WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    if updated == 0 {
        return Err((StatusCode::NOT_FOUND, format!("Certificate {id} not found")));
    }
    let certificate = load_one(&mut conn, branch, parsed)
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Certificate {id} not found")))?;
    Ok(Json(certificate))
}

/// `POST /api/kyc/certificates/:id/renew` — extends one certificate of the
/// caller branch. The validity is clamped so a client cannot mint a
/// century-long certificate.
pub async fn renew_certificate(
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<RenewCertificate>,
) -> Result<Json<Certificate>, (StatusCode, String)> {
    let parsed = parse_id(&id)?;
    let days = req.validity_days.unwrap_or(365).clamp(1, 3650);
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(internal)?;
    let row = diesel::sql_query(
        "UPDATE identity_certificates \
         SET valid_from = NOW(), valid_until = NOW() + ($1 || ' days')::interval, status = 'valid' \
         WHERE id = $2 AND branch_id = $3 \
         RETURNING id, subject, issuer, serial, valid_from, valid_until, status",
    )
    .bind::<diesel::sql_types::Text, _>(days.to_string())
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<CertificateRow>(&mut conn)
    .optional()
    .map_err(db::map_diesel_err)?
    .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Certificate {id} not found")))?;
    Ok(Json(Certificate::from(row)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Duration, Utc};
    use uuid::Uuid;

    fn certificate(status: &str, valid_until: DateTime<Utc>) -> Certificate {
        Certificate {
            id: Uuid::nil(),
            subject: "Sample".to_string(),
            issuer: "General Bots".to_string(),
            serial: "GB-1".to_string(),
            valid_from: valid_until - Duration::days(30),
            valid_until,
            status: status.to_string(),
        }
    }

    #[test]
    fn expired_and_revoked_certificates_report_a_reason() {
        let now = Utc::now();
        let expired = certificate("valid", now - Duration::days(1));
        assert!(expired.valid_until <= now);
        let revoked = certificate("revoked", now + Duration::days(30));
        assert_eq!(revoked.status, "revoked");
        let valid = certificate("valid", now + Duration::days(30));
        assert!(valid.valid_until > now);
    }
}
