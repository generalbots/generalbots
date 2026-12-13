//! #3444 — candidate review queue with an explicit disposition.
//!
//! Reviewing an imported contact never rewrites the contact itself: the review
//! lives in its own row (`hr_candidate_reviews`), one per contact per branch, so
//! a legacy import cannot be silently reclassified just by being opened. A row
//! records the disposition, the reason, the optional vacancy link and the
//! actor/time. Advancing requires a vacancy, and the unique key stops the same
//! contact from being queued twice.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use diesel::RunQueryDsl;
use uuid::Uuid;

use crate::db;
use crate::handlers::resolve_branch;
use crate::storage::ensure_schema_sync;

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
struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

/// `POST /api/hr/candidates/:contact_id` — record one explicit review.
///
/// The same contact can be reviewed again (a hold later advanced, for example);
/// `ON CONFLICT` replaces the previous decision instead of inserting a second
/// application for the same person.
pub async fn review_candidate(
    headers: HeaderMap,
    Path(contact_id): Path<Uuid>,
    Json(item): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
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

    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {e}"),
        )
    })?;

    if let Some(vacancy_id) = vacancy {
        let found = diesel::sql_query(
            "SELECT id FROM hr_recruitment WHERE id = $1 AND branch_id = $2 LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(vacancy_id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<IdRow>(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Vacancy not found.".to_string()))?;
        // The row is only used as an existence proof.
        let _ = found.id;
    }

    let actor = botcore::shared::tenant::email_from_claims(&headers)
        .unwrap_or_else(|| "system".to_string());
    let now = Utc::now();
    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO hr_candidate_reviews
            (id, contact_id, branch_id, disposition, reason, vacancy_id, actor_email, reviewed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (branch_id, contact_id) DO UPDATE SET
            id = EXCLUDED.id,
            disposition = EXCLUDED.disposition,
            reason = EXCLUDED.reason,
            vacancy_id = COALESCE(EXCLUDED.vacancy_id, hr_candidate_reviews.vacancy_id),
            actor_email = EXCLUDED.actor_email,
            reviewed_at = EXCLUDED.reviewed_at",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(contact_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(disposition.as_str())
    .bind::<diesel::sql_types::Text, _>(&reason)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(vacancy)
    .bind::<diesel::sql_types::Text, _>(&actor)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;

    Ok(Json(serde_json::json!({
        "item": {
            "id": id,
            "contact_id": contact_id,
            "disposition": disposition.as_str(),
            "reason": reason,
            "vacancy_id": vacancy,
            "actor_email": actor,
            "reviewed_at": now,
        }
    })))
}

/// `GET /api/hr/candidates` — every recorded review of the branch, newest
/// first, joined to the vacancy position so the queue can show the link.
pub async fn list_candidate_reviews(
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {e}"),
        )
    })?;

    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        contact_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        disposition: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        reason: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        vacancy_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        vacancy_position: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Text)]
        actor_email: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        reviewed_at: chrono::DateTime<Utc>,
    }

    let rows: Vec<Row> = diesel::sql_query(
        "SELECT r.id, r.contact_id, r.disposition, r.reason, r.vacancy_id,
                v.position AS vacancy_position, r.actor_email, r.reviewed_at
         FROM hr_candidate_reviews r
         LEFT JOIN hr_recruitment v
                ON v.id = r.vacancy_id AND v.branch_id = r.branch_id
         WHERE r.branch_id = $1
         ORDER BY r.reviewed_at DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;

    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id,
                "contact_id": r.contact_id,
                "disposition": r.disposition,
                "reason": r.reason,
                "vacancy_id": r.vacancy_id,
                "vacancy_position": r.vacancy_position,
                "actor_email": r.actor_email,
                "reviewed_at": r.reviewed_at,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({ "items": items })))
}

#[cfg(test)]
mod candidate_review_tests {
    use super::*;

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
