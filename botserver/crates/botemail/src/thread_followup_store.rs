use super::*;
use diesel::prelude::*;

pub(super) fn payload_of(request: &FollowUpRequest, participants: &[String]) -> String {
    let mut value = serde_json::json!({
        "title": request.title.as_deref().unwrap_or(""),
        "note": request.note.as_deref().unwrap_or(""),
        "start": request.start.as_deref().unwrap_or(""),
        "end": request.end.as_deref().unwrap_or(""),
        "attachments": request.attachments,
    });
    if !participants.is_empty() {
        if let Some(object) = value.as_object_mut() {
            object.insert(
                "participants".to_string(),
                serde_json::json!(participants),
            );
        }
    }
    if let Some(calendar_id) = request
        .calendar_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if let Some(object) = value.as_object_mut() {
            object.insert(
                "calendar_id".to_string(),
                serde_json::json!(calendar_id),
            );
        }
    }
    value.to_string()
}

pub(super) fn prepare(
    conn: &mut PgConnection,
    user_id: Uuid,
    thread_id: Uuid,
    account_id: Uuid,
    action: FollowUp,
    key: &str,
    payload: &str,
) -> Result<(Uuid, String, bool), String> {
    #[derive(QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        cnt: i64,
    }
    let existing: i64 = match diesel::sql_query(
        "SELECT COUNT(*) AS cnt FROM mail_thread_actions \
         WHERE thread_id = $1 AND action_type = $2 AND idempotency_key = $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(thread_id)
    .bind::<diesel::sql_types::Text, _>(action.as_str())
    .bind::<diesel::sql_types::Text, _>(key)
    .get_result::<CountRow>(conn)
    {
        Ok(row) => row.cnt,
        Err(error) => {
            log::warn!("Follow-up idempotency lookup failed: {error}");
            0
        }
    };
    diesel::sql_query(
        "INSERT INTO mail_thread_actions \
         (thread_id, account_id, user_id, action_type, idempotency_key, payload, status) \
         VALUES ($1, $2, $3, $4, $5, $6::jsonb, 'prepared') \
         ON CONFLICT (thread_id, action_type, idempotency_key) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(thread_id)
    .bind::<diesel::sql_types::Uuid, _>(account_id)
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .bind::<diesel::sql_types::Text, _>(action.as_str())
    .bind::<diesel::sql_types::Text, _>(key)
    .bind::<diesel::sql_types::Text, _>(payload)
    .execute(conn)
    .map_err(|error| format!("action insert failed: {error}"))?;

    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
    }
    let row: Row = diesel::sql_query(
        "SELECT id, status FROM mail_thread_actions \
         WHERE thread_id = $1 AND action_type = $2 AND idempotency_key = $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(thread_id)
    .bind::<diesel::sql_types::Text, _>(action.as_str())
    .bind::<diesel::sql_types::Text, _>(key)
    .get_result(conn)
    .map_err(|error| format!("prepared action lookup failed: {error}"))?;
    Ok((row.id, row.status, existing > 0))
}
