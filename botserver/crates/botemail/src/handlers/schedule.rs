//! HTTP surface of #3805:
//!
//! * `POST /api/email/schedule` accepts the composer payload plus
//!   `scheduled_at` and stores a job instead of sending now.
//! * `DELETE /api/email/schedule/{id}` cancels a job that has not been claimed.
//!
//! A time in the past or an unparsable instant is refused with `400`, so the
//! message never falls through to an immediate send. The response is JSON in
//! the same `{success, data, message}` envelope the rest of the mail API uses;
//! the composer checks the status and treats `404`/`405`/`501` as "scheduling
//! unavailable".

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;
use std::sync::Arc;
use uuid::Uuid;

use crate::models::{extract_user_from_session, AppState};
use crate::schedule::{
    parse_scheduled_at, NewScheduledEmail, PgScheduleStore, ScheduleReceipt, ScheduleStore,
};
use crate::types::{ApiResponse, SendEmailRequest};

/// The composer payload with the chosen instant on top of it.
///
/// Flattened so the two endpoints stay in lockstep: every field the immediate
/// send accepts (`to`, `cc`, `bcc`, `body`, `is_html`, tracking choices,
/// attachments, reply headers) means the same here.
#[derive(Debug, serde::Deserialize)]
pub struct ScheduleEmailRequest {
    #[serde(flatten)]
    pub message: SendEmailRequest,
    pub scheduled_at: String,
}

/// An error the schedule endpoints can answer with. Internal details are
/// logged, never returned.
pub struct ScheduleError {
    status: StatusCode,
    message: String,
}

impl ScheduleError {
    fn unauthorized() -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            message: "Authentication required".to_string(),
        }
    }

    fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: message.into(),
        }
    }

    fn not_found() -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            message: "Scheduled message is not cancellable".to_string(),
        }
    }

    fn internal(context: &str, error: impl std::fmt::Display) -> Self {
        log::warn!("{context}: {error}");
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: "Could not update the scheduled message".to_string(),
        }
    }
}

impl IntoResponse for ScheduleError {
    fn into_response(self) -> Response {
        // The composer shows this text as the failure detail (plain text, like
        // the rest of the mail API), so an internal database message never
        // reaches the browser.
        (self.status, self.message).into_response()
    }
}

/// `POST /api/email/schedule` — accept a message for a future instant.
pub async fn schedule_email(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(request): Json<ScheduleEmailRequest>,
) -> Result<Json<ApiResponse<ScheduleReceipt>>, ScheduleError> {
    let user_id = extract_user_from_session(&headers).map_err(|_| ScheduleError::unauthorized())?;

    // The instant is validated before anything is written: an old or malformed
    // value must not become a job the poller would send on its next tick.
    let scheduled_at =
        parse_scheduled_at(&request.scheduled_at, Utc::now()).map_err(ScheduleError::bad_request)?;

    let message = request.message;
    let account_id = Uuid::parse_str(message.account_id.trim())
        .map_err(|_| ScheduleError::bad_request("Invalid account ID"))?;
    if message.to.trim().is_empty() {
        return Err(ScheduleError::bad_request(
            "At least one recipient is required",
        ));
    }

    let attachments_json = serde_json::to_string(&message.attachments)
        .map_err(|error| ScheduleError::internal("scheduled mail attachments", error))?;

    let job = NewScheduledEmail {
        user_id,
        account_id,
        to: message.to,
        cc: message.cc,
        bcc: message.bcc,
        subject: message.subject,
        body: message.body,
        is_html: message.is_html,
        attachments_json,
        in_reply_to: message.in_reply_to,
        references: message.references,
        track_opens: message.track_opens,
        tracking_disclosure: message.tracking_disclosure,
        notify_opens: message.notify_opens,
        scheduled_at,
    };

    let state_for_store = state.clone();
    let receipt = tokio::task::spawn_blocking(move || {
        let store = PgScheduleStore::new(state_for_store.pool.clone());
        store.insert(&state_for_store.get_default_bot, &job)
    })
    .await
    .map_err(|error| ScheduleError::internal("scheduled mail insert task", error))?
    .map_err(|error| ScheduleError::internal("scheduled mail insert", error))?;

    // A process that booted before this feature has no poller yet; the first
    // accepted schedule starts it.
    crate::schedule::spawn(state.clone());

    Ok(Json(ApiResponse {
        success: true,
        data: Some(receipt),
        message: Some("Message scheduled".to_string()),
    }))
}

/// `DELETE /api/email/schedule/{id}` — cancel a job that has not been claimed.
pub async fn cancel_scheduled_email(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<ApiResponse<ScheduleReceipt>>, ScheduleError> {
    let user_id = extract_user_from_session(&headers).map_err(|_| ScheduleError::unauthorized())?;
    let id = Uuid::parse_str(id.trim())
        .map_err(|_| ScheduleError::bad_request("Invalid scheduled message ID"))?;

    let pool = state.pool.clone();
    let cancelled = tokio::task::spawn_blocking(move || {
        PgScheduleStore::new(pool).cancel(id, user_id)
    })
    .await
    .map_err(|error| ScheduleError::internal("scheduled mail cancel task", error))?
    .map_err(|error| ScheduleError::internal("scheduled mail cancel", error))?;

    if !cancelled {
        return Err(ScheduleError::not_found());
    }

    Ok(Json(ApiResponse {
        success: true,
        data: Some(ScheduleReceipt {
            id,
            scheduled_at: None,
            status: "cancelled".to_string(),
        }),
        message: Some("Scheduled message cancelled".to_string()),
    }))
}
