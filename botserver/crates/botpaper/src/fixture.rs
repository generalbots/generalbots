//! Release-safe authenticated fixture seeding for Paper (#4761).
//!
//! `POST /api/ui/paper/fixture` writes the deterministic, localized sample
//! documents under the verified caller's own owner prefix. It never depends on
//! the debug-only `GB_ALLOW_SAMPLEDATA` boot gate, never calls an LLM or the
//! network, and is idempotent: rerunning the same owner/branch/locale rewrites
//! nothing and never duplicates documents.

use crate::auth::PaperUser;
use crate::seed::{seed_paper_fixture_for_state, PaperSeedScope};
use crate::state::PaperState;
use axum::{
    extract::{Query, State},
    http::{header::ACCEPT_LANGUAGE, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const PAPER_FIXTURE_VERSION: &str = "paper-mvp";

#[derive(Debug, Default, Deserialize)]
pub struct PaperFixtureQuery {
    #[serde(default)]
    pub branch_id: Option<String>,
    #[serde(default)]
    pub locale: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PaperFixtureResponse {
    pub fixture: &'static str,
    pub branch_id: String,
    pub locale: String,
    pub documents: usize,
    pub named_documents: usize,
    pub versions: usize,
    pub created: usize,
}

/// Normalizes a requested/Browser locale to one of the fixture copy catalogs.
pub fn normalized_locale(input: &str) -> &'static str {
    let lower = input.trim().to_ascii_lowercase();
    if lower.starts_with("pt") {
        "pt-BR"
    } else if lower.starts_with("es") {
        "es"
    } else if lower.starts_with("fr") {
        "fr"
    } else if lower.starts_with("de") {
        "de"
    } else if lower.starts_with("it") {
        "it"
    } else if lower.starts_with("ru") {
        "ru"
    } else if lower.starts_with("ja") {
        "ja"
    } else if lower.starts_with("ko") {
        "ko"
    } else if lower.starts_with("zh") {
        "zh-CN"
    } else {
        "en"
    }
}

fn requested_locale(query: &PaperFixtureQuery, headers: &HeaderMap) -> &'static str {
    if let Some(locale) = query.locale.as_deref() {
        return normalized_locale(locale);
    }
    headers
        .get(ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .and_then(|value| value.split(';').next())
        .map(normalized_locale)
        .unwrap_or("en")
}

fn sanitized_branch(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return None;
    }
    if !trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    {
        return None;
    }
    Some(trimmed.to_string())
}

/// Resolves the caller's active branch/organization so the same verified
/// caller and branch always map to the same deterministic fixture ids. Falls
/// back to a stable personal scope when the database is unavailable; the
/// owner namespace still isolates every write.
fn caller_scope(state: &PaperState, owner_id: &str) -> (String, String) {
    let Ok(user_id) = uuid::Uuid::parse_str(owner_id) else {
        return ("personal".to_string(), "personal".to_string());
    };
    let Ok(mut conn) = state.conn.get() else {
        return ("personal".to_string(), "personal".to_string());
    };
    #[derive(QueryableByName)]
    struct ScopeRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        branch_id: uuid::Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: uuid::Uuid,
    }
    diesel::sql_query(
        "SELECT b.id AS branch_id, b.org_id AS org_id FROM user_organizations uo \
         JOIN branches b ON b.org_id = uo.org_id AND b.is_active = true \
         WHERE uo.user_id = $1 \
         ORDER BY uo.is_default DESC, b.created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .get_result::<ScopeRow>(&mut conn)
    .optional()
    .ok()
    .flatten()
    .map(|row| (row.org_id.to_string(), row.branch_id.to_string()))
    .unwrap_or_else(|| ("personal".to_string(), "personal".to_string()))
}

fn failure(status: StatusCode, code: &str) -> Response {
    let body = match status {
        StatusCode::UNAUTHORIZED => serde_json::json!({
            "error": "Authentication required",
            "error_key": "paper-auth-required",
            "code": code,
        }),
        _ => serde_json::json!({
            "error": "Could not seed the sample documents",
            "error_key": "paper-fixture-failed",
            "code": code,
            "retryable": true,
        }),
    };
    (status, Json(body)).into_response()
}

pub async fn handle_paper_fixture(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
    Query(query): Query<PaperFixtureQuery>,
) -> Response {
    let owner = user.owner_id().trim().to_string();
    if owner.is_empty() {
        return failure(StatusCode::UNAUTHORIZED, "paper_fixture_unauthorized");
    }
    let (tenant_fallback, branch_fallback) = caller_scope(&state, &owner);
    let branch = sanitized_branch(query.branch_id.as_deref()).unwrap_or(branch_fallback);
    let locale = requested_locale(&query, &headers);
    let scope = PaperSeedScope {
        tenant_id: &tenant_fallback,
        branch_id: &branch,
        owner_id: &owner,
        locale,
    };
    match seed_paper_fixture_for_state(&state, &scope).await {
        Ok(summary) => (
            StatusCode::OK,
            Json(PaperFixtureResponse {
                fixture: PAPER_FIXTURE_VERSION,
                branch_id: branch,
                locale: locale.to_string(),
                documents: summary.documents,
                named_documents: summary.named_documents,
                versions: summary.versions,
                created: summary.created,
            }),
        )
            .into_response(),
        Err(error) => {
            log::warn!("paper fixture seed failed for owner {owner}: {error}");
            failure(StatusCode::SERVICE_UNAVAILABLE, "paper_fixture_failed")
        }
    }
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod fixture_tests;
