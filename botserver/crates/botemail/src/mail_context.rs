//! Context around a mail conversation (#3486).
//!
//! The panel answers "what is this thread about, and which record does it
//! belong to?" without widening access: every lookup is scoped to the caller's
//! branch and to the mailboxes the conversation was resolved from. Bcc, tracking
//! metadata, hidden recipients and unselected attachments never enter the
//! context.

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    Json,
};
use diesel::prelude::*;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::conversation_store::conversation_messages;
use crate::mail_context_render::{panel_html, records_html};
use crate::models::{extract_user_from_session, AppState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RecordKind {
    Contact,
    Account,
    Opportunity,
    Ticket,
}

impl RecordKind {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "contact" => Some(Self::Contact),
            "account" => Some(Self::Account),
            "opportunity" => Some(Self::Opportunity),
            "ticket" => Some(Self::Ticket),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Contact => "contact",
            Self::Account => "account",
            Self::Opportunity => "opportunity",
            Self::Ticket => "ticket",
        }
    }
}

pub struct RecordRow {
    pub id: Uuid,
    pub title: String,
    pub subtitle: String,
}

pub struct LinkRow {
    pub kind: String,
    pub record_id: Uuid,
    pub title: String,
    pub linked_at: String,
    pub state: String,
}

/// One selectable message in the assistant's scope list.
pub struct ScopeMessage {
    pub id: Uuid,
    pub label: String,
} 

pub struct ContextData {
    pub thread_id: Uuid,
    pub account_id: Uuid,
    pub subject: String,
    pub participants: Vec<String>,
    pub participants: Vec<String>,
    pub message_count: usize,
    /// Newest first, so the newest message is the default scope.
    pub messages: Vec<ScopeMessage>,
    pub linked: Vec<LinkRow>,
    pub contact_matches: Vec<RecordRow>,
}

pub struct ContextError(pub StatusCode, pub &'static str);

impl IntoResponse for ContextError {
    fn into_response(self) -> Response {
        (self.0, self.1).into_response()
    }
}

fn unauthorised() -> ContextError {
    ContextError(StatusCode::UNAUTHORIZED, "Authentication required")
}

/// Resolves the thread for this caller and returns its account, subject,
/// participants and message count. Access is decided here, on every request.
pub fn resolve_thread(
    pool: &Arc<crate::models::DbPool>,
    user_id: Uuid,
    thread_id: Uuid,
) -> Result<ContextData, String> {
    let (summary, messages) = conversation_messages(pool, user_id, thread_id)?
        .ok_or_else(|| "conversation not found".to_string())?;
    let participants = summary.senders.clone();
    let scope_messages = messages
        .iter()
        .rev()
        .map(|message| ScopeMessage {
            id: message.id,
            label: format!(
                "{} · {}",
                message.received_at.format("%Y-%m-%d %H:%M"),
                message.from_address
            ),
        })
        .collect();
    Ok(ContextData {
        thread_id,
        account_id: summary.account_id,
        subject: summary.subject,
        participants,
        message_count: messages.len(),
        messages: scope_messages,
        linked: Vec::new(),
        contact_matches: Vec::new(),
    })
}

fn branch_for(headers: &HeaderMap, pool: &Arc<crate::models::DbPool>) -> Option<Uuid> {
    botsecurity_core::scope::branch_from_jwt_pool(headers, pool)
}

/// Searches one record type inside the caller's branch. An empty query lists
/// the most recently updated records so the panel is usable without typing.
pub fn search_records(
    conn: &mut PgConnection,
    branch_id: Uuid,
    kind: RecordKind,
    query: &str,
    limit: i64,
) -> Vec<RecordRow> {
    let pattern = format!("%{}%", query.trim().to_ascii_lowercase());
    let sql = match kind {
        RecordKind::Contact => {
            "SELECT id, COALESCE(NULLIF(TRIM(COALESCE(first_name,'') || ' ' || COALESCE(last_name,'')), ''), COALESCE(email, 'Contact')) AS title, COALESCE(email, COALESCE(company, '')) AS subtitle \
             FROM xrm_contacts WHERE branch_id = $1 \
               AND (lower(COALESCE(first_name,'') || ' ' || COALESCE(last_name,'') || ' ' || COALESCE(email,'')) LIKE $2) \
             ORDER BY updated_at DESC LIMIT $3"
        }
        RecordKind::Account => {
            "SELECT id, name AS title, COALESCE(website, COALESCE(email, '')) AS subtitle \
             FROM xrm_accounts WHERE branch_id = $1 \
               AND (lower(name || ' ' || COALESCE(website,'') || ' ' || COALESCE(email,'')) LIKE $2) \
             ORDER BY updated_at DESC LIMIT $3"
        }
        RecordKind::Opportunity => {
            "SELECT id, name AS title, COALESCE(stage, '') AS subtitle \
             FROM xrm_opportunities WHERE branch_id = $1 \
               AND (lower(name || ' ' || COALESCE(stage,'')) LIKE $2) \
             ORDER BY updated_at DESC LIMIT $3"
        }
        RecordKind::Ticket => {
            "SELECT id, COALESCE(ticket_number, '') || ' — ' || subject AS title, COALESCE(status, '') AS subtitle \
             FROM support_tickets WHERE branch_id = $1 \
               AND (lower(COALESCE(ticket_number,'') || ' ' || subject) LIKE $2) \
             ORDER BY updated_at DESC LIMIT $3"
        }
    };
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        title: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        subtitle: String,
    }
    let rows: Vec<Row> = match diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .bind::<diesel::sql_types::Text, _>(&pattern)
        .bind::<diesel::sql_types::BigInt, _>(limit.clamp(1, 20))
        .load(conn)
    {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("Mail related-record search failed: {error}");
            return Vec::new();
        }
    };
    rows.into_iter()
        .map(|row| RecordRow {
            id: row.id,
            title: row.title,
            subtitle: row.subtitle,
        })
        .collect()
}

fn record_title(
    conn: &mut PgConnection,
    branch_id: Uuid,
    kind: RecordKind,
    id: Uuid,
) -> Option<String> {
    let sql = match kind {
        RecordKind::Contact => "SELECT COALESCE(NULLIF(TRIM(COALESCE(first_name,'') || ' ' || COALESCE(last_name,'')), ''), COALESCE(email, 'Contact')) AS title FROM xrm_contacts WHERE id = $1 AND branch_id = $2",
        RecordKind::Account => "SELECT name AS title FROM xrm_accounts WHERE id = $1 AND branch_id = $2",
        RecordKind::Opportunity => "SELECT name AS title FROM xrm_opportunities WHERE id = $1 AND branch_id = $2",
        RecordKind::Ticket => "SELECT COALESCE(ticket_number, '') || ' — ' || subject AS title FROM support_tickets WHERE id = $1 AND branch_id = $2",
    };
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Text)]
        title: String,
    }
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<Row>(conn)
        .ok()
        .map(|row| row.title)
}

pub fn linked_records(conn: &mut PgConnection, thread_id: Uuid) -> Vec<LinkRow> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Text)]
        record_type: String,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        record_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        title: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        linked_at: chrono::DateTime<chrono::Utc>,
        #[diesel(sql_type = diesel::sql_types::Text)]
        state: String,
    }
    let rows: Vec<Row> = match diesel::sql_query(
        "SELECT record_type, record_id, title, linked_at, state \
         FROM mail_thread_record_links WHERE thread_id = $1 \
         ORDER BY linked_at DESC LIMIT 40",
    )
    .bind::<diesel::sql_types::Uuid, _>(thread_id)
    .load(conn)
    {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("Mail thread links could not be read: {error}");
            return Vec::new();
        }
    };
    rows.into_iter()
        .map(|row| LinkRow {
            kind: row.record_type,
            record_id: row.record_id,
            title: row.title.unwrap_or_else(|| row.record_id.to_string()),
            linked_at: row.linked_at.to_rfc3339(),
            state: row.state,
        })
        .collect()
}

pub fn link_record(
    conn: &mut PgConnection,
    user_id: Uuid,
    thread_id: Uuid,
    account_id: Uuid,
    kind: RecordKind,
    record_id: Uuid,
    title: &str,
) -> Result<(), String> {
    diesel::sql_query(
        "INSERT INTO mail_thread_record_links \
         (thread_id, account_id, user_id, record_type, record_id, title, state) \
         VALUES ($1, $2, $3, $4, $5, $6, 'linked') \
         ON CONFLICT (thread_id, record_type, record_id) WHERE state = 'linked' \
         DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(thread_id)
    .bind::<diesel::sql_types::Uuid, _>(account_id)
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .bind::<diesel::sql_types::Text, _>(kind.as_str())
    .bind::<diesel::sql_types::Uuid, _>(record_id)
    .bind::<diesel::sql_types::Text, _>(title)
    .execute(conn)
    .map_err(|error| format!("link failed: {error}"))?;
    Ok(())
}

pub fn unlink_record(
    conn: &mut PgConnection,
    user_id: Uuid,
    thread_id: Uuid,
    kind: RecordKind,
    record_id: Uuid,
) -> Result<bool, String> {
    let affected = diesel::sql_query(
        "UPDATE mail_thread_record_links SET state = 'unlinked', unlinked_at = NOW() \
         WHERE thread_id = $1 AND record_type = $2 AND record_id = $3 \
           AND state = 'linked' AND user_id = $4",
    )
    .bind::<diesel::sql_types::Uuid, _>(thread_id)
    .bind::<diesel::sql_types::Text, _>(kind.as_str())
    .bind::<diesel::sql_types::Uuid, _>(record_id)
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .execute(conn)
    .map_err(|error| format!("unlink failed: {error}"))?;
    Ok(affected > 0)
}

fn build_context(
    pool: &Arc<crate::models::DbPool>,
    headers: &HeaderMap,
    user_id: Uuid,
    thread_id: Uuid,
) -> Result<ContextData, String> {
    let mut context = resolve_thread(pool, user_id, thread_id)?;
    let mut conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
    context.linked = linked_records(&mut conn, thread_id);
    if let Some(branch_id) = branch_for(headers, pool) {
        let email = context.participants.first().cloned().unwrap_or_default();
        if !email.is_empty() {
            context.contact_matches = search_records(&mut conn, branch_id, RecordKind::Contact, &email, 3);
        }
    }
    Ok(context)
}

#[derive(Deserialize)]
pub struct ContextQuery {
    pub folder: Option<String>,
}

pub async fn thread_context(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(thread_id): Path<String>,
    Query(query): Query<ContextQuery>,
) -> Result<Html<String>, ContextError> {
    let user_id = extract_user_from_session(&headers).map_err(|_| unauthorised())?;
    let thread_uuid = Uuid::parse_str(&thread_id)
        .map_err(|_| ContextError(StatusCode::NOT_FOUND, "Conversation not found"))?;
    let pool = state.pool.clone();
    let folder = query.folder.unwrap_or_else(|| "inbox".to_string());
    let context = tokio::task::spawn_blocking(move || {
        build_context(&pool, &headers, user_id, thread_uuid)
    })
    .await
    .map_err(|error| {
        log::warn!("Thread context task failed: {error}");
        ContextError(StatusCode::INTERNAL_SERVER_ERROR, "Context unavailable")
    })?
    .map_err(|error| {
        log::warn!("Thread context unavailable: {error}");
        ContextError(StatusCode::NOT_FOUND, "Conversation not found")
    })?;
    Ok(Html(panel_html(&context, &folder, None)))
}

#[derive(Deserialize)]
pub struct RecordsQuery {
    pub kind: Option<String>,
    pub q: Option<String>,
}

pub async fn thread_records(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(thread_id): Path<String>,
    Query(query): Query<RecordsQuery>,
) -> Result<Html<String>, ContextError> {
    let user_id = extract_user_from_session(&headers).map_err(|_| unauthorised())?;
    let thread_uuid = Uuid::parse_str(&thread_id)
        .map_err(|_| ContextError(StatusCode::NOT_FOUND, "Conversation not found"))?;
    let kind = RecordKind::parse(query.kind.as_deref().unwrap_or("contact"))
        .ok_or(ContextError(StatusCode::BAD_REQUEST, "Unknown record type"))?;
    let pool = state.pool.clone();
    let term = query.q.unwrap_or_default();
    let branch_id = branch_for(&headers, &pool)
        .ok_or(ContextError(StatusCode::BAD_REQUEST, "No workspace scope"))?;
    let rows = tokio::task::spawn_blocking(move || {
        // The thread must belong to the caller before records are shown.
        resolve_thread(&pool, user_id, thread_uuid)?;
        let mut conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
        Ok::<_, String>(search_records(&mut conn, branch_id, kind, &term, 8))
    })
    .await
    .map_err(|error| {
        log::warn!("Thread record search failed: {error}");
        ContextError(StatusCode::INTERNAL_SERVER_ERROR, "Search unavailable")
    })?
    .map_err(|error| {
        log::warn!("Thread record search query failed: {error}");
        ContextError(StatusCode::INTERNAL_SERVER_ERROR, "Search unavailable")
    })?;
    Ok(Html(records_html(thread_uuid, kind, &rows)))
}

#[derive(Deserialize)]
pub struct LinkRequest {
    pub record_type: String,
    pub record_id: String,
}

pub async fn link_thread_record(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(thread_id): Path<String>,
    Json(request): Json<LinkRequest>,
) -> Result<Html<String>, ContextError> {
    let user_id = extract_user_from_session(&headers).map_err(|_| unauthorised())?;
    let thread_uuid = Uuid::parse_str(&thread_id)
        .map_err(|_| ContextError(StatusCode::NOT_FOUND, "Conversation not found"))?;
    let kind = RecordKind::parse(&request.record_type)
        .ok_or(ContextError(StatusCode::BAD_REQUEST, "Unknown record type"))?;
    let record_id = Uuid::parse_str(&request.record_id)
        .map_err(|_| ContextError(StatusCode::BAD_REQUEST, "Invalid record id"))?;
    let pool = state.pool.clone();
    let branch_id = branch_for(&headers, &pool)
        .ok_or(ContextError(StatusCode::BAD_REQUEST, "No workspace scope"))?;
    let context = tokio::task::spawn_blocking(move || -> Result<ContextData, String> {
        let mut context = resolve_thread(&pool, user_id, thread_uuid)?;
        let mut conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
        let title = record_title(&mut conn, branch_id, kind, record_id)
            .ok_or_else(|| "record not found in this workspace".to_string())?;
        link_record(
            &mut conn,
            user_id,
            thread_uuid,
            context.account_id,
            kind,
            record_id,
            &title,
        )?;
        context.linked = linked_records(&mut conn, thread_uuid);
        Ok(context)
    })
    .await
    .map_err(|error| {
        log::warn!("Thread link task failed: {error}");
        ContextError(StatusCode::INTERNAL_SERVER_ERROR, "Link unavailable")
    })?
    .map_err(|error| {
        log::warn!("Thread link refused: {error}");
        ContextError(StatusCode::FORBIDDEN, "Record could not be linked")
    })?;
    botlog::safe_info!("Mail thread record linked");
    Ok(Html(panel_html(&context, "inbox", None)))
}

pub async fn unlink_thread_record(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(thread_id): Path<String>,
    Json(request): Json<LinkRequest>,
) -> Result<Html<String>, ContextError> {
    let user_id = extract_user_from_session(&headers).map_err(|_| unauthorised())?;
    let thread_uuid = Uuid::parse_str(&thread_id)
        .map_err(|_| ContextError(StatusCode::NOT_FOUND, "Conversation not found"))?;
    let kind = RecordKind::parse(&request.record_type)
        .ok_or(ContextError(StatusCode::BAD_REQUEST, "Unknown record type"))?;
    let record_id = Uuid::parse_str(&request.record_id)
        .map_err(|_| ContextError(StatusCode::BAD_REQUEST, "Invalid record id"))?;
    let pool = state.pool.clone();
    let context = tokio::task::spawn_blocking(move || -> Result<ContextData, String> {
        let mut context = resolve_thread(&pool, user_id, thread_uuid)?;
        let mut conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
        unlink_record(&mut conn, user_id, thread_uuid, kind, record_id)?;
        context.linked = linked_records(&mut conn, thread_uuid);
        Ok(context)
    })
    .await
    .map_err(|error| {
        log::warn!("Thread unlink task failed: {error}");
        ContextError(StatusCode::INTERNAL_SERVER_ERROR, "Unlink unavailable")
    })?
    .map_err(|error| {
        log::warn!("Thread unlink refused: {error}");
        ContextError(StatusCode::FORBIDDEN, "Record could not be unlinked")
    })?;
    Ok(Html(panel_html(&context, "inbox", None)))
}

/// The four related-record tabs, in the order the panel shows them.
pub const KINDS: [RecordKind; 4] = [
    RecordKind::Contact,
    RecordKind::Account,
    RecordKind::Opportunity,
    RecordKind::Ticket,
];
