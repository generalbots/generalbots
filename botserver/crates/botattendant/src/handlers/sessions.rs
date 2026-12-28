use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::Utc;
use diesel::prelude::*;
use diesel::OptionalExtension;

use std::sync::Arc;
use uuid::Uuid;

use crate::handlers::{db_conn, resolve_branch};
use crate::models::*;
use crate::schema::*;

const MAX_SESSION_TAGS: usize = 20;
const MAX_TAG_CHARS: usize = 100;

#[derive(Debug)]
enum TransferError {
    Http(StatusCode, String),
    Db(diesel::result::Error),
}

impl From<diesel::result::Error> for TransferError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Db(error)
    }
}

impl TransferError {
    fn into_http(self) -> (StatusCode, String) {
        match self {
            Self::Http(status, message) => (status, message),
            Self::Db(error) => (StatusCode::INTERNAL_SERVER_ERROR, format!("Database error: {error}")),
        }
    }
}

fn transfer_http(status: StatusCode, message: impl Into<String>) -> TransferError {
    TransferError::Http(status, message.into())
}

pub async fn transfer_session(
    State(config): State<Arc<crate::AttendantConfig>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<TransferSessionRequest>,
) -> Result<Json<AttendantSession>, (StatusCode, String)> {
    let mut conn = db_conn!(config);
    let branch_id = resolve_branch(&config, &headers, &mut conn);
    let target = crate::lifecycle::transfer_target(req.to_agent_id, req.to_queue_id);
    let audit_only = req.audit_only.unwrap_or(false);
    if audit_only && !matches!(target, crate::lifecycle::TransferTarget::Unrouted) {
        return Err((
            StatusCode::BAD_REQUEST,
            "audit_only notes cannot include a transfer destination".to_string(),
        ));
    }
    if matches!(target, crate::lifecycle::TransferTarget::Unrouted) && !audit_only {
        return Err((
            StatusCode::BAD_REQUEST,
            "A transfer needs to_agent_id, to_queue_id, or audit_only: true".to_string(),
        ));
    }
    let now = Utc::now();
    let saved = conn
        .transaction::<AttendantSession, TransferError, _>(|tx| {
            let session: Option<AttendantSession> = attendant_sessions::table
                .filter(attendant_sessions::id.eq(id))
                .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
                .for_update()
                .first(tx)
                .optional()?;
            let Some(session) = session else {
                return Err(transfer_http(
                    StatusCode::NOT_FOUND,
                    "Session not found",
                ));
            };

            let current_owner = crate::lifecycle::owner_label(session.agent_id, session.queue_id);
            // Idempotent repeat: when the destination already owns the
            // session, return it without appending history or counting again.
            let already_destined = crate::lifecycle::transfer_is_noop(
                target,
                session.agent_id,
                session.queue_id,
                session.status.as_str(),
            );
            if already_destined && !audit_only {
                return Ok(session);
            }

            if !audit_only && !crate::lifecycle::accepts_work(&session.status) {
                return Err(transfer_http(
                    StatusCode::CONFLICT,
                    format!("Session {id} has ended and cannot be transferred; current owner is {current_owner}"),
                ));
            }
            if !audit_only {
                if let Some(expected_from) = req.from_agent_id {
                    if session.agent_id != Some(expected_from) {
                        return Err(transfer_http(
                            StatusCode::CONFLICT,
                            format!("Session {id} owner changed before the transfer; current owner is {current_owner}"),
                        ));
                    }
                }
                if let Some(expected_count) = req.expected_transfer_count {
                    if session.transfer_count != expected_count {
                        return Err(transfer_http(
                            StatusCode::CONFLICT,
                            format!("Session {id} transfer count changed before the transfer; current owner is {current_owner}"),
                        ));
                    }
                }
            }

            let transfer = SessionTransfer {
                id: Uuid::new_v4(),
                session_id: id,
                from_agent_id: session.agent_id,
                to_agent_id: req.to_agent_id,
                to_queue_id: req.to_queue_id,
                reason: req.reason.clone(),
                notes: req.notes.clone(),
                audit_only,
                created_at: now,
            };

            if !audit_only {
                let next_count = session.transfer_count.saturating_add(1);
                let updated_rows = match target {
                    crate::lifecycle::TransferTarget::Agent(to_agent_id) => {
                        diesel::update(
                            attendant_sessions::table
                                .filter(attendant_sessions::id.eq(id))
                                .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
                                .filter(attendant_sessions::status.eq(session.status.as_str()))
                                .filter(
                                    attendant_sessions::transfer_count.eq(session.transfer_count),
                                ),
                        )
                        .set((
                            attendant_sessions::agent_id.eq(Some(to_agent_id)),
                            attendant_sessions::status
                                .eq(crate::lifecycle::SessionStatus::Active.as_str()),
                            attendant_sessions::transfer_count.eq(next_count),
                        ))
                        .execute(tx)?
                    }
                    crate::lifecycle::TransferTarget::Queue(to_queue_id) => {
                        diesel::update(
                            attendant_sessions::table
                                .filter(attendant_sessions::id.eq(id))
                                .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
                                .filter(attendant_sessions::status.eq(session.status.as_str()))
                                .filter(
                                    attendant_sessions::transfer_count.eq(session.transfer_count),
                                ),
                        )
                        .set((
                            attendant_sessions::agent_id.eq(None::<Uuid>),
                            attendant_sessions::queue_id.eq(Some(to_queue_id)),
                            attendant_sessions::status
                                .eq(crate::lifecycle::SessionStatus::Waiting.as_str()),
                            attendant_sessions::transfer_count.eq(next_count),
                        ))
                        .execute(tx)?
                    }
                    crate::lifecycle::TransferTarget::Unrouted => 0,
                };
                if updated_rows != 1 {
                    return Err(transfer_http(
                        StatusCode::CONFLICT,
                        format!("Session {id} changed while it was being transferred; current owner is {current_owner}"),
                    ));
                }
            }

            diesel::insert_into(attendant_transfers::table)
                .values(&transfer)
                .execute(tx)?;

            let updated: AttendantSession = attendant_sessions::table
                .filter(attendant_sessions::id.eq(id))
                .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
                .first(tx)?;
            Ok(updated)
        })
        .map_err(TransferError::into_http)?;
    Ok(Json(saved))
}

pub async fn end_session(
    State(config): State<Arc<crate::AttendantConfig>>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(req): Json<EndSessionRequest>,
) -> Result<Json<AttendantSession>, (StatusCode, String)> {
    let mut conn = db_conn!(config);
    let branch_id = resolve_branch(&config, &headers, &mut conn);
    let now = Utc::now();

    let session: AttendantSession = attendant_sessions::table
        .filter(attendant_sessions::id.eq(id))
        .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Session not found".to_string()))?;

    // Ending is terminal and idempotent: a repeated receipt returns the row
    // unchanged instead of rewriting timings or duplicating wrap-up history.
    if !crate::lifecycle::accepts_work(&session.status) {
        return Ok(Json(session));
    }

    let notes = req
        .notes
        .as_ref()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let wrap_up_code = match req
        .wrap_up_code
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(code) => {
            let found: Option<WrapUpCode> = attendant_wrap_up_codes::table
                .filter(attendant_wrap_up_codes::branch_id.eq(Some(branch_id)))
                .filter(attendant_wrap_up_codes::is_active.eq(true))
                .filter(attendant_wrap_up_codes::code.eq(code))
                .first(&mut conn)
                .optional()
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;
            let Some(found) = found else {
                return Err((StatusCode::BAD_REQUEST, "Unknown wrap-up code".to_string()));
            };
            Some(found)
        }
        None => None,
    };
    if let Some(code) = wrap_up_code.as_ref() {
        if code.requires_notes && notes.is_none() {
            return Err((
                StatusCode::BAD_REQUEST,
                "Wrap-up code requires notes".to_string(),
            ));
        }
    }
    let follow_up_required = req.follow_up_required.unwrap_or(false);
    let follow_up_date = match req
        .follow_up_date
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(raw) => Some(
            chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d").map_err(|_| {
                (
                    StatusCode::BAD_REQUEST,
                    "Follow-up date must be YYYY-MM-DD".to_string(),
                )
            })?,
        ),
        None => None,
    };
    if !crate::lifecycle::follow_up_has_required_date(follow_up_required, follow_up_date) {
        return Err((
            StatusCode::BAD_REQUEST,
            "A follow-up date is required when follow-up is enabled".to_string(),
        ));
    }

    let handle_time = crate::lifecycle::handle_seconds(session.assigned_at, now);
    diesel::update(
        attendant_sessions::table
            .filter(attendant_sessions::id.eq(id))
            .filter(attendant_sessions::branch_id.eq(Some(branch_id))),
    )
    .set((
        attendant_sessions::status.eq(crate::lifecycle::SessionStatus::Ended.as_str()),
        attendant_sessions::ended_at.eq(Some(now)),
        attendant_sessions::handle_time_seconds.eq(handle_time),
        attendant_sessions::notes.eq(notes.clone().or_else(|| session.notes.clone())),
    ))
    .execute(&mut conn)
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;

    if wrap_up_code.is_some() || notes.is_some() || follow_up_required || follow_up_date.is_some() {
        let created_by = botsecurity_core::tenant::user_id_from_request(&headers)
            .and_then(|raw| Uuid::parse_str(&raw).ok());
        let row = SessionWrapUp {
            id: Uuid::new_v4(),
            session_id: id,
            wrap_up_code_id: wrap_up_code.as_ref().map(|code| code.id),
            notes: notes.clone(),
            follow_up_required,
            follow_up_date,
            created_by,
            created_at: now,
        };
        diesel::insert_into(attendant_session_wrap_up::table)
            .values(&row)
            .on_conflict(attendant_session_wrap_up::session_id)
            .do_update()
            .set((
                attendant_session_wrap_up::wrap_up_code_id.eq(row.wrap_up_code_id),
                attendant_session_wrap_up::notes.eq(notes),
                attendant_session_wrap_up::follow_up_required.eq(follow_up_required),
                attendant_session_wrap_up::follow_up_date.eq(follow_up_date),
                attendant_session_wrap_up::created_by.eq(created_by),
                attendant_session_wrap_up::created_at.eq(now),
            ))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Wrap-up error: {e}")))?;
    }

    let updated: AttendantSession = attendant_sessions::table
        .filter(attendant_sessions::id.eq(id))
        .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Session not found".to_string()))?;

    Ok(Json(updated))
}
