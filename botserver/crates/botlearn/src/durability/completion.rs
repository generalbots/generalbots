use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::OptionalExtension;
use serde_json::{json, Value};
use uuid::Uuid;

use super::{assessments, catalog, progress, LearnError};
use crate::course::CourseService;
use crate::models::{Certification, Enrollment};
use crate::schema::{learn_certificates, learn_user_progress};
use crate::types::UserProgress;

#[derive(Queryable, Insertable)]
#[diesel(table_name = learn_certificates)]
struct CertificateRow {
    id: Uuid,
    user_id: Uuid,
    course_id: Uuid,
    issued_at: DateTime<Utc>,
    score: i32,
    certificate_url: Option<String>,
    verification_code: String,
    expires_at: Option<DateTime<Utc>>,
}

fn to_certification(row: CertificateRow) -> Certification {
    Certification {
        id: row.id,
        user_id: row.user_id,
        course_id: row.course_id,
        issued_at: row.issued_at,
        valid_until: row.expires_at,
        credential_url: row.certificate_url,
        verification_code: row.verification_code,
    }
}

pub fn complete(
    conn: &mut diesel::PgConnection,
    enrollment_id: Uuid,
    user_id: Uuid,
    scope: Option<Uuid>,
) -> Result<(Enrollment, Certification), LearnError> {
    conn.transaction::<(Enrollment, Certification), LearnError, _>(|tx| {
        let enrollment_row: UserProgress = learn_user_progress::table
            .filter(learn_user_progress::id.eq(enrollment_id))
            .filter(learn_user_progress::lesson_id.is_null())
            .for_update()
            .first(tx)
            .optional()?
            .ok_or_else(|| {
                LearnError::NotFound(format!("Enrollment {enrollment_id} not found"))
            })?;
        if enrollment_row.user_id != user_id {
            return Err(LearnError::NotFound(format!(
                "Enrollment {enrollment_id} not found"
            )));
        }
        assessments::accessible(tx, user_id, scope, enrollment_row.course_id)?;
        let lessons = catalog::lessons_for_course(tx, enrollment_row.course_id)?;
        if lessons.is_empty() {
            return Err(LearnError::BadRequest(
                "This course has no lessons yet".to_string(),
            ));
        }
        let detail = progress::compute_progress(tx, user_id, enrollment_row.course_id, &lessons)?;
        let completed_count = detail.lessons_completed;
        if completed_count < lessons.len() {
            return Err(LearnError::BadRequest(
                "Complete every lesson before finishing this course".to_string(),
            ));
        }

        let score = assessments::passing_score(tx, user_id, enrollment_row.course_id)?
            .ok_or_else(|| LearnError::Conflict("Pass all course quizzes before certification".into()))?;
        let now = Utc::now();
        let existing: Option<CertificateRow> = learn_certificates::table
            .filter(learn_certificates::user_id.eq(user_id))
            .filter(learn_certificates::course_id.eq(enrollment_row.course_id))
            .order(learn_certificates::issued_at.desc())
            .first(tx)
            .optional()?;
        let certificate_row = match existing {
            Some(row) => row,
            None => {
                let mut template = Enrollment {
                    id: enrollment_row.id,
                    user_id,
                    course_id: enrollment_row.course_id,
                    progress_percent: 100.0,
                    started_at: enrollment_row.started_at,
                    completed_at: enrollment_row.completed_at,
                    certificate_id: None,
                };
                let generated = CourseService::complete_course(&mut template)
                    .map_err(LearnError::BadRequest)?;
                let row = CertificateRow {
                    id: generated.id,
                    user_id,
                    course_id: enrollment_row.course_id,
                    issued_at: generated.issued_at,
                    score,
                    certificate_url: generated.credential_url,
                    verification_code: generated.verification_code,
                    expires_at: generated.valid_until,
                };
                diesel::insert_into(learn_certificates::table)
                    .values(&row)
                    .on_conflict_do_nothing()
                    .execute(tx)?;
                let inserted = learn_certificates::table
                    .filter(learn_certificates::user_id.eq(user_id))
                    .filter(learn_certificates::course_id.eq(enrollment_row.course_id))
                    .order(learn_certificates::issued_at.desc())
                    .first::<CertificateRow>(tx)
                    .optional()?;
                match inserted {
                    Some(found) => found,
                    None => return Err(LearnError::Unavailable("Certificate was not saved".into())),
                }
            }
        };
        let completed_at = enrollment_row.completed_at.or(Some(now));
        diesel::update(
            learn_user_progress::table.filter(learn_user_progress::id.eq(enrollment_id)),
        )
        .set((
            learn_user_progress::status.eq("completed"),
            learn_user_progress::completed_at.eq(completed_at),
            learn_user_progress::last_accessed_at.eq(now),
        ))
        .execute(tx)?;
        let enrollment = progress::enrollment_for(tx, user_id, enrollment_row.course_id, &lessons)?
            .ok_or_else(|| {
                LearnError::NotFound(format!("Enrollment {enrollment_id} not found"))
            })?;
        Ok((enrollment, to_certification(certificate_row)))
    })
}

pub fn list_certifications(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    workspace: Option<Uuid>,
) -> Result<Vec<Value>, LearnError> {
    #[derive(diesel::QueryableByName)]
    struct CertListRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        course_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        course_title: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        issued_at: DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        score: i32,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        certificate_url: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Text)]
        verification_code: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
        expires_at: Option<DateTime<Utc>>,
    }
    let rows: Vec<CertListRow> = diesel::sql_query(
        "SELECT cert.id, cert.course_id, course.title AS course_title, \
                cert.issued_at, cert.score, cert.certificate_url, \
                cert.verification_code, cert.expires_at \
         FROM learn_certificates cert \
         JOIN learn_courses course ON course.id = cert.course_id \
         WHERE cert.user_id = $1 AND (course.is_published OR course.created_by = $1) \
           AND (course.organization_id IS NULL OR course.organization_id = $2) \
         ORDER BY cert.issued_at DESC",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(workspace)
    .load(conn)?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let expired = match row.expires_at {
                Some(expires) => expires <= Utc::now(),
                None => false,
            };
            json!({
                "id": row.id,
                "course_id": row.course_id,
                "name": row.course_title,
                "description": Value::Null,
                "requirements": [],
                "earned": true,
                "is_valid": !expired,
                "earned_date": row.issued_at.format("%Y-%m-%d").to_string(),
                "issued_at": row.issued_at,
                "score": row.score,
                "certificate_url": row.certificate_url,
                "verification_code": row.verification_code,
                "expires_at": row.expires_at,
            })
        })
        .collect())
}

pub(crate) fn verify(
    conn: &mut PgConnection,
    user: Uuid,
    scope: Option<Uuid>,
    code: &str,
    username: &str,
) -> Result<crate::types::CertificateVerification, LearnError> {
    use crate::types::{CertificateResponse, CertificateVerification};
    let row = learn_certificates::table
        .filter(learn_certificates::verification_code.eq(code))
        .filter(learn_certificates::user_id.eq(user))
        .first::<CertificateRow>(conn)
        .optional()?;
    if let Some(cert) = row {
        if let Some(course) = catalog::load_accessible_course(conn, cert.course_id, user, scope)? {
            let is_valid = cert.expires_at.is_none_or(|end| end > Utc::now());
            return Ok(CertificateVerification {
                is_valid,
                certificate: Some(CertificateResponse {
                    id: cert.id,
                    user_id: user,
                    user_name: username.to_owned(),
                    course_id: course.id,
                    course_title: course.title,
                    issued_at: cert.issued_at,
                    score: cert.score,
                    verification_code: cert.verification_code,
                    certificate_url: cert.certificate_url,
                    is_valid,
                    expires_at: cert.expires_at,
                }),
                message: if is_valid { "Certificate verified" } else { "Certificate expired" }.into(),
            });
        }
    }
    Ok(CertificateVerification {
        is_valid: false,
        certificate: None,
        message: "Certificate not found".into(),
    })
}
