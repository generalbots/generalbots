use super::*;
use axum::{
    extract::Extension,
    http::{HeaderMap, StatusCode},
};
use botsecurity_auth::auth_api::types::AuthenticatedUser;

pub async fn handle_list_dialogs(
    State(state): State<Arc<DesignerState>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let state_for_task = state.clone();
    let joined = tokio::task::spawn_blocking(move || {
        let mut conn = state_for_task.conn.get().map_err(|error| {
            crate::designer_api::store::StoreFailure::new("database_error", error.to_string())
        })?;
        let scope =
            crate::designer_api::store::resolve_scope(&state_for_task, &mut conn, &headers, &user)?;
        crate::designer_api::store::list_dialogs(&state_for_task, &mut conn, &scope)
    })
    .await;
    match joined {
        Ok(Ok(dialogs)) => Ok(Json(serde_json::json!({
            "ok": true,
            "dialogs": dialogs,
        }))),
        Ok(Err(failure)) => Err(store_error(failure)),
        Err(error) => Err(store_error(crate::designer_api::store::StoreFailure::new(
            "database_error",
            error.to_string(),
        ))),
    }
}

pub async fn handle_create_dialog(
    State(state): State<Arc<DesignerState>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Json(payload): Json<SaveRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let state_for_task = state.clone();
    let joined = tokio::task::spawn_blocking(move || {
        let mut conn = state_for_task.conn.get().map_err(|error| {
            crate::designer_api::store::StoreFailure::new("database_error", error.to_string())
        })?;
        let scope =
            crate::designer_api::store::resolve_scope(&state_for_task, &mut conn, &headers, &user)?;
        crate::designer_api::store::save_document(
            &state_for_task,
            &mut conn,
            &payload,
            None,
            false,
            &scope,
        )
    })
    .await;
    match joined {
        Ok(Ok(outcome)) => Ok(Json(serde_json::json!({
            "ok": true,
            "id": outcome.id,
            "name": outcome.name,
            "updated_at": outcome.updated_at,
        }))),
        Ok(Err(failure)) => Err(store_error(failure)),
        Err(error) => Err(store_error(crate::designer_api::store::StoreFailure::new(
            "database_error",
            error.to_string(),
        ))),
    }
}

pub async fn handle_get_dialog(
    State(state): State<Arc<DesignerState>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let state_for_task = state.clone();
    let joined = tokio::task::spawn_blocking(move || {
        let mut conn = state_for_task.conn.get().map_err(|error| {
            crate::designer_api::store::StoreFailure::new("database_error", error.to_string())
        })?;
        let scope =
            crate::designer_api::store::resolve_scope(&state_for_task, &mut conn, &headers, &user)?;
        crate::designer_api::store::load_graph(
            &state_for_task,
            &mut conn,
            Some(&id),
            None,
            None,
            None,
            &scope,
        )
    })
    .await;
    match joined {
        Ok(Ok(loaded)) => match serde_json::to_value(&loaded) {
            Ok(mut value) => {
                if let Some(object) = value.as_object_mut() {
                    object.insert("ok".to_string(), serde_json::Value::Bool(true));
                }
                Ok(Json(value))
            }
            Err(_) => Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "ok": false, "error_code": "serialization_error" })),
            )),
        },
        Ok(Err(failure)) => Err(store_error(failure)),
        Err(error) => Err(store_error(crate::designer_api::store::StoreFailure::new(
            "database_error",
            error.to_string(),
        ))),
    }
}

pub async fn handle_magic_suggestions(
    State(_state): State<Arc<DesignerState>>,
    Json(request): Json<MagicRequest>,
) -> impl IntoResponse {
    let mut suggestions = Vec::new();
    let nodes = &request.nodes;

    let has_hear = nodes.iter().any(|n| n.node_type == "HEAR");
    let has_talk = nodes.iter().any(|n| n.node_type == "TALK");
    let has_if = nodes
        .iter()
        .any(|n| n.node_type == "IF" || n.node_type == "SWITCH");
    let talk_count = nodes.iter().filter(|n| n.node_type == "TALK").count();

    if !has_hear && has_talk {
        suggestions.push(MagicSuggestion {
            suggestion_type: "ux".to_string(),
            title: "Add User Input".to_string(),
            description:
                "Your dialog has no HEAR nodes. Consider adding user input to make it interactive."
                    .to_string(),
        });
    }

    if talk_count > 5 {
        suggestions.push(MagicSuggestion {
            suggestion_type: "ux".to_string(),
            title: "Break Up Long Responses".to_string(),
            description:
                "You have many TALK nodes. Consider grouping related messages or using a menu."
                    .to_string(),
        });
    }

    if !has_if && nodes.len() > 3 {
        suggestions.push(MagicSuggestion {
            suggestion_type: "feature".to_string(),
            title: "Add Decision Logic".to_string(),
            description: "Add IF or SWITCH nodes to handle different user responses dynamically."
                .to_string(),
        });
    }

    if request.connections < (nodes.len() as i32 - 1) && nodes.len() > 1 {
        suggestions.push(MagicSuggestion {
            suggestion_type: "perf".to_string(),
            title: "Check Connections".to_string(),
            description: "Some nodes may not be connected. Ensure all nodes flow properly."
                .to_string(),
        });
    }

    if nodes.is_empty() {
        suggestions.push(MagicSuggestion {
            suggestion_type: "feature".to_string(),
            title: "Start with TALK".to_string(),
            description: "Begin your dialog with a TALK node to greet the user.".to_string(),
        });
    }

    suggestions.push(MagicSuggestion {
        suggestion_type: "a11y".to_string(),
        title: "Use Clear Language".to_string(),
        description: "Keep messages short and clear. Avoid jargon for better accessibility."
            .to_string(),
    });

    Json(suggestions)
}

pub async fn handle_delete_dialog(
    State(state): State<Arc<DesignerState>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let state_for_task = state.clone();
    let joined = tokio::task::spawn_blocking(move || {
        let mut conn = state_for_task.conn.get().map_err(|error| {
            crate::designer_api::store::StoreFailure::new("database_error", error.to_string())
        })?;
        let scope =
            crate::designer_api::store::resolve_scope(&state_for_task, &mut conn, &headers, &user)?;
        crate::designer_api::store::delete_dialog(&mut conn, &id, &scope)
    })
    .await;
    match joined {
        Ok(Ok(outcome)) => Ok(Json(serde_json::json!({
            "ok": true,
            "id": outcome.id,
            "name": outcome.name,
            "deleted_history": outcome.deleted_history,
        }))),
        Ok(Err(failure)) => Err(store_error(failure)),
        Err(error) => Err(store_error(crate::designer_api::store::StoreFailure::new(
            "database_error",
            error.to_string(),
        ))),
    }
}
