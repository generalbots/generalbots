//! #3213 — deliver each Goals alert to the owner's chat.
//!
//! #3217 stored an `okr_alerts` row (channel `in_app`) and stopped there: the
//! operator saw an API row and a digest, never the alert in the conversation
//! where they work. This consumer is the missing sender.
//!
//! It is deliberately a chat consumer, not a second alert store:
//!
//! * the `okr_alerts` row stays the single record (state, ack, resolve);
//! * delivery is recorded inside the row's `payload`
//!   (`chat_delivered_at`, `chat_session_id`, `chat_delivery_attempts`) so the
//!   `in_app` channel and the API contract are unchanged;
//! * the message is persisted through the session manager and published on the
//!   same run bus every chat turn uses, so an open tab shows it immediately and
//!   a reload replays it from history.
//!
//! The consumer runs on a short timer (the alert pass itself runs every 15
//! minutes); it only reads rows that have not been delivered yet.

use std::sync::Arc;
use std::time::Duration;

use botcore::shared::state::AppState;
use diesel::sql_types::{Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use diesel::{PgConnection, QueryableByName, RunQueryDsl};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::core::bot::runs::bus;
use crate::session_pool::DbPool;

/// How often the delivery pass looks for new alerts.
const TICK_SECS: u64 = 8;
/// Delay before the first pass, so boot work is not competing with delivery.
const INITIAL_DELAY_SECS: u64 = 30;
/// Never retry a row forever after a persistent storage failure.
const MAX_ATTEMPTS: i32 = 3;
/// How many of the owner's conversations receive the live frame.
const OWNER_SESSIONS: i64 = 8;
/// A pass claims at most this many rows; the next tick takes the rest.
const BATCH: i64 = 20;

/// One undelivered alert, joined with the titles the message needs.
#[derive(QueryableByName)]
struct PendingAlert {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    owner_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    bot_id: Uuid,
    #[diesel(sql_type = Text)]
    code: String,
    #[diesel(sql_type = Text)]
    rule_kind: String,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    objective_id: Option<Uuid>,
    #[diesel(sql_type = Jsonb)]
    payload: Value,
    #[diesel(sql_type = Nullable<Text>)]
    objective_title: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    key_result_title: Option<String>,
}

#[derive(QueryableByName)]
struct SessionRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

#[derive(QueryableByName)]
struct BotRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

/// Pending rows: live, owned, and either undelivered or retryable.
const PENDING_ALERTS_SQL: &str = "SELECT a.id, a.owner_id, a.bot_id, a.code, a.rule_kind, \
        a.objective_id, a.payload, \
        o.title AS objective_title, COALESCE(k.title, o.title) AS key_result_title \
   FROM okr_alerts a \
   LEFT JOIN okr_objectives o ON o.id = a.objective_id \
   LEFT JOIN okr_key_results k ON k.id = a.key_result_id \
  WHERE a.state IN ('open', 'acked') \
    AND a.owner_id IS NOT NULL \
    AND a.payload->>'chat_delivered_at' IS NULL \
    AND COALESCE(NULLIF(a.payload->>'chat_delivery_attempts', '')::int, 0) < $1 \
  ORDER BY a.created_at ASC \
  LIMIT $2";

/// The delivery state is additive: the alert row keeps its `in_app` meaning.
const MARK_DELIVERED_SQL: &str = "UPDATE okr_alerts \
     SET payload = jsonb_set( \
             jsonb_set(COALESCE(payload, '{}'::jsonb), '{chat_delivered_at}', \
                       to_jsonb($2::text), true), \
             '{chat_session_id}', to_jsonb($3::text), true), \
         updated_at = $4 \
   WHERE id = $1";

const MARK_FAILED_SQL: &str = "UPDATE okr_alerts \
     SET payload = jsonb_set( \
             jsonb_set(COALESCE(payload, '{}'::jsonb), '{chat_delivery_attempts}', \
                       to_jsonb($2::int), true), \
             '{chat_delivery_error}', to_jsonb($3::text), true) \
   WHERE id = $1";

/// Starts the chat delivery loop once per process.
pub fn spawn(state: Arc<AppState>) {
    use std::sync::Once;
    static STARTED: Once = Once::new();
    STARTED.call_once(move || {
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            log::warn!("goals alert chat consumer not started: no Tokio runtime");
            return;
        };
        handle.spawn(async move {
            tokio::time::sleep(Duration::from_secs(INITIAL_DELAY_SECS)).await;
            loop {
                let state_for_tick = state.clone();
                let result =
                    tokio::task::spawn_blocking(move || run_pending(&state_for_tick)).await;
                match result {
                    Ok(Ok(0)) => {}
                    Ok(Ok(delivered)) => {
                        log::info!("goals alert chat consumer delivered {delivered} alert(s)")
                    }
                    Ok(Err(error)) => {
                        log::warn!("goals alert chat consumer pass failed: {error}")
                    }
                    Err(error) => {
                        log::warn!("goals alert chat consumer task failed: {error}")
                    }
                }
                tokio::time::sleep(Duration::from_secs(TICK_SECS)).await;
            }
        });
    });
}

/// One delivery pass. Returns how many alerts reached a chat.
fn run_pending(state: &Arc<AppState>) -> Result<usize, String> {
    let mut conn = state
        .conn
        .get()
        .map_err(|error| format!("database pool unavailable: {error}"))?;
    let alerts = diesel::sql_query(PENDING_ALERTS_SQL)
        .bind::<diesel::sql_types::Integer, _>(MAX_ATTEMPTS)
        .bind::<diesel::sql_types::BigInt, _>(BATCH)
        .load::<PendingAlert>(&mut conn)
        .map_err(|error| format!("pending alerts query failed: {error}"))?;
    if alerts.is_empty() {
        return Ok(0);
    }

    let mut delivered = 0usize;
    for alert in alerts {
        match deliver_one(state, &mut conn, &alert) {
            Ok(session_id) => {
                mark_delivered(&mut conn, alert.id, session_id)?;
                delivered += 1;
            }
            Err(error) => {
                log::warn!("goals alert {} not delivered to chat: {error}", alert.id);
                mark_failed(&mut conn, alert.id, &alert.payload, &error)?;
            }
        }
    }
    Ok(delivered)
}

/// Persists the message in the owner's newest conversation and publishes the
/// same frame to every open conversation of that owner.
fn deliver_one(
    state: &Arc<AppState>,
    conn: &mut PgConnection,
    alert: &PendingAlert,
) -> Result<Uuid, String> {
    let text = message_text(conn, alert);
    let bot_id = resolve_bot(conn, alert.bot_id)?;
    let sessions = owner_sessions(conn, alert.owner_id, bot_id)?;
    let session_id = match sessions.first().copied() {
        Some(id) => id,
        None => create_owner_session(state, alert.owner_id, bot_id)?,
    };

    state
        .session_manager
        .save_message(session_id, alert.owner_id, 2, &text, 2)
        .map_err(|error| format!("chat transcript write failed: {error}"))?;

    let mut targets = sessions;
    if !targets.contains(&session_id) {
        targets.push(session_id);
    }
    for id in targets {
        publish_frame(bot_id, alert.owner_id, id, &text);
    }
    Ok(session_id)
}

fn publish_frame(bot_id: Uuid, owner_id: Uuid, session_id: Uuid, text: &str) {
    let response = botlib::models::BotResponse::new(
        bot_id.to_string(),
        session_id.to_string(),
        owner_id.to_string(),
        text.to_string(),
        "web",
    );
    let mut frame = match serde_json::to_value(&response) {
        Ok(frame) => frame,
        Err(error) => {
            log::warn!("goals alert frame encode failed: {error}");
            return;
        }
    };
    if let Some(object) = frame.as_object_mut() {
        object.insert("message_id".to_string(), json!(Uuid::new_v4().to_string()));
    }
    bus::bus().publish(&bus::thread_id(session_id), frame);
}

fn message_text(conn: &mut PgConnection, alert: &PendingAlert) -> String {
    let locale = botcore::i18n::locale_for_user(conn, alert.owner_id);
    compose_text(&locale, alert)
}

/// Pure projection used by the pass and its tests.
fn compose_text(locale: &botcore::i18n::Locale, alert: &PendingAlert) -> String {
    let (title, status, link) = alert_fields(alert);
    botcore::i18n::t_args(
        locale,
        "goals-alert-chat",
        &[
            ("title", title.as_str()),
            ("status", status.as_str()),
            ("link", link.as_str()),
        ],
    )
}

/// Title, status and deep link the message names, without touching the
/// catalogue (so the contract stays testable without i18n initialization).
fn alert_fields(alert: &PendingAlert) -> (String, String, String) {
    let title = alert
        .key_result_title
        .as_deref()
        .or(alert.objective_title.as_deref())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(alert.code.as_str())
        .to_string();
    let status = alert
        .payload
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or(alert.rule_kind.as_str())
        .to_string();
    let link = alert
        .objective_id
        .map(|id| format!("gb://goal/{id}"))
        .unwrap_or_default();
    (title, status, link)
}

/// A non-nil bot id from the alert, or the deployment's default bot.
fn resolve_bot(conn: &mut PgConnection, bot_id: Uuid) -> Result<Uuid, String> {
    if bot_id != Uuid::nil() {
        return Ok(bot_id);
    }
    diesel::sql_query("SELECT id FROM bots ORDER BY is_default DESC, created_at ASC LIMIT 1")
        .get_result::<BotRow>(conn)
        .map(|row| row.id)
        .map_err(|error| format!("default bot lookup failed: {error}"))
}

/// The owner's most recent conversations with this bot (or any bot when the
/// alert carries no bot).
fn owner_sessions(
    conn: &mut PgConnection,
    owner_id: Uuid,
    bot_id: Uuid,
) -> Result<Vec<Uuid>, String> {
    let rows = diesel::sql_query(
        "SELECT id FROM user_sessions \
          WHERE user_id = $1 AND bot_id = $2 \
          ORDER BY COALESCE(updated_at, created_at) DESC LIMIT $3",
    )
    .bind::<Text, _>(owner_id.to_string())
    .bind::<SqlUuid, _>(bot_id)
    .bind::<diesel::sql_types::BigInt, _>(OWNER_SESSIONS)
    .load::<SessionRow>(conn)
    .map_err(|error| format!("owner sessions lookup failed: {error}"))?;
    if !rows.is_empty() {
        return Ok(rows.into_iter().map(|row| row.id).collect());
    }
    // A suite user may chat through a different bot than the goals workspace
    // default; deliver to their newest conversation anyway.
    let rows = diesel::sql_query(
        "SELECT id FROM user_sessions WHERE user_id = $1 \
          ORDER BY COALESCE(updated_at, created_at) DESC LIMIT $2",
    )
    .bind::<Text, _>(owner_id.to_string())
    .bind::<diesel::sql_types::BigInt, _>(OWNER_SESSIONS)
    .load::<SessionRow>(conn)
    .map_err(|error| format!("owner sessions lookup failed: {error}"))?;
    Ok(rows.into_iter().map(|row| row.id).collect())
}

fn create_owner_session(
    state: &Arc<AppState>,
    owner_id: Uuid,
    bot_id: Uuid,
) -> Result<Uuid, String> {
    state
        .session_manager
        .get_or_create_user_session(owner_id, bot_id, "Goals alerts")
        .map_err(|error| format!("chat session creation failed: {error}"))?
        .map(|session| session.id)
        .ok_or_else(|| "chat session creation returned no session".to_string())
}

fn mark_delivered(conn: &mut PgConnection, alert_id: Uuid, session_id: Uuid) -> Result<(), String> {
    let now = chrono::Utc::now();
    diesel::sql_query(MARK_DELIVERED_SQL)
        .bind::<SqlUuid, _>(alert_id)
        .bind::<Text, _>(now.to_rfc3339())
        .bind::<Text, _>(session_id.to_string())
        .bind::<Timestamptz, _>(now)
        .execute(conn)
        .map(|_| ())
        .map_err(|error| format!("delivery marker write failed: {error}"))
}

fn mark_failed(
    conn: &mut PgConnection,
    alert_id: Uuid,
    payload: &Value,
    error: &str,
) -> Result<(), String> {
    let attempts = payload
        .get("chat_delivery_attempts")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .saturating_add(1);
    let attempts = i32::try_from(attempts).unwrap_or(MAX_ATTEMPTS);
    diesel::sql_query(MARK_FAILED_SQL)
        .bind::<SqlUuid, _>(alert_id)
        .bind::<diesel::sql_types::Integer, _>(attempts)
        .bind::<Text, _>(error.chars().take(500).collect::<String>())
        .execute(conn)
        .map(|_| ())
        .map_err(|write_error| format!("delivery failure marker write failed: {write_error}"))
}

#[cfg(test)]
#[path = "goals_alert_chat_tests.rs"]
mod tests;
