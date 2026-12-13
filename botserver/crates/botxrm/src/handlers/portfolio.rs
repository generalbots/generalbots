//! Shared account and contact pagination. The existing array response stays
//! unchanged unless the caller requests counts for the board.
use axum::{
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Utc};
use serde::Serialize;

type ApiError = (StatusCode, String);
pub(super) type Count = (Option<String>, Option<String>, i64);
pub(super) const MAX_GROUPS: i64 = 512;

pub(super) fn escaped(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub(super) fn summary_requested(headers: &HeaderMap) -> bool {
    headers.get("prefer").and_then(|h| h.to_str().ok()) == Some("count=stages")
}

pub(super) fn page<T: Serialize>(
    records: Vec<T>,
    totals: Option<Vec<Count>>,
    total: i64,
) -> Response {
    let headers = [
        ("X-Total-Count", total.to_string()),
        ("Vary", "Prefer".to_owned()),
    ];
    match totals {
        Some(groups) => (
            headers,
            Json(serde_json::json!({
                "rows": records, "stage_counts": groups, "total": total
            })),
        )
            .into_response(),
        None => (headers, Json(records)).into_response(),
    }
}

pub(super) fn conflict() -> ApiError {
    (
        StatusCode::PRECONDITION_FAILED,
        "Record changed. Reopen before saving.".into(),
    )
}

pub(super) fn check_revision(
    headers: &HeaderMap,
    timestamp: DateTime<Utc>,
) -> Result<(), ApiError> {
    if let Some(header) = headers.get("if-match") {
        let version = header
            .to_str()
            .ok()
            .and_then(|v| v.strip_prefix('"')?.strip_suffix('"'))
            .and_then(|v| DateTime::parse_from_rfc3339(v).ok());
        if version.map(|v| v.with_timezone(&Utc)) != Some(timestamp) {
            return Err(conflict());
        }
    }
    Ok(())
}

// Apply the exact same tenant and search predicates to the aggregate and page.
// Diesel requires GROUP BY before boxing optional filters, so build both
// queries with the caller's filter macro. No row contents leave PostgreSQL
// when calculating counts. Bound the number of groups for malformed imports.
macro_rules! board_totals {
    ($table:ident, $matching:ident, $headers:ident, $conn:ident) => {{
        use diesel::dsl::{count_star, sql};
        use diesel::sql_types::{Nullable, Text};
        let mut groups = None;
        if super::portfolio::summary_requested(&$headers) {
            let pipeline = sql::<Nullable<Text>>("custom_fields ->> 'pipeline_id'");
            let stage = sql::<Nullable<Text>>("custom_fields ->> 'stage'");
            let grouped = $table::table
                .group_by((pipeline.clone(), stage.clone()))
                .select((pipeline, stage, count_star()));
            let counts = $matching!(grouped)
                .limit(super::portfolio::MAX_GROUPS + 1)
                .load::<super::portfolio::Count>(&mut $conn)
                .map_err(db_err)?;
            if counts.len() <= super::portfolio::MAX_GROUPS as usize {
                groups = Some(counts);
            }
        }
        let total: i64 = match &groups {
            Some(counts) => counts.iter().map(|entry| entry.2).sum(),
            None => $matching!($table::table)
                .count()
                .get_result(&mut $conn)
                .map_err(db_err)?,
        };
        (groups, total)
    }};
}
pub(super) use board_totals;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contacts_with_wildcard_characters_match_literally() {
        assert_eq!(escaped(r"100%_team\a"), r"100\%\_team\\a");
    }

    #[test]
    fn if_match_observes_subsecond_changes_and_rejects_invalid_dates(
    ) -> Result<(), axum::http::header::InvalidHeaderValue> {
        let now = Utc::now();
        let mut headers = HeaderMap::new();
        assert!(check_revision(&headers, now).is_ok());
        let value = format!("\"{}\"", now.to_rfc3339());
        headers.insert("if-match", value.parse()?);
        assert!(check_revision(&headers, now).is_ok());
        assert!(check_revision(&headers, now + chrono::Duration::microseconds(1)).is_err());
        headers.insert("if-match", axum::http::HeaderValue::from_static("invalid"));
        assert!(check_revision(&headers, now).is_err());
        Ok(())
    }
}
