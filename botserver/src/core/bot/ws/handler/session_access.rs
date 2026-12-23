use diesel::RunQueryDsl;
use uuid::Uuid;

/// Bind a client-supplied session UUID to its owner and bot before the upgrade
/// (GHSA-g7r5).
///
/// A session UUID is a capability to a conversation: without this check any
/// caller could join another user's live run, replay its history or reuse its
/// tool associations on another bot. A session this process has never seen is a
/// new conversation and is allowed. An authenticated caller may adopt a session
/// that was created anonymously; every other mismatch is refused.
pub(super) async fn authorize_ws_session(
    state: &botcore::shared::state::AppState,
    session_id: Uuid,
    user_id: Uuid,
    bot_uuid: Uuid,
) -> bool {
    let Ok(mut conn) = state.conn.get() else {
        return false;
    };

    #[derive(diesel::QueryableByName)]
    struct SessionRow {
        #[diesel(sql_type = diesel::sql_types::Varchar)]
        user_id: String,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        bot_id: Uuid,
    }
    let stored =
        diesel::sql_query("SELECT user_id, bot_id FROM user_sessions WHERE id = $1 LIMIT 1")
            .bind::<diesel::sql_types::Uuid, _>(session_id)
            .get_result::<SessionRow>(&mut conn);

    let stored = match stored {
        Ok(row) => row,
        Err(diesel::result::Error::NotFound) => return true,
        Err(error) => {
            log::warn!("WS: session lookup failed: {error}");
            return false;
        }
    };

    if stored.bot_id != bot_uuid {
        botlog::safe_warn!("WS: rejected session with mismatched bot");
        return false;
    }
    if stored.user_id == user_id.to_string() {
        return true;
    }

    let Ok(owner) = Uuid::parse_str(&stored.user_id) else {
        return false;
    };
    // Check the exact guest marker and original binding in the UPDATE. If
    // another login claimed the row meanwhile, the WHERE clause no longer
    // matches. A failed user lookup must never be treated as proof of guest status.
    let guest = crate::security::user_role::guest_session_uuid(session_id);
    let legacy_guest = crate::security::user_role::derive_stable_user_uuid("");
    let derived_guest = owner == guest || owner == legacy_guest;
    let placeholder = format!("guest_{:08x}@anonymous.local", owner.as_fields().0);
    let result = diesel::sql_query(
        "UPDATE user_sessions AS s SET user_id = $1, updated_at = NOW()
         WHERE s.id = $2 AND s.bot_id = $3 AND s.user_id = $4
           AND (EXISTS (SELECT 1 FROM users WHERE id = $5 AND lower(email) = $6)
                OR ($7 AND NOT EXISTS (SELECT 1 FROM users WHERE id = $5)))",
    )
    .bind::<diesel::sql_types::Text, _>(user_id.to_string())
    .bind::<diesel::sql_types::Uuid, _>(session_id)
    .bind::<diesel::sql_types::Uuid, _>(bot_uuid)
    .bind::<diesel::sql_types::Text, _>(&stored.user_id)
    .bind::<diesel::sql_types::Uuid, _>(owner)
    .bind::<diesel::sql_types::Text, _>(placeholder)
    .bind::<diesel::sql_types::Bool, _>(derived_guest)
    .execute(&mut conn);
    match result {
        Ok(1) => true,
        Ok(_) => false,
        Err(error) => {
            log::warn!("WS: guest session claim failed: {error}");
            false
        }
    }
}
