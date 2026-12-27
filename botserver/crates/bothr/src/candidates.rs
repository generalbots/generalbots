//! Candidate queues reconcile People profiles with XRM contacts in the signed
//! workspace. A review records a decision without modifying either source.
use axum::{
    extract::{Json, Path},
    http::{HeaderMap, StatusCode},
};
use botcore::shared::tenant;
use diesel::{
    sql_types::{Jsonb, Nullable, Text, Uuid as SqlUuid},
    PgConnection, RunQueryDsl,
};
#[cfg(test)]
use axum::extract::Query;
#[cfg(test)]
use diesel::sql_types::{BigInt, Bool};
#[cfg(test)]
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{db, handlers::resolve_branch, storage::ensure_schema_sync};

type Response = Result<Json<Value>, (StatusCode, String)>;

async fn with_db(work: impl FnOnce(&mut PgConnection) -> Response + Send + 'static) -> Response {
    tokio::task::spawn_blocking(move || {
        ensure_schema_sync()?;
        let mut conn = db::pool()?
            .get()
            .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "HR unavailable".to_owned()))?;
        work(&mut conn)
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "HR unavailable".to_owned()))?
}

// Only the review endpoint is mounted today. Keep the queue contract in the router test.
#[cfg(test)]
#[derive(Deserialize)]
pub(crate) struct Filter {
    review: Option<bool>,
    q: Option<String>,
    offset: Option<i64>,
    #[serde(default)]
    with_reviews: bool,
}

#[cfg(test)]
#[derive(diesel::QueryableByName)]
struct Entry {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    title: String,
    #[diesel(sql_type = Text)]
    kind: String,
    #[diesel(sql_type = Nullable<Jsonb>)]
    review: Option<Value>,
    #[diesel(sql_type = BigInt)]
    total: i64,
}

/// Existing review clients use a bare GET. The queue always supplies its
/// review flag, search or offset. Only the review panel needs decision data.
#[cfg(test)]
pub(crate) async fn list_candidates(headers: HeaderMap, Query(query): Query<Filter>) -> Response {
    if query.review.is_none() && query.q.is_none() && query.offset.is_none() && !query.with_reviews {
        return list_candidate_reviews(headers).await;
    }
    let branch = resolve_branch(&headers);
    let review = query.review.unwrap_or(false);
    let offset = query.offset.unwrap_or(0).clamp(0, 1_000_000);
    let term: String = query.q.unwrap_or_default().trim().chars().take(120).collect();
    with_db(move |conn| {
        // Classify and deduplicate before paginating. Neither contact details
        // nor private metadata from the two source tables leave the database.
        let rows = diesel::sql_query(
            "WITH profiles AS (
                SELECT id, 'person' AS kind, first_name, last_name, email, job_title,
                    custom_fields AS fields, custom_fields->>'source' AS source,
                    hire_date IS NULL AND user_id IS NULL AS can_import
                FROM people WHERE branch_id = $1 AND is_active
                UNION ALL
                SELECT id, 'contact', first_name, last_name, email, job_title,
                    custom_fields, source, true
                FROM xrm_contacts WHERE branch_id = $1
             ), classified AS (
                SELECT p.id, p.kind, btrim(concat_ws(' ', p.first_name, p.last_name)) AS name,
                    coalesce(p.job_title, '') AS title,
                    coalesce(nullif(lower(btrim(p.email)), ''), p.id::text) AS identity_key,
                    (lower(btrim(coalesce(p.fields->>'kind',''))) IN ('candidate','applicant')
                     OR lower(btrim(coalesce(p.fields->>'status',''))) IN
                       ('applied','applicant','candidate','screening','interview')
                     OR btrim(coalesce(p.fields->>'application_id','')) <> ''
                     OR coalesce(r.disposition = 'advance', false)) AS applicant,
                    (p.can_import AND (p.fields ? 'legacy_id' OR p.fields ? 'legacy_uuid'
                     OR lower(btrim(coalesce(p.source,''))) IN ('legacy-xrm','legacy_xrm','xrm')))
                        AS unverified,
                    r.reviewed_at
                FROM profiles p
                LEFT JOIN hr_candidate_reviews r ON r.branch_id = $1 AND r.contact_id = p.id
                WHERE NOT EXISTS (
                    SELECT 1 FROM hr_employees e WHERE e.branch_id = $1
                      AND (e.id = p.id OR (nullif(btrim(p.email),'') IS NOT NULL
                           AND lower(btrim(e.email)) = lower(btrim(p.email)))))
             ), unique_profiles AS (
                SELECT DISTINCT ON (identity_key) id, name, title, kind, applicant
                FROM classified
                WHERE (name <> '' OR reviewed_at IS NOT NULL)
                  AND (applicant OR unverified OR reviewed_at IS NOT NULL)
                ORDER BY identity_key, applicant DESC, reviewed_at DESC NULLS LAST, id, kind
             )
             SELECT p.id, p.kind, p.name, p.title, count(*) OVER () AS total,
                CASE WHEN $5 AND r.id IS NOT NULL THEN jsonb_build_object(
                    'disposition', r.disposition, 'reason', r.reason,
                    'vacancy_id', r.vacancy_id, 'vacancy_position', v.position,
                    'actor_email', r.actor_email, 'reviewed_at', r.reviewed_at
                ) END AS review
             FROM unique_profiles p
             LEFT JOIN hr_candidate_reviews r ON r.branch_id = $1 AND r.contact_id = p.id
             LEFT JOIN hr_recruitment v ON v.branch_id = r.branch_id AND v.id = r.vacancy_id
             WHERE p.applicant <> $2 AND strpos(lower(p.name || ' ' || p.title), lower($3)) > 0
             ORDER BY lower(p.name), p.id LIMIT 25 OFFSET $4",
        )
        .bind::<SqlUuid, _>(branch)
        .bind::<Bool, _>(review)
        .bind::<Text, _>(term)
        .bind::<BigInt, _>(offset)
        .bind::<Bool, _>(query.with_reviews)
        .load::<Entry>(conn)
        .map_err(db::map_diesel_err)?;
        let total = rows.first().map_or(0, |row| row.total);
        let items: Vec<_> = rows.into_iter().map(|row| {
            let mut item = json!({
                "id": row.id, "name": row.name, "title": row.title, "type": row.kind
            });
            if let Some(decision) = row.review {
                item["review"] = decision;
            }
            item
        }).collect();
        Ok(Json(json!({ "items": items, "total": total })))
    }).await
}

/// A reason longer than this is a paste, not a review note.
const MAX_REASON_CHARS: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Disposition {
    Advance,
    Hold,
    Reject,
    Unrelated,
    Link,
    RequestInfo,
}

impl Disposition {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "advance" => Some(Self::Advance),
            "hold" => Some(Self::Hold),
            "reject" => Some(Self::Reject),
            "unrelated" => Some(Self::Unrelated),
            "link" => Some(Self::Link),
            "request_info" | "request-info" => Some(Self::RequestInfo),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Advance => "advance",
            Self::Hold => "hold",
            Self::Reject => "reject",
            Self::Unrelated => "unrelated",
            Self::Link => "link",
            Self::RequestInfo => "request_info",
        }
    }

    fn requires_vacancy(self) -> bool {
        matches!(self, Self::Advance)
    }
}

/// A disposition always carries the reviewer's reason; an empty note is not a
/// decision. Returns the trimmed text or a user-facing message.
fn clean_reason(raw: Option<&str>) -> Result<String, &'static str> {
    let text = raw.unwrap_or("").trim();
    if text.is_empty() {
        return Err("A reason is required for this disposition.");
    }
    if text.chars().count() > MAX_REASON_CHARS {
        return Err("The reason is too long.");
    }
    Ok(text.to_string())
}

#[derive(diesel::QueryableByName)]
struct Review {
    #[diesel(sql_type = Jsonb)]
    item: Value,
}

/// POST /api/hr/candidates/:contact_id accepts both People referrals and
/// decisions made in HR. Tenant checks are part of the write itself.
pub async fn review_candidate(
    headers: HeaderMap,
    Path(contact_id): Path<Uuid>,
    Json(item): Json<Value>,
) -> Response {
    let branch = resolve_branch(&headers);
    let actor = tenant::email_from_claims(&headers)
        .filter(|email| !email.trim().is_empty())
        .or_else(|| tenant::user_id_from_claims(&headers))
        .ok_or_else(|| (StatusCode::FORBIDDEN, "Reviewer required".to_owned()))?;
    let disposition = item
        .get("disposition")
        .and_then(|v| v.as_str())
        .and_then(Disposition::parse)
        .ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                "Disposition must be advance, hold, request_info, link, reject or unrelated."
                    .to_string(),
            )
        })?;
    let reason = clean_reason(item.get("reason").and_then(|v| v.as_str()))
        .map_err(|message| (StatusCode::UNPROCESSABLE_ENTITY, message.to_string()))?;
    let vacancy = match item
        .get("vacancy_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(raw) => Some(
            Uuid::parse_str(raw)
                .map_err(|_| (StatusCode::BAD_REQUEST, "Invalid vacancy id.".to_string()))?,
        ),
        None => None,
    };
    if disposition.requires_vacancy() && vacancy.is_none() {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Advancing a candidate requires a vacancy.".to_string(),
        ));
    }

    with_db(move |conn| {
        let result = diesel::sql_query(
            "INSERT INTO hr_candidate_reviews
                (id, contact_id, branch_id, disposition, reason, vacancy_id, actor_email, reviewed_at)
             SELECT $1, $2, $3, $4, $5, $6, $7, NOW()
             WHERE EXISTS (
                SELECT 1 FROM (
                    SELECT id, email FROM people WHERE id = $2 AND branch_id = $3 AND is_active
                    UNION ALL
                    SELECT id, email FROM xrm_contacts WHERE id = $2 AND branch_id = $3
                ) p WHERE NOT EXISTS (
                    SELECT 1 FROM hr_employees e WHERE e.branch_id = $3
                      AND (e.id = p.id OR (nullif(btrim(p.email),'') IS NOT NULL
                           AND lower(btrim(e.email)) = lower(btrim(p.email)))))
             )
             AND ($6 IS NULL OR EXISTS (
                SELECT 1 FROM hr_recruitment WHERE id = $6 AND branch_id = $3
             ))
             ON CONFLICT (branch_id, contact_id) DO UPDATE SET
                disposition = EXCLUDED.disposition, reason = EXCLUDED.reason,
                vacancy_id = COALESCE(EXCLUDED.vacancy_id, hr_candidate_reviews.vacancy_id),
                actor_email = EXCLUDED.actor_email, reviewed_at = EXCLUDED.reviewed_at
             RETURNING jsonb_build_object(
                'id', id, 'contact_id', contact_id, 'disposition', disposition,
                'reason', reason, 'vacancy_id', vacancy_id, 'actor_email', actor_email,
                'reviewed_at', reviewed_at) AS item",
        )
        .bind::<SqlUuid, _>(Uuid::new_v4())
        .bind::<SqlUuid, _>(contact_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<Text, _>(disposition.as_str())
        .bind::<Text, _>(reason)
        .bind::<Nullable<SqlUuid>, _>(vacancy)
        .bind::<Text, _>(actor)
        .get_result::<Review>(conn)
        .map_err(db::map_diesel_err)?;
        if disposition == Disposition::Advance {
            if let Some(vacancy_id) = vacancy {
                // Advancing to a vacancy starts the stored application pipeline
                // at screening; the People/XRM contact row stays untouched.
                diesel::sql_query(
                    "INSERT INTO hr_job_applications
                        (id, vacancy_id, branch_id, full_name, email, status, created_at, updated_at)
                     SELECT $1, $3, $4,
                            btrim(concat_ws(' ', p.first_name, p.last_name)), p.email,
                            'screening', NOW(), NOW()
                     FROM (
                         SELECT first_name, last_name, email FROM people
                          WHERE id = $2 AND branch_id = $4 AND is_active
                         UNION ALL
                         SELECT first_name, last_name, email FROM xrm_contacts
                          WHERE id = $2 AND branch_id = $4
                     ) p
                     WHERE btrim(coalesce(p.email, '')) <> ''
                     ON CONFLICT DO NOTHING",
                )
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(contact_id)
                .bind::<SqlUuid, _>(vacancy_id)
                .bind::<SqlUuid, _>(branch)
                .execute(conn)
                .map_err(db::map_diesel_err)?;
                diesel::sql_query(
                    "UPDATE hr_job_applications a
                        SET status = 'screening', updated_at = NOW()
                      FROM (
                         SELECT email FROM people
                          WHERE id = $1 AND branch_id = $3 AND is_active
                         UNION ALL
                         SELECT email FROM xrm_contacts
                          WHERE id = $1 AND branch_id = $3
                      ) p
                      WHERE a.vacancy_id = $2 AND a.branch_id = $3
                        AND btrim(coalesce(p.email, '')) <> ''
                        AND lower(a.email) = lower(p.email)
                        AND lower(a.status) IN ('received', 'applied')",
                )
                .bind::<SqlUuid, _>(contact_id)
                .bind::<SqlUuid, _>(vacancy_id)
                .bind::<SqlUuid, _>(branch)
                .execute(conn)
                .map_err(db::map_diesel_err)?;
            }
        }
        Ok(Json(json!({ "item": result.item })))
    }).await
}

/// GET /api/hr/candidates/reviews lists decisions in the current workspace.
pub async fn list_candidate_reviews(headers: HeaderMap) -> Response {
    let branch = resolve_branch(&headers);
    with_db(move |conn| {
        let rows = diesel::sql_query(
            "SELECT jsonb_build_object(
                'id', r.id, 'contact_id', r.contact_id, 'disposition', r.disposition,
                'reason', r.reason, 'vacancy_id', r.vacancy_id, 'vacancy_position', v.position,
                'actor_email', r.actor_email, 'reviewed_at', r.reviewed_at
             ) AS item
             FROM hr_candidate_reviews r
             LEFT JOIN hr_recruitment v
                    ON v.id = r.vacancy_id AND v.branch_id = r.branch_id
             WHERE r.branch_id = $1
             ORDER BY r.reviewed_at DESC LIMIT 500",
        )
        .bind::<SqlUuid, _>(branch)
        .load::<Review>(conn)
        .map_err(db::map_diesel_err)?;
        let items: Vec<_> = rows.into_iter().map(|row| row.item).collect();
        Ok(Json(json!({ "items": items })))
    }).await
}

#[cfg(test)]
mod candidate_review_tests {
    use super::*;

    #[test]
    fn candidate_queue_accepts_hr_access_middleware() {
        let router = axum::Router::<()>::new()
            .route("/api/hr/candidates", axum::routing::get(list_candidates))
            .route_layer(axum::middleware::from_fn(crate::access::require_hr_access));
        assert!(router.has_routes());
    }

    #[test]
    fn dispositions_accept_case_and_whitespace() {
        assert_eq!(Disposition::parse(" Advance "), Some(Disposition::Advance));
        assert_eq!(Disposition::parse("HOLD"), Some(Disposition::Hold));
        assert_eq!(Disposition::parse("reject"), Some(Disposition::Reject));
        assert_eq!(
            Disposition::parse("unrelated"),
            Some(Disposition::Unrelated)
        );
        assert_eq!(Disposition::parse("link"), Some(Disposition::Link));
        assert_eq!(
            Disposition::parse("request_info"),
            Some(Disposition::RequestInfo)
        );
    }

    #[test]
    fn an_unknown_disposition_is_refused() {
        assert_eq!(Disposition::parse(""), None);
        assert_eq!(Disposition::parse("maybe"), None);
        assert_eq!(Disposition::parse("advance; drop table"), None);
    }

    #[test]
    fn only_advance_requires_a_vacancy() {
        assert!(Disposition::Advance.requires_vacancy());
        assert!(!Disposition::Hold.requires_vacancy());
        assert!(!Disposition::Reject.requires_vacancy());
        assert!(!Disposition::Unrelated.requires_vacancy());
    }

    #[test]
    fn a_review_needs_a_reason() {
        assert!(clean_reason(None).is_err());
        assert!(clean_reason(Some("   ")).is_err());
        assert_eq!(
            clean_reason(Some("  Strong fit ")),
            Ok("Strong fit".to_string())
        );
        let long = "x".repeat(MAX_REASON_CHARS + 1);
        assert!(clean_reason(Some(&long)).is_err());
    }
}
