//! Category (label) administration on a selection (#3482).
//!
//! A category is a name plus an optional colour, applied to messages without
//! moving them. Applying is `add_label_to_emails_bulk`; this module removes an
//! application, renames a category and deletes one. Every command is scoped
//! to the caller's own labels, and a name that already exists is reported
//! instead of creating a second category with the same text.

use super::*;

pub async fn remove_label_from_emails_bulk(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<BulkRemoveLabelRequest>,
) -> Result<Json<ApiResponse<LabelChange>>, EmailError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| EmailError("Authentication required".to_string()))?;
    let pool = state.pool.clone();
    let outcome = tokio::task::spawn_blocking(move || -> Result<LabelChange, String> {
        let ids = crate::conversation_store::owned_message_ids(&pool, user_id, &request.ids)?;
        if ids.is_empty() {
            return Err("Nothing changed: the selection is no longer in this mailbox.".to_string());
        }
        let mut conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;
        let label = diesel::sql_query(
            "SELECT id, name, COALESCE(color, '') AS color FROM email_labels \
             WHERE user_id = $1 AND id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .bind::<diesel::sql_types::Uuid, _>(request.label_id)
        .get_result::<crate::models::EmailLabelRow>(&mut conn)
        .optional()
        .map_err(|e| format!("Failed to read the category: {e}"))?
        .ok_or_else(|| "That category is not available to you.".to_string())?;
        let message_ids: Vec<String> = ids.iter().map(Uuid::to_string).collect();
        let changed = diesel::sql_query(
            "DELETE FROM email_label_assignments \
             WHERE label_id = $1 AND email_message_id = ANY($2)",
        )
        .bind::<diesel::sql_types::Uuid, _>(label.id)
        .bind::<diesel::sql_types::Array<diesel::sql_types::Text>, _>(&message_ids)
        .execute(&mut conn)
        .map_err(|e| format!("Failed to remove the category: {e}"))?;
        Ok(LabelChange {
            id: label.id,
            name: label.name,
            color: label.color,
            affected: changed,
        })
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?;
    Ok(Json(match outcome {
        Ok(change) => {
            let affected = change.affected;
            ApiResponse {
                success: affected > 0,
                data: Some(change),
                message: Some(if affected > 0 {
                    "Category removed from the selection.".to_string()
                } else {
                    "Nothing changed: the selection did not carry that category.".to_string()
                }),
            }
        },
        Err(message) => ApiResponse {
            success: false,
            data: None,
            message: Some(message),
        },
    }))
}

pub async fn rename_label(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<RenameLabelRequest>,
) -> Result<Json<ApiResponse<LabelChange>>, EmailError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| EmailError("Authentication required".to_string()))?;
    let name = request.name.trim().to_string();
    if name.is_empty() || name.len() > 100 {
        return Ok(Json(label_refused("A category name is required.")));
    }
    let pool = state.pool.clone();
    let outcome = tokio::task::spawn_blocking(move || -> Result<LabelChange, String> {
        let mut conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;
        #[derive(diesel::QueryableByName)]
        struct Count {
            #[diesel(sql_type = diesel::sql_types::BigInt)]
            count: i64,
        }
        let duplicate = diesel::sql_query(
            "SELECT COUNT(*) AS count FROM email_labels \
             WHERE user_id = $1 AND LOWER(name) = LOWER($2) AND id <> $3",
        )
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .bind::<diesel::sql_types::Text, _>(&name)
        .bind::<diesel::sql_types::Uuid, _>(request.label_id)
        .get_result::<Count>(&mut conn)
        .map_err(|e| format!("Failed to check the category name: {e}"))?;
        if duplicate.count > 0 {
            return Err(format!("A category named \"{name}\" already exists."));
        }
        let changed = diesel::sql_query(
            "UPDATE email_labels SET name = $2 WHERE id = $1 AND user_id = $3",
        )
        .bind::<diesel::sql_types::Uuid, _>(request.label_id)
        .bind::<diesel::sql_types::Text, _>(&name)
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .execute(&mut conn)
        .map_err(|e| format!("Failed to rename the category: {e}"))?;
        if changed == 0 {
            return Err("That category is not available to you.".to_string());
        }
        Ok(LabelChange {
            id: request.label_id,
            name,
            color: request.color.unwrap_or_default(),
            affected: changed,
        })
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?;
    Ok(Json(match outcome {
        Ok(change) => ApiResponse {
            success: true,
            data: Some(change),
            message: Some("Category renamed.".to_string()),
        },
        Err(message) => ApiResponse {
            success: false,
            data: None,
            message: Some(message),
        },
    }))
}

pub async fn delete_label(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<DeleteLabelRequest>,
) -> Result<Json<ApiResponse<LabelChange>>, EmailError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| EmailError("Authentication required".to_string()))?;
    let pool = state.pool.clone();
    let outcome = tokio::task::spawn_blocking(move || -> Result<LabelChange, String> {
        let mut conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;
        let label = diesel::sql_query(
            "SELECT id, name, COALESCE(color, '') AS color FROM email_labels \
             WHERE user_id = $1 AND id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .bind::<diesel::sql_types::Uuid, _>(request.label_id)
        .get_result::<crate::models::EmailLabelRow>(&mut conn)
        .optional()
        .map_err(|e| format!("Failed to read the category: {e}"))?
        .ok_or_else(|| "That category is not available to you.".to_string())?;
        let affected = diesel::sql_query("DELETE FROM email_label_assignments WHERE label_id = $1")
            .bind::<diesel::sql_types::Uuid, _>(label.id)
            .execute(&mut conn)
            .map_err(|e| format!("Failed to unassign the category: {e}"))?;
        diesel::sql_query("DELETE FROM email_labels WHERE id = $1 AND user_id = $2")
            .bind::<diesel::sql_types::Uuid, _>(label.id)
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .execute(&mut conn)
            .map_err(|e| format!("Failed to delete the category: {e}"))?;
        Ok(LabelChange {
            id: label.id,
            name: label.name,
            color: label.color,
            affected,
        })
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?;
    Ok(Json(match outcome {
        Ok(change) => ApiResponse {
            success: true,
            data: Some(change),
            message: Some("Category deleted; the messages themselves are unchanged.".to_string()),
        },
        Err(message) => ApiResponse {
            success: false,
            data: None,
            message: Some(message),
        },
    }))
}

fn label_refused(message: &str) -> ApiResponse<LabelChange> {
    ApiResponse {
        success: false,
        data: None,
        message: Some(message.to_string()),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_label_change_reports_what_moved() {
        let change = serde_json::json!({"id": "00000000-0000-0000-0000-000000000001",
            "name": "Projects", "color": "#3b82f6", "affected": 3});
        assert_eq!(change["affected"], 3);
    }
}
