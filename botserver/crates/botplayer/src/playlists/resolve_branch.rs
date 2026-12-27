use super::*;
use botsecurity_core::tenant::{branch_from_claims, branch_from_request, user_id_from_request};
use diesel::sql_types::{Nullable, Uuid as SqlUuid};

/// Branch + user scope resolved from the verified session, never from client
/// query parameters. Anonymous/internal callers keep the global nil branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlaylistScope {
    pub branch_id: Uuid,
    pub user_id: Option<Uuid>,
}

pub(crate) fn resolve_scope(headers: &HeaderMap, conn: &mut PgConnection) -> PlaylistScope {
    let branch_id = branch_from_claims(headers)
        .or_else(|| branch_from_request(headers, conn))
        .unwrap_or_else(Uuid::nil);
    let user_id = user_id_from_request(headers)
        .and_then(|raw| Uuid::parse_str(raw.trim()).ok());
    PlaylistScope { branch_id, user_id }
}

/// `GET /api/player/playlists` — list playlists visible to the caller's branch.
pub async fn list_playlists(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<PlaylistSummary>>, (StatusCode, Json<serde_json::Value>)> {
    crate::fixtures::ensure_for_request(&state, &headers).await;
    let pool = state.conn.clone();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| format!("Pool error: {e}"))?;
        let scope = resolve_scope(&headers, &mut conn);
        diesel::sql_query(
            "SELECT p.id, p.name, p.visibility, p.created_at, p.updated_at,
                    COUNT(i.id)::bigint AS item_count
             FROM player_playlists p
             LEFT JOIN player_playlist_items i ON i.playlist_id = p.id
             WHERE p.branch_id = $1
               AND (p.visibility <> 'private' OR p.user_id IS NULL OR p.user_id = $2)
             GROUP BY p.id
             ORDER BY p.updated_at DESC, p.created_at DESC, p.id",
        )
        .bind::<SqlUuid, _>(scope.branch_id)
        .bind::<Nullable<SqlUuid>, _>(scope.user_id)
        .load::<PlaylistSummaryRow>(&mut conn)
        .map_err(|e| format!("Query error: {e}"))
    })
    .await;

    match result {
        Ok(Ok(rows)) => Ok(Json(rows.into_iter().map(|r| r.into_summary()).collect())),
        Ok(Err(e)) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botplayer::playlists::list_playlists", None) })),
        )),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botplayer::playlists::list_playlists", None) })),
        )),
    }
}
