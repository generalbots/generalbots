//! Explicit follow-up actions from a conversation (#3486).
//!
//! "Create a Task", "Calendar invitation", "Meet follow-up" and "Drive copy"
//! are prepared here with their destination, permissions, timestamps and the
//! selected attachments. Nothing is reported as completed: the status stops at
//! `prepared`/`requested` until the destination app confirms, and a retry with
//! the same payload resolves to the same row (unique idempotency key) instead of
//! creating a second action.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::conversation_store::conversation_messages;
use crate::mail_context::resolve_thread;
use crate::models::{extract_user_from_session, AppState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowUp {
    Task,
    Calendar,
    Meet,
    DriveCopy,
}

impl FollowUp {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "task" => Some(Self::Task),
            "calendar" => Some(Self::Calendar),
            "meet" => Some(Self::Meet),
            "drive" | "drive-copy" => Some(Self::DriveCopy),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Calendar => "calendar",
            Self::Meet => "meet",
            Self::DriveCopy => "drive",
        }
    }

    pub fn destination(self, thread: Uuid, title: &str, start: &str) -> String {
        let title = urlencode(title);
        match self {
            Self::Task => format!("/tasks?from_mail={thread}&title={title}"),
            Self::Calendar => {
                format!("/calendar?from_mail={thread}&title={title}&start={}", urlencode(start))
            }
            Self::Meet => format!("/meet?from_mail={thread}&title={title}"),
            Self::DriveCopy => format!("/drive?from_mail={thread}&copy={title}"),
        }
    }

    pub fn permissions(self) -> &'static str {
        match self {
            Self::Task => "Creates a task visible to the workspace and its assignees.",
            Self::Calendar => "Creates a calendar event on your calendar; guests need an invitation.",
            Self::Meet => "Creates a meeting room in this workspace; joins use your account.",
            Self::DriveCopy => "Copies the selected content into your Drive workspace.",
        }
    }
}

fn urlencode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            b' ' => out.push_str("%20"),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn stable_key(action: FollowUp, payload: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in action.as_str().bytes().chain(payload.bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[derive(Debug, Deserialize)]
pub struct FollowUpRequest {
    pub action: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
    /// Attachment names the reader selected; unselected files are not copied.
    #[serde(default)]
    pub attachments: Vec<String>,
    /// #3680 — participants carried into the Calendar create-event review.
    #[serde(default)]
    pub participants: Vec<String>,
    /// Optional destination calendar chosen before the review opens.
    #[serde(default)]
    pub calendar_id: Option<String>,
}

pub struct PreparedAction {
    pub id: Uuid,
    pub action: FollowUp,
    pub status: String,
    pub thread_id: Uuid,
    pub title: String,
    pub start: String,
    pub destination: String,
    pub permissions: String,
    pub preview_at: String,
    pub attached: Vec<String>,
    pub participants: Vec<String>,
    pub calendar_id: Option<String>,
    pub retry: bool,
}

#[path = "thread_followup_store.rs"]
mod store;

pub struct FollowUpError(pub StatusCode, pub &'static str);

impl IntoResponse for FollowUpError {
    fn into_response(self) -> Response {
        (self.0, self.1).into_response()
    }
}

pub async fn prepare_follow_up(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(thread_id): Path<String>,
    Json(request): Json<FollowUpRequest>,
) -> Result<Html<String>, FollowUpError> {
    let user_id =
        extract_user_from_session(&headers).map_err(|_| FollowUpError(StatusCode::UNAUTHORIZED, "Authentication required"))?;
    let thread_uuid = Uuid::parse_str(&thread_id)
        .map_err(|_| FollowUpError(StatusCode::NOT_FOUND, "Conversation not found"))?;
    let action = FollowUp::parse(&request.action)
        .ok_or(FollowUpError(StatusCode::BAD_REQUEST, "Unknown follow-up action"))?;
    let pool = state.pool.clone();
    let title = request
        .title
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "Follow-up from a conversation".to_string());
    let start = request.start.clone().unwrap_or_default();
    let calendar_id = request
        .calendar_id
        .clone()
        .map(|value| value.trim().to_string())
        .filter(|value| {
            !value.is_empty()
                && value.len() <= 120
                && value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
        });
    let prepared = tokio::task::spawn_blocking(move || -> Result<PreparedAction, String> {
        let context = resolve_thread(&pool, user_id, thread_uuid)?;
        // #3680 — collect the thread's real participant addresses when the
        // caller did not send a list, then forward them on the card button.
        let mut participants = normalized_followup_emails(&request.participants);
        if participants.is_empty() {
            if let Ok(Some((_summary, messages))) =
                conversation_messages(&pool, user_id, thread_uuid)
            {
                let mut raw = Vec::new();
                for message in messages {
                    raw.push(message.from_address);
                    if let Some(to) = message.to_addresses {
                        raw.push(to);
                    }
                }
                participants = normalized_followup_emails(&raw);
            }
        }
        if participants.is_empty() {
            participants = normalized_followup_emails(&context.participants);
        }
        participants.truncate(50);
        let payload = store::payload_of(&request, &participants);
        let key = stable_key(action, &payload);
        let mut conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
        let (id, status, retry) = store::prepare(
            &mut conn,
            user_id,
            thread_uuid,
            context.account_id,
            action,
            &key,
            &payload,
        )?;
        let destination = action.destination(thread_uuid, &title, &start);
        Ok(PreparedAction {
            id,
            action,
            status,
            thread_id: thread_uuid,
            title,
            start,
            destination,
            permissions: action.permissions().to_string(),
            preview_at: chrono::Utc::now().to_rfc3339(),
            attached: request.attachments,
            participants,
            calendar_id,
            retry,
        })
    })
    .await
    .map_err(|error| {
        log::warn!("Follow-up task failed: {error}");
        FollowUpError(StatusCode::INTERNAL_SERVER_ERROR, "Action unavailable")
    })?
    .map_err(|error| {
        log::warn!("Follow-up refused: {error}");
        FollowUpError(StatusCode::FORBIDDEN, "Action could not be prepared")
    })?;
    Ok(Html(preview_html(&prepared)))
}

/// Selected messages for an assistant request. Resolution happens here, after
/// the caller's identity is known.
pub fn selected_messages(
    pool: &Arc<crate::models::DbPool>,
    user_id: Uuid,
    thread_id: Uuid,
    selected: &[Uuid],
) -> Result<(crate::conversation::Conversation, Vec<crate::conversation_store::StoredMessage>), String> {
    let (summary, messages) = conversation_messages(pool, user_id, thread_id)?
        .ok_or_else(|| "conversation not found".to_string())?;
    let filtered = if selected.is_empty() {
        messages
    } else {
        messages
            .into_iter()
            .filter(|message| selected.contains(&message.id))
            .collect()
    };
    Ok((summary, filtered))
}

pub fn preview_html(prepared: &PreparedAction) -> String {
    let escape = botsecurity_core::validation::sanitize_html;
    fn attr(value: &str) -> String {
        value
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;")
    }
    let action_key = prepared.action.as_str();
    let app_id = match prepared.action {
        FollowUp::Task => "tasks",
        FollowUp::Calendar => "calendar",
        FollowUp::Meet => "meet",
        FollowUp::DriveCopy => "drive",
    };
    let destination_label = match prepared.action {
        FollowUp::Task => "Tasks — new task",
        FollowUp::Calendar => "Calendar — new event",
        FollowUp::Meet => "Meet — new meeting room",
        FollowUp::DriveCopy => "Drive — copy from email",
    };
    let prefill_label = match prepared.action {
        FollowUp::Task => "Task title and due date (when provided) with the conversation reference; nothing is saved until Create task.",
        FollowUp::Calendar => "Event title and start/end time with the conversation reference; nothing is saved until Save.",
        FollowUp::Meet => "Meeting title and description with the conversation reference; nothing is created until Create & Join.",
        FollowUp::DriveCopy => "Drive copy of the conversation reference and selected attachments; nothing is saved until Confirm copy.",
    };
    let permission_key = format!("mail-followup-permission-{action_key}");
    let destination_key = format!("mail-followup-destination-{action_key}");
    let prefill_key = format!("mail-followup-prefill-{action_key}");
    let attachments_json = serde_json::to_string(&prepared.attached).unwrap_or_else(|_| "[]".to_string());
    let participants_json =
        serde_json::to_string(&prepared.participants).unwrap_or_else(|_| "[]".to_string());
    let calendar_attr = prepared.calendar_id.clone().unwrap_or_default();
    let mut attached = String::new();
    if prepared.attached.is_empty() {
        attached.push_str(r#"<span data-i18n="mail-followup-no-attachments">No attachments selected.</span>"#);
    } else {
        for name in &prepared.attached {
            attached.push_str(&format!(
                r#"<li class="mail-followup-attachment">{}</li>"#,
                escape(name)
            ));
        }
        attached = format!(r#"<ul class="mail-followup-attachments" role="list">{attached}</ul>"#);
    }
    let participants_html = if prepared.participants.is_empty() {
        r#"<span data-i18n="mail-followup-participants-empty">No participants selected.</span>"#
            .to_string()
    } else {
        let items = prepared
            .participants
            .iter()
            .map(|email| format!(r#"<li>{}</li>"#, escape(email)))
            .collect::<Vec<_>>()
            .join("");
        format!(r#"<ul class="mail-followup-participants" role="list">{items}</ul>"#)
    };
    let title = escape(&prepared.title);
    let start = escape(&prepared.start);
    format!(
        r##"<div class="mail-followup-card" data-action-id="{id}" data-status="{status}" data-retry="{retry}"><div class="mail-followup-head"><strong data-i18n="mail-followup-title">Follow-up prepared</strong><span class="mail-followup-status" data-i18n="mail-followup-status">Prepared — not created yet</span></div><dl class="mail-followup-meta"><dt data-i18n="mail-followup-destination">Destination</dt><dd><span data-i18n="{destination_key}">{destination_label}</span></dd><dt data-i18n="mail-followup-permissions">Permissions</dt><dd><span data-i18n="{permission_key}">{permissions}</span></dd><dt data-i18n="mail-followup-prefill">Prefilled for review</dt><dd><span data-i18n="{prefill_key}">{prefill_label}</span> <strong>{title}</strong>{start_suffix}</dd><dt data-i18n="mail-followup-participants">Participants</dt><dd>{participants_html}</dd><dt data-i18n="mail-followup-time">Times</dt><dd>{at}</dd><dt data-i18n="mail-followup-attachments">Attached content</dt><dd>{attached}</dd></dl><div class="mail-followup-actions"><button type="button" class="btn-primary" data-mail-followup-open="1" data-followup-app="{app_id}" data-followup-action="{action_key}" data-followup-action-id="{id}" data-followup-thread="{thread_id}" data-followup-title="{title_attr}" data-followup-start="{start_attr}" data-followup-attachments="{attachments_attr}" data-followup-participants="{participants_attr}" data-followup-calendar="{calendar_attr}" data-i18n="mail-followup-open">Open destination</button><button type="button" class="btn-secondary" onclick="this.closest('.mail-followup-card').remove()" data-i18n="action-cancel">Cancel</button></div>{retry_note}</div>"##,
        id = prepared.id,
        status = escape(&prepared.status),
        retry = prepared.retry,
        destination_key = destination_key,
        destination_label = escape(destination_label),
        permission_key = permission_key,
        permissions = escape(&prepared.permissions),
        prefill_key = prefill_key,
        prefill_label = escape(prefill_label),
        title = title,
        title_attr = attr(&prepared.title),
        start_suffix = if prepared.start.is_empty() {
            String::new()
        } else {
            format!(" · <code>{start}</code>")
        },
        start_attr = attr(&prepared.start),
        at = escape(&prepared.preview_at),
        attached = attached,
        participants_html = participants_html,
        app_id = app_id,
        action_key = action_key,
        thread_id = prepared.thread_id,
        attachments_attr = attr(&attachments_json),
        participants_attr = attr(&participants_json),
        calendar_attr = attr(&calendar_attr),
        retry_note = if prepared.retry {
            r#"<p class="mail-followup-note" data-i18n="mail-followup-retry">This action already existed; the same action is shown, not a duplicate.</p>"#
        } else {
            ""
        },
    )
}

#[cfg(test)]
#[path = "thread_followup_tests.rs"]
mod tests;

fn normalized_followup_emails(raw: &[String]) -> Vec<String> {
    let mut emails: Vec<String> = Vec::new();
    for value in raw {
        for candidate in crate::address_list::bare_addresses(value) {
            let email = candidate.trim().to_ascii_lowercase();
            if email.len() <= 254
                && !email.contains(char::is_whitespace)
                && email.matches('@').count() == 1
                && email.split('@').all(|part| !part.is_empty())
                && !emails.iter().any(|known| known == &email)
            {
                emails.push(email);
            }
        }
    }
    emails.sort();
    emails.dedup();
    emails
}
