//! Waiting room for room calls (#3151).
//!
//! A guest (non-member with a signed link) or a member held by an
//! invite/waiting-room policy knocks and waits. Exactly one row exists per
//! (call, user): knocking again refreshes the pending request instead of
//! stacking duplicates, and an admitted person is never re-queued. Only a call
//! host may admit or deny, and only while the request is still `waiting`.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Nullable, Text, Timestamptz, Uuid as DieselUuid};
use uuid::Uuid;

use crate::conversation_errors::ConversationError;
use crate::conversation_store::DbPool;

use super::store::internal;
use super::types::{CallRole, WaitingRequestView};

#[derive(QueryableByName)]
struct WaitingRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    user_id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    display_name: Option<String>,
    #[diesel(sql_type = Text)]
    role: String,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Timestamptz)]
    requested_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    decided_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    decided_by: Option<Uuid>,
}

const WAITING_COLUMNS: &str = "id, user_id, display_name, role, status, requested_at, \
                               decided_at, decided_by";

impl From<WaitingRow> for WaitingRequestView {
    fn from(row: WaitingRow) -> Self {
        Self {
            id: row.id,
            user_id: row.user_id,
            display_name: row.display_name,
            role: row.role,
            status: row.status,
            requested_at: row.requested_at,
            decided_at: row.decided_at,
            decided_by: row.decided_by,
        }
    }
}

/// Queues the caller, or returns the request already pending/admitted.
pub async fn knock(
    pool: &DbPool,
    conversation_id: Uuid,
    call_id: Uuid,
    user_id: Uuid,
    role: CallRole,
    display_name: Option<&str>,
) -> Result<WaitingRequestView, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    let request_id = Uuid::new_v4();
    let display_name = display_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| name.chars().take(255).collect::<String>());

    let inserted = sql_query(format!(
        "INSERT INTO meet_call_waiting
            (id, call_id, conversation_id, user_id, display_name, role, status, requested_at)
         VALUES ($1, $2, $3, $4, $5, $6, 'waiting', NOW())
         ON CONFLICT (call_id, user_id) DO UPDATE
            SET status = 'waiting', display_name = COALESCE(EXCLUDED.display_name, meet_call_waiting.display_name),
                role = EXCLUDED.role, requested_at = NOW(), decided_at = NULL, decided_by = NULL
          WHERE meet_call_waiting.status IN ('denied', 'cancelled')
         RETURNING {WAITING_COLUMNS}"
    ))
    .bind::<DieselUuid, _>(request_id)
    .bind::<DieselUuid, _>(call_id)
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .bind::<Nullable<Text>, _>(display_name.as_deref())
    .bind::<Text, _>(role.as_str())
    .get_result::<WaitingRow>(&mut conn)
    .optional()
    .map_err(internal)?;

    if let Some(row) = inserted {
        return Ok(row.into());
    }

    // The conflict target existed and was not replaced (still waiting or
    // already admitted): one row per request means we report that row.
    sql_query(format!(
        "SELECT {WAITING_COLUMNS} FROM meet_call_waiting
          WHERE call_id = $1 AND user_id = $2"
    ))
    .bind::<DieselUuid, _>(call_id)
    .bind::<DieselUuid, _>(user_id)
    .get_result::<WaitingRow>(&mut conn)
    .optional()
    .map_err(internal)?
    .map(WaitingRequestView::from)
    .ok_or(ConversationError::WaitingRequestUnknown)
}

/// Current status of one request, used to explain a lost decision race.
fn request_status(
    conn: &mut PgConnection,
    request_id: Uuid,
    call_id: Uuid,
) -> Result<Option<String>, ConversationError> {
    #[derive(QueryableByName)]
    struct StatusRow {
        #[diesel(sql_type = Text)]
        status: String,
    }
    sql_query("SELECT status FROM meet_call_waiting WHERE id = $1 AND call_id = $2")
        .bind::<DieselUuid, _>(request_id)
        .bind::<DieselUuid, _>(call_id)
        .get_result::<StatusRow>(conn)
        .optional()
        .map(|row| row.map(|row| row.status))
        .map_err(internal)
}

/// Pending requests of a call, oldest first.
pub async fn list(
    pool: &DbPool,
    call_id: Uuid,
    pending_only: bool,
) -> Result<Vec<WaitingRequestView>, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    let clause = if pending_only {
        "AND status = 'waiting'"
    } else {
        ""
    };
    let rows: Vec<WaitingRow> = sql_query(format!(
        "SELECT {WAITING_COLUMNS} FROM meet_call_waiting
          WHERE call_id = $1 {clause} ORDER BY requested_at LIMIT 200"
    ))
    .bind::<DieselUuid, _>(call_id)
    .get_results(&mut conn)
    .map_err(internal)?;
    Ok(rows.into_iter().map(WaitingRequestView::from).collect())
}

/// Why a decision could not be applied to a request in `current` state.
///
/// The UPDATE only ever moves a `waiting` row, so a request that is missing or
/// already decided answers the same typed "unknown request" instead of
/// silently changing a past decision.
pub fn refusal_for(current: Option<&str>) -> ConversationError {
    match current {
        // The row is still waiting; the update lost a race that must not be
        // reported as a user error.
        Some("waiting") => ConversationError::Internal,
        _ => ConversationError::WaitingRequestUnknown,
    }
}

/// Admits or denies one pending request. `admit` also joins the person.
pub async fn decide(
    pool: &DbPool,
    conversation_id: Uuid,
    call_id: Uuid,
    request_id: Uuid,
    moderator_id: Uuid,
    admit: bool,
) -> Result<WaitingRequestView, ConversationError> {
    let status = if admit { "admitted" } else { "denied" };
    let mut conn = pool.get().map_err(internal)?;
    let row = sql_query(format!(
        "UPDATE meet_call_waiting
            SET status = $3, decided_at = NOW(), decided_by = $4
          WHERE id = $1 AND call_id = $2 AND status = 'waiting'
         RETURNING {WAITING_COLUMNS}"
    ))
    .bind::<DieselUuid, _>(request_id)
    .bind::<DieselUuid, _>(call_id)
    .bind::<Text, _>(status)
    .bind::<DieselUuid, _>(moderator_id)
    .get_result::<WaitingRow>(&mut conn)
    .optional()
    .map_err(internal)?;

    let Some(row) = row else {
        let current = request_status(&mut conn, request_id, call_id)?;
        return Err(refusal_for(current.as_deref()));
    };

    if admit {
        sql_query(
            "INSERT INTO meet_call_participants
                (call_id, conversation_id, user_id, role, status, joined_at)
             VALUES ($1, $2, $3, $4, 'joined', NOW())
             ON CONFLICT (call_id, user_id)
             DO UPDATE SET status = 'joined', role = EXCLUDED.role, left_at = NULL",
        )
        .bind::<DieselUuid, _>(call_id)
        .bind::<DieselUuid, _>(conversation_id)
        .bind::<DieselUuid, _>(row.user_id)
        .bind::<Text, _>(&row.role)
        .execute(&mut conn)
        .map_err(internal)?;
    }

    let outcome = if admit { "admitted" } else { "denied" };
    log::info!("meet calls: waiting request {request_id} in call {call_id} {outcome}");
    Ok(row.into())
}

#[cfg(test)]
mod tests {
    use super::refusal_for;
    use crate::conversation_errors::ConversationError;

    #[test]
    fn a_decided_request_cannot_be_decided_again() {
        assert_eq!(
            refusal_for(Some("admitted")),
            ConversationError::WaitingRequestUnknown
        );
        assert_eq!(
            refusal_for(Some("denied")),
            ConversationError::WaitingRequestUnknown
        );
        assert_eq!(refusal_for(None), ConversationError::WaitingRequestUnknown);
    }

    #[test]
    fn a_still_waiting_row_is_never_reported_as_unknown() {
        assert_ne!(
            refusal_for(Some("waiting")),
            ConversationError::WaitingRequestUnknown
        );
        assert_eq!(refusal_for(Some("waiting")), ConversationError::Internal);
    }
}
