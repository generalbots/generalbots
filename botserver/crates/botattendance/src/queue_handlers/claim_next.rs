//! `POST /api/attendance/claim-next` — take the head of the attendant queue.
//!
//! The console used to claim a conversation by sending its id to
//! `/api/attendance/assign`, which leaves two windows open: another attendant
//! can take the same id between the read and the write, and the ordering the
//! console rendered is not the ordering the server used. This handler owns one
//! atomic decision instead:
//!
//! * it locks the waiting rows in one transaction, so two attendants can never
//!   receive the same conversation;
//! * it orders them exactly like `list_queue` (priority first, then longest
//!   wait), so claiming never reorders the queue;
//! * it writes only assignment fields, leaving `transfer_requested_at`,
//!   `transfer_priority` and `priority` untouched — the customer keeps the
//!   position and wait time already shown to everyone;
//! * it answers explicit `claimed`, `empty`, `denied` and `unavailable`
//!   states instead of a generic failure.

use super::*;
use diesel::dsl::sql;
use diesel::sql_types::Bool;
use diesel::Connection;
use serde::Deserialize;

/// Body of `POST /api/attendance/claim-next`.
#[derive(Debug, Clone, Deserialize)]
pub struct ClaimNextRequest {
    /// UUID or directory id of the attendant taking the head of the queue.
    pub attendant_id: String,
}

/// What happened to one claim attempt.
#[derive(Debug)]
enum ClaimOutcome {
    /// The head of the queue is now assigned to the caller.
    Claimed {
        session_id: Uuid,
        bot_id: Uuid,
        position: usize,
        waited_seconds: i64,
        assigned_at: chrono::DateTime<Utc>,
    },
    /// Nothing is waiting (or everything waiting was already taken).
    Empty,
    /// The row changed between the lock and the write.
    Conflict,
}

/// Errors that must survive the blocking closure as distinct states.
#[derive(Debug)]
enum ClaimError {
    Denied,
    Unavailable(String),
    Database(diesel::result::Error),
}

impl From<diesel::result::Error> for ClaimError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Database(error)
    }
}

/// SQL guards mirroring [`is_claimable`] so the lock only covers live rows.
const UNASSIGNED_SQL: &str = "COALESCE(context_data->>'assigned_to', '') = ''";
const OPEN_STATUS_SQL: &str =
    "COALESCE(context_data->>'status', 'queued') NOT IN ('resolved', 'closed', 'abandoned')";

/// The priority the console renders for a session.
fn priority_of(context: &serde_json::Value) -> i32 {
    context
        .get("transfer_priority")
        .or_else(|| context.get("priority"))
        .and_then(|value| value.as_i64())
        .unwrap_or(1)
        .clamp(0, 3) as i32
}

/// The instant the customer entered the queue, falling back to the session
/// timestamp for rows written before `transfer_requested_at` existed.
fn requested_at(
    context: &serde_json::Value,
    fallback: chrono::DateTime<Utc>,
) -> chrono::DateTime<Utc> {
    context
        .get("transfer_requested_at")
        .and_then(|value| value.as_str())
        .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
        .map(|value| value.with_timezone(&Utc))
        .unwrap_or(fallback)
}

fn waited_seconds(context: &serde_json::Value, fallback: chrono::DateTime<Utc>) -> i64 {
    (Utc::now() - requested_at(context, fallback))
        .num_seconds()
        .max(0)
}

/// A conversation is claimable only while it still needs a human and nobody
/// owns it. The SQL filter is deliberately broad (JSON predicates are cheaper
/// with `contains`); this is the authoritative check applied after the lock.
fn is_claimable(context: &serde_json::Value) -> bool {
    super::list_queue::needs_human(context)
        && super::list_queue::assigned_agent(context).is_none()
        && !matches!(
            context
                .get("status")
                .and_then(|value| value.as_str())
                .unwrap_or("queued"),
            "resolved" | "closed" | "abandoned"
        )
}

/// Queue order, identical to the console: higher priority first, then the
/// longest wait, then a stable tie-breaker so two readers never disagree.
fn older_first(left: &UserSession, right: &UserSession) -> std::cmp::Ordering {
    priority_of(&right.context_data)
        .cmp(&priority_of(&left.context_data))
        .then_with(|| {
            requested_at(&left.context_data, left.updated_at)
                .cmp(&requested_at(&right.context_data, right.updated_at))
        })
        .then_with(|| left.updated_at.cmp(&right.updated_at))
        .then_with(|| left.id.cmp(&right.id))
}

fn claim_in_transaction(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    agent: &crate::queue_types::AttendantAgent,
) -> Result<ClaimOutcome, ClaimError> {
    let agent_id = agent.agent_id;
    let agent_name = agent.name.clone();

    conn.transaction::<ClaimOutcome, ClaimError, _>(|tx| {
        // `list_queue` only scopes by branch when the resolver returns a real
        // branch; the claim must see the same rows the console showed.
        let mut candidates: Vec<UserSession> = if branch == Uuid::nil() {
            user_sessions::table
                .filter(
                    user_sessions::context_data.contains(serde_json::json!({"needs_human": true})),
                )
                .filter(sql::<Bool>(UNASSIGNED_SQL))
                .filter(sql::<Bool>(OPEN_STATUS_SQL))
                .order(user_sessions::updated_at.desc())
                .then_order_by(user_sessions::id.asc())
                .for_update()
                .load(tx)?
        } else {
            user_sessions::table
                .filter(
                    user_sessions::context_data.contains(serde_json::json!({"needs_human": true})),
                )
                .filter(user_sessions::branch_id.eq(branch))
                .filter(sql::<Bool>(UNASSIGNED_SQL))
                .filter(sql::<Bool>(OPEN_STATUS_SQL))
                .order(user_sessions::updated_at.desc())
                .then_order_by(user_sessions::id.asc())
                .for_update()
                .load(tx)?
        };

        candidates.retain(|session| is_claimable(&session.context_data));
        candidates.sort_by(older_first);

        let Some((position, session)) = candidates.into_iter().enumerate().next() else {
            return Ok(ClaimOutcome::Empty);
        };

        let now = Utc::now();
        let waited = waited_seconds(&session.context_data, session.updated_at);
        let mut context = session.context_data.clone();
        context["assigned_to"] = serde_json::json!(agent_id.to_string());
        context["assigned_to_name"] = serde_json::json!(agent_name);
        context["assigned_at"] = serde_json::json!(now.to_rfc3339());
        context["status"] = serde_json::json!("assigned");
        context["claim_source"] = serde_json::json!("claim_next");
        context["queue_position_at_claim"] = serde_json::json!(position + 1);
        context["waited_seconds_at_claim"] = serde_json::json!(waited);
        // `transfer_requested_at`, `transfer_priority` and `priority` stay
        // exactly as the queue rendered them: the customer keeps their place.

        // The lock above already serialises writers, but the predicate keeps
        // the write safe if the query plan ever stops taking the lock.
        let updated = diesel::update(
            user_sessions::table
                .filter(user_sessions::id.eq(session.id))
                .filter(sql::<Bool>("(context_data->>'assigned_to') IS NULL")),
        )
        .set((
            user_sessions::context_data.eq(&context),
            user_sessions::updated_at.eq(now),
        ))
        .execute(tx)?;

        if updated == 0 {
            return Ok(ClaimOutcome::Conflict);
        }

        Ok(ClaimOutcome::Claimed {
            session_id: session.id,
            bot_id: session.bot_id,
            position: position + 1,
            waited_seconds: waited,
            assigned_at: now,
        })
    })
}

/// `POST /api/attendance/claim-next` — the caller receives the head of the
/// queue, atomically, without disturbing the position of the others.
pub async fn claim_next_conversation(
    State(config): State<Arc<AttendanceConfig>>,
    headers: HeaderMap,
    Json(request): Json<ClaimNextRequest>,
) -> impl IntoResponse {
    let locale = locale_from_headers(&headers);

    let Some(agent_id) = super::agents::normalize_agent_id(&request.attendant_id) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "code": "ATTENDANT_ID_INVALID",
                "message": botlib::i18n::get(&locale, "error-attendance-attendant-id-required"),
            })),
        );
    };

    let result = tokio::task::spawn_blocking({
        let pool = config.pool.clone();
        let get_default_bot = config.get_default_bot.clone();
        move || {
            let mut conn = pool.get().map_err(|e| {
                ClaimError::Unavailable(format!("connection pool unavailable: {e}"))
            })?;
            let branch = get_default_bot(&mut conn);
            let agent =
                super::joined_agent(&mut conn, branch, agent_id).ok_or(ClaimError::Denied)?;
            let outcome = claim_in_transaction(&mut conn, branch, &agent)?;
            if let ClaimOutcome::Claimed {
                bot_id,
                session_id,
                position,
                ..
            } = &outcome
            {
                crate::webhooks::emit_webhook_event(
                    &mut conn,
                    *bot_id,
                    "session.assigned",
                    serde_json::json!({
                        "session_id": session_id,
                        "attendant_id": agent_id,
                        "source": "claim_next",
                        "queue_position": position,
                        "assigned_at": Utc::now().to_rfc3339()
                    }),
                );
            }
            Ok::<ClaimOutcome, ClaimError>(outcome)
        }
    })
    .await;

    match result {
        Ok(Ok(ClaimOutcome::Claimed {
            session_id,
            position,
            waited_seconds,
            assigned_at,
            ..
        })) => {
            crate::events::queue_update(&session_id.to_string());
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "status": "claimed",
                    "session_id": session_id,
                    "attendant_id": agent_id,
                    "queue_position": position,
                    "waiting_time_seconds": waited_seconds,
                    "assigned_at": assigned_at.to_rfc3339()
                })),
            )
        }
        Ok(Ok(ClaimOutcome::Empty)) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "status": "empty",
                "code": "QUEUE_EMPTY",
                "message": botlib::i18n::get(&locale, "error-attendance-queue-empty")
            })),
        ),
        Ok(Ok(ClaimOutcome::Conflict)) => {
            crate::events::publish(serde_json::json!({
                "type": "queue_update",
                "reason": "claim_conflict",
                "timestamp": Utc::now().to_rfc3339(),
            }));
            api_error(
                &locale,
                StatusCode::CONFLICT,
                "error-attendance-already-claimed",
            )
        }
        Ok(Err(ClaimError::Denied)) => api_error(
            &locale,
            StatusCode::FORBIDDEN,
            "error-attendance-join-required",
        ),
        Ok(Err(ClaimError::Unavailable(e))) => {
            log::warn!("claim_next unavailable: {e}");
            api_error(
                &locale,
                StatusCode::SERVICE_UNAVAILABLE,
                "error-attendance-unavailable",
            )
        }
        Ok(Err(ClaimError::Database(e))) => {
            log::error!("claim_next database error: {e}");
            api_error(
                &locale,
                StatusCode::SERVICE_UNAVAILABLE,
                "error-attendance-unavailable",
            )
        }
        Err(e) => {
            log::error!("claim_next task failed: {e}");
            api_error(
                &locale,
                StatusCode::SERVICE_UNAVAILABLE,
                "error-attendance-unavailable",
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(context: serde_json::Value, updated_at: chrono::DateTime<Utc>) -> UserSession {
        UserSession {
            id: Uuid::new_v4(),
            user_id: String::new(),
            bot_id: Uuid::nil(),
            title: String::new(),
            answer_mode: 0,
            context_data: context,
            current_tool: None,
            message_count: 0,
            total_tokens: 0,
            created_at: updated_at,
            updated_at,
            last_activity: updated_at,
            tenant_id: None,
            active_email_account_id: None,
            branch_id: Uuid::nil(),
            session_id: None,
            data: None,
            expires_at: None,
            locked: false,
            lock_pin_hash: None,
        }
    }

    fn waiting(priority: i32, requested_at: &str) -> serde_json::Value {
        serde_json::json!({
            "needs_human": true,
            "status": "queued",
            "transfer_priority": priority,
            "transfer_requested_at": requested_at
        })
    }

    #[test]
    fn an_assigned_conversation_is_not_claimable() {
        let mut context = waiting(1, "2026-01-01T00:00:00Z");
        assert!(is_claimable(&context));
        context["assigned_to"] = serde_json::json!(Uuid::new_v4().to_string());
        assert!(!is_claimable(&context));
    }

    #[test]
    fn resolved_and_abandoned_rows_never_return_to_the_queue() {
        for status in ["resolved", "closed", "abandoned"] {
            let mut context = waiting(1, "2026-01-01T00:00:00Z");
            context["status"] = serde_json::json!(status);
            assert!(!is_claimable(&context), "{status} must stay terminal");
        }
    }

    #[test]
    fn the_queue_order_is_priority_then_longest_wait() {
        let now = Utc::now();
        let low = session(waiting(1, "2026-01-01T00:00:00Z"), now);
        let high = session(waiting(3, "2026-01-02T00:00:00Z"), now);
        let older = session(waiting(1, "2025-12-01T00:00:00Z"), now);
        let mut rows = vec![low, high, older.clone()];
        rows.sort_by(older_first);
        assert_eq!(rows[0].id, high.id);
        assert_eq!(rows[1].id, older.id);
    }

    #[test]
    fn priority_is_clamped_like_the_console_renders_it() {
        let mut context = waiting(9, "2026-01-01T00:00:00Z");
        assert_eq!(priority_of(&context), 3);
        context["priority"] = serde_json::json!(-2);
        if let Some(map) = context.as_object_mut() {
            map.remove("transfer_priority");
        }
        assert_eq!(priority_of(&context), 0);
    }

    #[test]
    fn wait_time_never_goes_negative() {
        let future = (Utc::now() + chrono::Duration::minutes(1)).to_rfc3339();
        let context = waiting(1, &future);
        assert_eq!(waited_seconds(&context, Utc::now()), 0);
    }
}
