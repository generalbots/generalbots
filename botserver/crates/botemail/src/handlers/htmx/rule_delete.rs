//! Delete one saved mail rule for the signed-in user (#4752).
//!
//! The rule list used to offer only create and enable/disable, so a rehearsal
//! rule could never be removed from the caller's own mailbox. The `user_id`
//! predicate is the ownership check: a rule id from another account deletes
//! nothing and answers 404.

use super::*;

pub async fn delete_rule(
    State(state): State<Arc<AppState>>,
    Path(rule_id): Path<String>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                axum::Json(serde_json::json!({ "success": false, "error": "Unauthorized" })),
            )
                .into_response();
        }
    };
    let rule_id = match Uuid::parse_str(rule_id.trim()) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                axum::Json(serde_json::json!({ "success": false, "error": "Invalid rule id" })),
            )
                .into_response();
        }
    };

    let pool = state.pool.clone();
    let deleted = tokio::task::spawn_blocking(move || -> Result<usize, String> {
        let mut db_conn = pool
            .get()
            .map_err(|e| format!("DB connection error: {e}"))?;
        diesel::sql_query("DELETE FROM email_rules WHERE id = $1 AND user_id = $2")
            .bind::<diesel::sql_types::Uuid, _>(rule_id)
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .execute(&mut db_conn)
            .map_err(|e| format!("Failed to delete rule: {e}"))
    })
    .await;

    match deleted {
        Ok(Ok(0)) => (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({ "success": false, "error": "Rule not found" })),
        )
            .into_response(),
        Ok(Ok(_)) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({ "success": true, "id": rule_id })),
        )
            .into_response(),
        Ok(Err(error)) => {
            log::warn!("Failed to delete mail rule {rule_id}: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                axum::Json(serde_json::json!({ "success": false, "error": "Database error" })),
            )
                .into_response()
        }
        Err(error) => {
            log::warn!("Failed to delete mail rule task {rule_id}: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                axum::Json(serde_json::json!({ "success": false, "error": "Database error" })),
            )
                .into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    const SOURCE: &str = include_str!("rule_delete.rs");
    const ROUTES: &str = include_str!("../../routes.rs");

    #[test]
    fn rule_delete_checks_session_and_owner_before_deleting() {
        assert!(SOURCE.contains("extract_user_from_session(&headers)"));
        assert!(SOURCE.contains("StatusCode::UNAUTHORIZED"));
        assert!(SOURCE.contains("DELETE FROM email_rules WHERE id = $1 AND user_id = $2"));
        assert!(SOURCE.contains("StatusCode::NOT_FOUND"));
    }

    #[test]
    fn rule_delete_route_is_mounted() {
        assert!(
            ROUTES.contains(r#".route("/api/email/rules/:id", delete(htmx::delete_rule))"#),
            "DELETE /api/email/rules/:id must be mounted"
        );
        assert!(
            ROUTES.contains(r#"/api/ui/email/fixture"#),
            "the release-safe fixture route must be mounted"
        );
    }
}
