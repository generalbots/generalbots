use super::*;
use axum::extract::Extension;
use axum::http::{header, StatusCode};
use botsecurity_auth::auth_api::types::AuthenticatedUser;

pub fn configure_designer_routes() -> Router<Arc<DesignerState>> {
    Router::new()
        .route(ROUTE_FILES, get(handle_list_files))
        .route(ROUTE_LOAD, get(handle_load_file))
        .route(ROUTE_SAVE, post(handle_save))
        .route(ROUTE_VALIDATE, post(handle_validate))
        .route(ROUTE_EXPORT, get(handle_export).post(handle_export_graph))
        .route(ROUTE_GRAPH, get(handle_load_graph).post(handle_save_graph))
        .route(ROUTE_DEPLOY, post(handle_deploy))
        .route(ROUTE_HISTORY, get(handle_history))
        .route(ROUTE_HISTORY_RESTORE, post(handle_history_restore))
        .route(ROUTE_FIXTURE, post(handle_seed_fixture))
        .route(
            ROUTE_DIALOGS,
            get(handle_list_dialogs).post(handle_create_dialog),
        )
        .route(
            ROUTE_DIALOG_BY_ID,
            get(handle_get_dialog).delete(handle_delete_dialog),
        )
        .route(
            ROUTE_MODIFY,
            post(crate::designer_api::llm_integration::handle_designer_modify),
        )
        .route(ROUTE_MAGIC, post(handle_magic_suggestions))
        .route(
            ROUTE_EDITOR_MAGIC,
            post(crate::designer_api::llm_integration::handle_editor_magic),
        )
}

fn is_json_format(params: &FileQuery) -> bool {
    params
        .format
        .as_deref()
        .map(|value| value.eq_ignore_ascii_case("json"))
        .unwrap_or(false)
}

pub async fn handle_list_files(
    State(state): State<Arc<DesignerState>>,
    headers: axum::http::HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<FileQuery>,
) -> impl IntoResponse {
    if is_json_format(&params) {
        let state_for_task = state.clone();
        let joined = tokio::task::spawn_blocking(move || {
            let mut conn = state_for_task.conn.get().map_err(|error| {
                crate::designer_api::store::StoreFailure::new("database_error", error.to_string())
            })?;
            let scope = crate::designer_api::store::resolve_scope(
                &state_for_task,
                &mut conn,
                &headers,
                &user,
            )?;
            crate::designer_api::handlers::files_json(&state_for_task, &mut conn, &scope)
        })
        .await;
        return match joined {
            Ok(Ok(value)) => (StatusCode::OK, Json(value)).into_response(),
            Ok(Err(failure)) => store_error(failure).into_response(),
            Err(error) => store_error(crate::designer_api::store::StoreFailure::new(
                "database_error",
                error.to_string(),
            ))
            .into_response(),
        };
    }

    let state_for_task = state.clone();
    let joined = tokio::task::spawn_blocking(move || {
        let mut conn = match state_for_task.conn.get() {
            Ok(conn) => conn,
            Err(error) => {
                log::error!("DB connection error: {}", error);
                return Err(crate::designer_api::store::StoreFailure::new(
                    "database_error",
                    error.to_string(),
                ));
            }
        };
        let scope =
            crate::designer_api::store::resolve_scope(&state_for_task, &mut conn, &headers, &user)?;
        let dialogs: Vec<_> = crate::designer_api::store::list_dialogs(&state_for_task, &mut conn, &scope)?
            .into_iter()
            .map(|row| (row.id, row.name, row.updated_at.unwrap_or_else(Utc::now)))
            .collect();
        let scripts = crate::designer_api::store::list_scripts(&state_for_task, &mut conn, &scope)?;
        let templates = crate::designer_api::fixture::template_summaries();
        Ok((dialogs, scripts, templates))
    })
    .await;
    let (dialogs, scripts, templates) = match joined {
        Ok(Ok(value)) => value,
        Ok(Err(failure)) => return store_error(failure).into_response(),
        Err(error) => {
            log::error!("Designer file list task failed: {}", error);
            return store_error(crate::designer_api::store::StoreFailure::new(
                "database_error",
                error.to_string(),
            ))
            .into_response();
        }
    };

    let mut html = String::new();
    html.push_str("<div class=\"file-list\">");
    if !templates.is_empty() {
        html.push_str("<div class=\"file-section-title\" data-i18n=\"designer-files-templates\">Templates</div>");
        for template in &templates {
            html.push_str("<div class=\"file-item\" data-template=\"");
            html.push_str(&html_escape(&template.key));
            html.push_str("\" onclick=\"selectDesignerFile(this)\"><div class=\"file-info\">");
            html.push_str("<span class=\"file-name\">");
            html.push_str(&html_escape(&template.name));
            html.push_str("</span><span class=\"file-time\">");
            html.push_str(&html_escape(&template.description));
            html.push_str("</span></div></div>");
        }
    }
    if !scripts.is_empty() {
        html.push_str("<div class=\"file-section-title\" data-i18n=\"designer-files-drive\">Scripts in bot folder</div>");
        for script in &scripts {
            html.push_str("<div class=\"file-item\" data-path=\"");
            html.push_str(&html_escape(&script.path));
            html.push_str("\" data-bucket=\"");
            html.push_str(&html_escape(&script.bucket));
            html.push_str("\" onclick=\"selectDesignerFile(this)\"><div class=\"file-info\">");
            html.push_str("<span class=\"file-name\">");
            html.push_str(&html_escape(&script.name));
            html.push_str("</span><span class=\"file-time\">.gbdialog</span></div></div>");
        }
    }
    if !dialogs.is_empty() {
        html.push_str("<div class=\"file-section-title\" data-i18n=\"designer-files-dialogs\">Saved dialogs</div>");
    }
    for (id, name, updated_at) in &dialogs {
        let time_str = format_relative_time(*updated_at);
        html.push_str("<div class=\"file-item\" data-id=\"");
        html.push_str(&html_escape(id));
        html.push_str("\" data-path=\"");
        html.push_str(&html_escape(id));
        html.push_str("\" onclick=\"selectDesignerFile(this)\">");
        html.push_str("<div class=\"file-icon\">");
        html.push_str("<svg width=\"16\" height=\"16\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\">");
        html.push_str(
            "<path d=\"M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z\"></path>",
        );
        html.push_str("<polyline points=\"14 2 14 8 20 8\"></polyline>");
        html.push_str("</svg></div><div class=\"file-info\">");
        html.push_str("<span class=\"file-name\">");
        html.push_str(&html_escape(name));
        html.push_str("</span><span class=\"file-time\">");
        html.push_str(&html_escape(&time_str));
        html.push_str("</span></div></div>");
    }
    if dialogs.is_empty() && scripts.is_empty() && templates.is_empty() {
        html.push_str("<div class=\"empty-state\">");
        html.push_str("<p data-i18n=\"designer-files-empty\">No dialogs yet. Create a new dialog or load sample data.</p>");
        html.push_str("</div>");
    }
    html.push_str("</div>");
    Html(html).into_response()
}

pub async fn handle_load_file(
    State(state): State<Arc<DesignerState>>,
    headers: axum::http::HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<FileQuery>,
) -> impl IntoResponse {
    let requested_path = params.path.unwrap_or_else(|| "welcome".to_string());
    let state_for_task = state.clone();
    let joined = tokio::task::spawn_blocking(move || {
        let mut db_conn = match state_for_task.conn.get() {
            Ok(conn) => conn,
            Err(error) => {
                log::error!("DB connection error: {}", error);
                return Err(crate::designer_api::store::StoreFailure::new(
                    "database_error",
                    error.to_string(),
                ));
            }
        };
        let scope = crate::designer_api::store::resolve_scope(
            &state_for_task,
            &mut db_conn,
            &headers,
            &user,
        )?;
        match crate::designer_api::store::load_graph(
            &state_for_task,
            &mut db_conn,
            None,
            Some(&requested_path),
            None,
            None,
            &scope,
        ) {
            Ok(loaded) => Ok(loaded.content),
            Err(error) => Err(error),
        }
    })
    .await;
    let content = match joined {
        Ok(Ok(content)) => content,
        Ok(Err(error)) => return store_error(error).into_response(),
        Err(error) => {
            return store_error(crate::designer_api::store::StoreFailure::new(
                "database_error",
                error.to_string(),
            ))
            .into_response()
        }
    };

    let mut html = String::new();
    html.push_str("<div class=\"canvas-loaded\" data-content=\"");
    html.push_str(&html_escape(&content));
    html.push_str("\">");
    let nodes = parse_basic_to_nodes(&content);
    for node in &nodes {
        html.push_str(&format_node_html(node));
    }
    html.push_str("</div>");
    html.push_str("<script>initializeCanvas();</script>");
    Html(html).into_response()
}

pub async fn handle_save(
    State(state): State<Arc<DesignerState>>,
    headers: axum::http::HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<FileQuery>,
    Json(payload): Json<SaveRequest>,
) -> impl IntoResponse {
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
    if is_json_format(&params) {
        return match joined {
            Ok(Ok(outcome)) => match serde_json::to_value(&outcome) {
                Ok(mut value) => {
                    if let Some(object) = value.as_object_mut() {
                        object.insert("ok".to_string(), serde_json::Value::Bool(true));
                    }
                    (StatusCode::OK, Json(value)).into_response()
                }
                Err(_) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "ok": false, "error_code": "serialization_error" })),
                )
                    .into_response(),
            },
            Ok(Err(failure)) => store_error(failure).into_response(),
            Err(error) => store_error(crate::designer_api::store::StoreFailure::new(
                "database_error",
                error.to_string(),
            ))
            .into_response(),
        };
    }
    match joined {
        Ok(Ok(_)) => {
            let mut html = String::new();
            html.push_str("<div class=\"save-result success\">");
            html.push_str("<span class=\"save-icon\">*</span>");
            html.push_str("<span class=\"save-message\">Saved successfully</span>");
            html.push_str("</div>");
            Html(html).into_response()
        }
        Ok(Err(failure)) => {
            let mut html = String::new();
            html.push_str("<div class=\"save-result error\">");
            html.push_str("<span class=\"save-icon\">x</span>");
            html.push_str("<span class=\"save-message\">Save failed: ");
            html.push_str(&html_escape(failure.code));
            html.push_str("</span></div>");
            Html(html).into_response()
        }
        Err(error) => {
            let mut html = String::new();
            html.push_str("<div class=\"save-result error\">");
            html.push_str("<span class=\"save-icon\">x</span>");
            html.push_str("<span class=\"save-message\">Save failed: ");
            html.push_str(&html_escape(&error.to_string()));
            html.push_str("</span></div>");
            Html(html).into_response()
        }
    }
}

pub async fn handle_validate(
    State(_state): State<Arc<DesignerState>>,
    Query(params): Query<FileQuery>,
    Json(payload): Json<ValidateRequest>,
) -> impl IntoResponse {
    let prepared = crate::designer_api::graph::prepare_graph(
        payload.name.as_deref(),
        payload.content.as_deref(),
        payload.nodes.as_ref(),
        payload.connections.as_ref(),
        None,
    );
    let validation = match prepared {
        Ok(prepared) => prepared.validation,
        Err(_) => ValidationResult {
            valid: false,
            errors: vec![ValidationError {
                line: 1,
                column: 1,
                message: "Invalid dialog graph payload".to_string(),
                node_id: None,
            }],
            warnings: Vec::new(),
        },
    };
    if is_json_format(&params) {
        return Json(validation).into_response();
    }
    let mut html = String::new();
    html.push_str("<div class=\"validation-result\">");
    if validation.valid {
        html.push_str("<div class=\"validation-success\">");
        html.push_str("<span class=\"validation-icon\">*</span>");
        html.push_str("<span class=\"validation-text\">Dialog is valid</span>");
        html.push_str("</div>");
    } else {
        if !validation.errors.is_empty() {
            html.push_str("<div class=\"validation-errors\">");
            html.push_str("<div class=\"validation-header\">");
            html.push_str(
                "<span class=\"validation-icon\">✗</span><span class=\"validation-text\">",
            );
            html.push_str(&validation.errors.len().to_string());
            html.push_str(" error(s) found</span></div><ul class=\"error-list\">");
            for error in &validation.errors {
                html.push_str("<li class=\"error-item\" data-line=\"");
                html.push_str(&error.line.to_string());
                html.push_str("\"><span class=\"error-line\">Line ");
                html.push_str(&error.line.to_string());
                html.push_str(":</span> ");
                html.push_str(&html_escape(&error.message));
                html.push_str("</li>");
            }
            html.push_str("</ul></div>");
        }
        if !validation.warnings.is_empty() {
            html.push_str("<div class=\"validation-warnings\">");
            html.push_str("<div class=\"validation-header\">");
            html.push_str(
                "<span class=\"validation-icon\">!</span><span class=\"validation-text\">",
            );
            html.push_str(&validation.warnings.len().to_string());
            html.push_str(" warning(s)</span></div><ul class=\"warning-list\">");
            for warning in &validation.warnings {
                html.push_str("<li class=\"warning-item\"><span class=\"warning-line\">Line ");
                html.push_str(&warning.line.to_string());
                html.push_str(":</span> ");
                html.push_str(&html_escape(&warning.message));
                html.push_str("</li>");
            }
            html.push_str("</ul></div>");
        }
    }
    html.push_str("</div>");
    Html(html).into_response()
}

pub async fn handle_export(
    State(state): State<Arc<DesignerState>>,
    headers: axum::http::HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<FileQuery>,
) -> impl IntoResponse {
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
            params.id.as_deref(),
            params.path.as_deref(),
            params.template.as_deref(),
            None,
            &scope,
        )
    })
    .await;
    match joined {
        Ok(Ok(loaded)) => {
            let filename = crate::designer_api::graph::safe_bas_file_name(&loaded.name);
            let headers = [
                (
                    header::CONTENT_TYPE,
                    "text/plain; charset=utf-8".to_string(),
                ),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{filename}\""),
                ),
            ];
            (headers, loaded.content).into_response()
        }
        Ok(Err(failure)) => store_error(failure).into_response(),
        Err(error) => store_error(crate::designer_api::store::StoreFailure::new(
            "database_error",
            error.to_string(),
        ))
        .into_response(),
    }
}
