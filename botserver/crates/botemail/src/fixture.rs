//! Release-safe authenticated sample mailbox for Mail (#4752).
//!
//! `POST /api/ui/email/fixture` seeds a deterministic `demo@generalbots.local`
//! mailbox for the verified caller only. It never depends on the debug-only
//! sample-data boot gate, never calls SMTP/IMAP, the network or a paid model,
//! and is idempotent per owner, branch and locale. The rows are deterministic
//! UUIDv5 values derived from the owner, branch and fixture key; rerunning the
//! same scope updates the existing rows instead of duplicating them.

use axum::{
    extract::{Query, State},
    http::{header::ACCEPT_LANGUAGE, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use diesel::prelude::*;
use diesel::sql_types::Uuid as SqlUuid;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::models::{extract_user_from_session, AppState, DEMO_MAILBOX_EMAIL};

#[path = "fixture_copy.rs"]
mod copy;
#[path = "fixture_seed.rs"]
mod seed;
#[path = "fixture_objects.rs"]
mod objects;

pub(crate) use copy::copy_for;
pub(crate) use seed::seed_scope;

pub const EMAIL_FIXTURE_VERSION: &str = "mail-mvp";
pub const FIXTURE_NAMESPACE: Uuid = Uuid::from_u128(0x7000_2026_4752_0000_0000_0000_0000_0000);

#[derive(Debug, Clone)]
pub struct FixtureScope<'a> {
    pub user_id: Uuid,
    pub branch_id: Uuid,
    pub bot_id: Uuid,
    pub locale: &'a str,
}

#[derive(Debug, Clone, Serialize)]
pub struct FixtureSummary {
    pub account_id: Uuid,
    pub messages: usize,
    pub inbox: usize,
    pub folders: usize,
    pub labels: usize,
    pub drafts: usize,
    pub rules: usize,
    pub signatures: usize,
    pub created: usize,
}

#[derive(Debug, Clone)]
pub(crate) struct FixtureMessageMeta {
    pub key: &'static str,
    pub from_address: &'static str,
    pub to_demo: bool,
    pub folder: &'static str,
    pub is_read: bool,
    pub is_flagged: bool,
    pub days_ago: i32,
    pub uid: i64,
    pub attachment: Option<(&'static str, &'static str, &'static str)>,
}

pub(crate) const MESSAGE_META: [FixtureMessageMeta; 8] = [
    FixtureMessageMeta {
        key: "welcome",
        from_address: "alice@sample.com",
        to_demo: true,
        folder: "INBOX",
        is_read: false,
        is_flagged: false,
        days_ago: 0,
        uid: -475201,
        attachment: None,
    },
    FixtureMessageMeta {
        key: "invoice",
        from_address: "billing@sample1.example.com",
        to_demo: true,
        folder: "INBOX",
        is_read: false,
        is_flagged: true,
        days_ago: 1,
        uid: -475202,
        attachment: None,
    },
    FixtureMessageMeta {
        key: "sprint",
        from_address: "calendar@generalbots.local",
        to_demo: true,
        folder: "INBOX",
        is_read: true,
        is_flagged: false,
        days_ago: 2,
        uid: -475203,
        attachment: None,
    },
    FixtureMessageMeta {
        key: "quarterly",
        from_address: "reports@generalbots.local",
        to_demo: true,
        folder: "INBOX",
        is_read: false,
        is_flagged: false,
        days_ago: 3,
        uid: -475204,
        attachment: Some((
            "Q3-summary.txt",
            "text/plain",
            "Quarterly summary fixture. No external data.\n",
        )),
    },
    FixtureMessageMeta {
        key: "kickoff",
        from_address: "bruno@sample.com",
        to_demo: true,
        folder: "Work",
        is_read: true,
        is_flagged: false,
        days_ago: 4,
        uid: -475205,
        attachment: None,
    },
    FixtureMessageMeta {
        key: "receipt",
        from_address: "finance@sample1.example.com",
        to_demo: true,
        folder: "Finance",
        is_read: false,
        is_flagged: false,
        days_ago: 5,
        uid: -475206,
        attachment: Some((
            "receipt-2026-01.txt",
            "text/plain",
            "Office supplies receipt fixture.\n",
        )),
    },
    FixtureMessageMeta {
        key: "sent_followup",
        from_address: DEMO_MAILBOX_EMAIL,
        to_demo: false,
        folder: "Sent",
        is_read: true,
        is_flagged: false,
        days_ago: 1,
        uid: -475207,
        attachment: None,
    },
    FixtureMessageMeta {
        key: "archive_update",
        from_address: "project@generalbots.local",
        to_demo: true,
        folder: "archive",
        is_read: true,
        is_flagged: false,
        days_ago: 9,
        uid: -475208,
        attachment: None,
    },
];

pub const FIXTURE_FOLDERS: [&str; 2] = ["Work", "Finance"];
pub const FIXTURE_LABELS: [(&str, &str, &[&str]); 3] = [
    ("Work", "#3b82f6", &["sprint", "kickoff", "sent_followup"]),
    ("Finance", "#f59e0b", &["invoice", "receipt", "quarterly"]),
    ("Personal", "#22c55e", &["welcome"]),
];

pub(crate) fn fixture_id(user_id: Uuid, branch_id: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(
        &FIXTURE_NAMESPACE,
        format!("{user_id}:{branch_id}:{key}").as_bytes(),
    )
}

pub(crate) fn legacy_fixture_id(user_id: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(&FIXTURE_NAMESPACE, format!("{user_id}:{key}").as_bytes())
}

/// Seeds (or refreshes) the fixture mailbox for one verified owner and branch.
pub fn seed(
    conn: &mut diesel::PgConnection,
    scope: &FixtureScope<'_>,
) -> Result<FixtureSummary, String> {
    if scope.user_id.is_nil() {
        return Err("A verified owner is required for the sample mailbox".to_string());
    }
    seed_scope(conn, scope)
}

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

fn requested_locale(query: &EmailFixtureQuery, headers: &HeaderMap) -> &'static str {
    if let Some(locale) = query.locale.as_deref() {
        return normalized_locale(locale);
    }
    if let Some(locale) = headers
        .get(botlib::i18n::LOCALE_HEADER)
        .and_then(|value| value.to_str().ok())
    {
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

#[derive(Debug, Default, Deserialize)]
pub struct EmailFixtureQuery {
    #[serde(default)]
    pub branch_id: Option<String>,
    #[serde(default)]
    pub locale: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EmailFixtureResponse {
    pub fixture: &'static str,
    pub branch_id: String,
    pub locale: String,
    pub account_id: String,
    pub mailbox_email: &'static str,
    pub messages: usize,
    pub inbox: usize,
    pub folders: usize,
    pub labels: usize,
    pub drafts: usize,
    pub rules: usize,
    pub signatures: usize,
    pub created: usize,
    pub delivery: &'static str,
}

fn failure(status: StatusCode, code: &str) -> Response {
    let body = match status {
        StatusCode::UNAUTHORIZED => serde_json::json!({
            "error": "Authentication required",
            "error_key": "mail-fixture-auth-required",
            "code": code,
        }),
        _ => serde_json::json!({
            "error": "Could not seed the sample mailbox",
            "error_key": "mail-fixture-failed",
            "code": code,
            "retryable": true,
        }),
    };
    (status, Json(body)).into_response()
}

fn sanitized_branch(value: Option<&str>) -> Option<Uuid> {
    let trimmed = value?.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return None;
    }
    Uuid::parse_str(trimmed).ok()
}

fn resolve_scope(
    conn: &mut diesel::PgConnection,
    default_bot: &crate::models::GetDefaultBotFn,
    user_id: Uuid,
    requested: Option<Uuid>,
) -> Result<(Uuid, Uuid), String> {
    #[derive(diesel::QueryableByName)]
    struct BranchRow {
        #[diesel(sql_type = SqlUuid)]
        branch_id: Uuid,
    }
    let branches: Vec<BranchRow> = diesel::sql_query(
        "SELECT b.id AS branch_id FROM user_organizations uo \
         JOIN branches b ON b.org_id = uo.org_id AND b.is_active = true \
         WHERE uo.user_id = $1 \
         ORDER BY uo.is_default DESC, b.created_at ASC",
    )
    .bind::<SqlUuid, _>(user_id)
    .load(conn)
    .map_err(|error| format!("Failed to resolve the caller branch: {error}"))?;
    let branch_id = requested
        .filter(|wanted| branches.iter().any(|row| row.branch_id == *wanted))
        .or_else(|| branches.first().map(|row| row.branch_id))
        .unwrap_or_else(|| default_bot(conn).0);

    #[derive(diesel::QueryableByName)]
    struct BotRow {
        #[diesel(sql_type = SqlUuid)]
        id: Uuid,
    }
    let bot_id = diesel::sql_query(
        "SELECT id FROM bots WHERE branch_id = $1 AND is_active = true \
         ORDER BY is_default_for_branch DESC, created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<BotRow>(conn)
    .optional()
    .map_err(|error| format!("Failed to resolve the workspace bot: {error}"))?
    .map(|row| row.id);
    match bot_id {
        Some(bot_id) => Ok((branch_id, bot_id)),
        None => {
            let (fallback_branch, fallback_bot) =
                crate::models::workspace_ids(conn, default_bot)?;
            Ok((fallback_branch, fallback_bot))
        }
    }
}

pub async fn handle_email_fixture(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<EmailFixtureQuery>,
) -> Response {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => return failure(StatusCode::UNAUTHORIZED, "mail_fixture_unauthorized"),
    };
    let locale = requested_locale(&query, &headers);
    let requested_branch = sanitized_branch(query.branch_id.as_deref());
    let pool = state.pool.clone();
    let default_bot = state.get_default_bot.clone();
    let seeded = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
        let (branch_id, bot_id) = resolve_scope(&mut conn, &default_bot, user_id, requested_branch)?;
        let scope = FixtureScope {
            user_id,
            branch_id,
            bot_id,
            locale,
        };
        let summary = seed(&mut conn, &scope)?;
        Ok::<_, String>((summary, branch_id))
    })
    .await;
    match seeded {
        Ok(Ok((summary, branch_id))) => (
            StatusCode::OK,
            Json(EmailFixtureResponse {
                fixture: EMAIL_FIXTURE_VERSION,
                branch_id: branch_id.to_string(),
                locale: locale.to_string(),
                account_id: summary.account_id.to_string(),
                mailbox_email: DEMO_MAILBOX_EMAIL,
                messages: summary.messages,
                inbox: summary.inbox,
                folders: summary.folders,
                labels: summary.labels,
                drafts: summary.drafts,
                rules: summary.rules,
                signatures: summary.signatures,
                created: summary.created,
                delivery: "local_sent_only",
            }),
        )
            .into_response(),
        Ok(Err(error)) => {
            log::warn!("mail fixture seed failed for user {user_id}: {error}");
            failure(StatusCode::SERVICE_UNAVAILABLE, "mail_fixture_failed")
        }
        Err(error) => {
            log::warn!("mail fixture seed task failed for user {user_id}: {error}");
            failure(StatusCode::SERVICE_UNAVAILABLE, "mail_fixture_failed")
        }
    }
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod tests;
