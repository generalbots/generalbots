//! `GET /api/sheet/:id/ops` and `/version` — the authoritative op log (#789,
//! #3208).
//!
//! A reconnecting client asks for the operations after the last `seq` it
//! applied. The same `seq` is stamped on every REST-originated write and
//! broadcast to peers, so both transports advance the same cursor.

use super::*;

pub async fn handle_sheet_ops(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Path(sheet_id): Path<String>,
    Query(q): Query<OpsQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let session = state
        .sessions
        .get_or_load(&state, &user_id, &sheet_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            )
        })?;

    Ok(Json(serde_json::json!({
        "version": session.latest_seq(),
        "oldest_seq": session.oldest_seq(),
        // True when the cursor fell off the retained tail: the client must
        // reload the workbook instead of replaying a gap (#3208).
        "truncated": session.is_truncated(q.since),
        "ops": session.ops_since(q.since),
    })))
}

/// Version of a live workbook. A client calls this after loading the document
/// so its first write carries a cursor that matches the state it displays.
pub async fn handle_sheet_version(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Path(sheet_id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let session = state
        .sessions
        .get_or_load(&state, &user_id, &sheet_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            )
        })?;
    Ok(Json(serde_json::json!({
        "version": session.latest_seq(),
        "oldest_seq": session.oldest_seq(),
    })))
}

#[derive(serde::Deserialize, Default)]
pub struct OpsQuery {
    #[serde(default)]
    pub since: u64,
}

#[cfg(test)]
mod tests {
    use super::OpsQuery;

    #[test]
    fn ops_query_defaults_to_the_whole_log() {
        let query: OpsQuery = match serde_json::from_str("{}") {
            Ok(query) => query,
            Err(e) => panic!("an omitted cursor must default: {e}"),
        };
        assert_eq!(query.since, 0);
        let after: OpsQuery = match serde_json::from_str(r#"{"since":42}"#) {
            Ok(query) => query,
            Err(e) => panic!("a cursor must deserialize: {e}"),
        };
        assert_eq!(after.since, 42);
    }
}
