use super::*;

pub async fn handle_get_organization(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, Json<serde_json::Value>)> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    let auth_service = state
        .auth_service
        .as_ref()
        .ok_or_else(|| {
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(botcore::i18n::error_body(
                    &locale,
                    "error-org-auth-service-unavailable",
                )),
            )
        })?
        .lock()
        .await;

    match auth_service.list_organizations().await {
        Ok(data) => {
            let orgs = data
                .as_array()
                .cloned()
                .map_or_else(Default::default, |v| v);
            if let Some(org) = orgs.first() {
                Ok(Json(org.clone()))
            } else {
                Ok(Json(serde_json::json!({
                    "name": "Default Organization",
                    "id": "default",
                    "description": ""
                })))
            }
        }
        Err(e) => {
            warn!("Failed to list organizations: {}", e);
            Ok(Json(serde_json::json!({
                "name": "Default Organization",
                "id": "default",
                "description": ""
            })))
        }
    }
}
pub async fn handle_get_org_settings(
    State(_state): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, Json<serde_json::Value>)> {
    let stack = botcore::shared::utils::get_stack_path();
    let config_path = format!("{}/conf/directory/org-settings.json", stack);

    let settings = std::fs::read_to_string(&config_path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));

    Ok(Json(settings))
}
pub async fn handle_get_org_stats(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    auth_user: Option<axum::Extension<crate::security::auth::AuthenticatedUser>>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, Json<serde_json::Value>)> {
    let mut users_total: i64 = 0;
    let mut bots_total: i64 = 0;

    if let Some(auth) = state.auth_service.as_ref() {
        let auth_service = auth.lock().await;
        if let Ok(data) = auth_service.list_users(1000, 0).await {
            users_total = data.as_array().map(|a| a.len() as i64).unwrap_or(0);
        }
    }

    if let Ok(mut conn) = state.conn.get() {
        use botcore::shared::models::schema::bots::dsl::*;
        if let Ok(count) = bots.count().get_result::<i64>(&mut conn) {
            bots_total = count;
        }
    }

    let mut kb_total: i64 = 0;
    let mut storage_bytes: i64 = 0;

    if let Ok(mut conn) = state.conn.get() {
        use botcore::shared::models::schema::drive_files::dsl::*;
        if let Ok(count) = drive_files
            .filter(file_type.eq("gbkb"))
            .count()
            .get_result::<i64>(&mut conn)
        {
            kb_total = count;
        }
        if let Ok(bytes) = drive_files
            .filter(file_size.is_not_null())
            .select(diesel::dsl::sql::<diesel::sql_types::BigInt>(
                "COALESCE(SUM(file_size), 0)",
            ))
            .first::<i64>(&mut conn)
        {
            storage_bytes = bytes;
        }
    }

    let storage_mb_val = storage_bytes / 1_048_576;

    // #4645 — report the same plan-derived limits the quota middleware
    // enforces (including billing_quota_settings overrides), not constants.
    #[cfg(feature = "billing")]
    let (plan_id, users_limit, bots_limit, kb_limit, storage_limit) = {
        let manager = botbilling::quotas::QuotaManager::new_persistent(state.conn.clone());
        let user_org = auth_user
            .as_ref()
            .and_then(|axum::Extension(user)| user.organization_id);
        let current_bot = auth_user
            .as_ref()
            .and_then(|axum::Extension(user)| user.current_bot_id);
        let resolved = match botbilling::quotas::resolve_request_org_branch(
            &state.conn,
            user_org,
            current_bot,
            &headers,
        ) {
            Ok((org_id, branch_id)) => manager
                .resolve_organization_scope(Some(org_id), branch_id)
                .await
                .ok(),
            Err(_) => None,
        };
        let (plan_id, limits) = match resolved {
            Some(scope) => (scope.plan_id, scope.limits),
            None => botbilling::quotas::resolve_plan(None),
        };
        let limit_json = |value: botbilling::LimitValue| -> serde_json::Value {
            match value {
                botbilling::LimitValue::Limited(limit) => serde_json::json!(limit),
                botbilling::LimitValue::Unlimited => serde_json::Value::Null,
            }
        };
        let storage_mb = match limits.storage_bytes {
            botbilling::LimitValue::Limited(bytes) => {
                serde_json::json!(bytes / 1_048_576)
            }
            botbilling::LimitValue::Unlimited => serde_json::Value::Null,
        };
        (
            plan_id,
            limit_json(limits.users),
            limit_json(limits.bots),
            limit_json(limits.kb_documents),
            storage_mb,
        )
    };
    #[cfg(not(feature = "billing"))]
    let (plan_id, users_limit, bots_limit, kb_limit, storage_limit) = (
        "unknown".to_string(),
        serde_json::Value::Null,
        serde_json::Value::Null,
        serde_json::Value::Null,
        serde_json::Value::Null,
    );

    Ok(Json(serde_json::json!({
        "plan_id": plan_id,
        "users": { "used": users_total, "limit": users_limit },
        "bots": { "used": bots_total, "limit": bots_limit },
        "kb_documents": { "used": kb_total, "limit": kb_limit },
        "storage_mb": { "used": storage_mb_val, "limit": storage_limit }
    })))
}
pub async fn handle_delete_organization(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, Json<serde_json::Value>)> {
    info!("Organization deletion requested");
    let locale = botcore::i18n::locale_from_headers(&headers);

    // No directory service (switched off in this edition, or not configured)
    // is a state of the deployment, not a server fault.
    let auth = state.auth_service.as_ref().ok_or_else(|| {
        (
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            Json(botcore::i18n::error_body(
                &locale,
                "error-org-auth-service-unavailable",
            )),
        )
    })?;

    let auth_service = auth.lock().await;

    let orgs_data = auth_service.list_organizations().await
        .map_err(|e| (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({
            "error": botsecurity::error_sanitizer::log_and_sanitize_json(&e, "main_module::routes::org_handlers::handle_get_organization", None)
        }))))?;

    let orgs = orgs_data
        .as_array()
        .cloned()
        .map_or_else(Default::default, |v| v);
    let org_id = orgs
        .first()
        .and_then(|o| o.get("id").or_else(|| o.get("orgId")))
        .and_then(|v| v.as_str())
        .unwrap_or("default");

    if org_id == "default" {
        return Err((
            axum::http::StatusCode::FORBIDDEN,
            Json(botcore::i18n::error_body(
                &locale,
                "error-org-default-delete",
            )),
        ));
    }

    // The transport error can embed the directory service URL, so log context only.
    if auth_service
        .http_delete(format!(
            "{}/v2/organizations/{}",
            auth_service.api_url(),
            org_id
        ))
        .await
        .is_err()
    {
        log::warn!("organization deletion in directory service failed");
    }

    let stack = botcore::shared::utils::get_stack_path();
    let settings_path =
        std::path::PathBuf::from(format!("{}/conf/directory/org-settings.json", stack));
    if let Err(e) = std::fs::remove_file(settings_path) {
        log::warn!("organization settings cleanup failed: {e}");
    }

    Ok(Json(
        serde_json::json!({"success": true, "message": format!("Organization {} deleted", org_id)}),
    ))
}
pub async fn handle_get_org_audit(
    State(_state): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, Json<serde_json::Value>)> {
    let stack = botcore::shared::utils::get_stack_path();
    let log_path = std::path::PathBuf::from(format!("{}/conf/directory/audit-log.json", stack));

    let entries: Vec<serde_json::Value> = std::fs::read_to_string(&log_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Default::default());

    let recent: Vec<serde_json::Value> = entries.into_iter().rev().take(50).collect();

    Ok(Json(serde_json::json!({
        "entries": recent,
        "total": recent.len()
    })))
}
pub async fn handle_export_org_data(
    State(state): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, Json<serde_json::Value>)> {
    info!("Organization data export requested");

    let mut export = serde_json::json!({
        "exported_at": chrono::Utc::now().to_rfc3339(),
        "users": [],
        "bots": [],
        "settings": {}
    });

    if let Some(auth) = state.auth_service.as_ref() {
        let auth_service = auth.lock().await;
        if let Ok(data) = auth_service.list_users(1000, 0).await {
            export["users"] = data;
        }
    }

    if let Ok(mut conn) = state.conn.get() {
        use botcore::shared::models::schema::bots::dsl::*;
        if let Ok(bot_list) = bots
            .limit(100)
            .load::<botcore::shared::models::core::Bot>(&mut conn)
        {
            let bot_names: Vec<serde_json::Value> = bot_list
                .iter()
                .map(|b| serde_json::json!({"id": b.id.to_string(), "name": b.name}))
                .collect();
            export["bots"] = serde_json::json!(bot_names);
        }
    }

    let stack = botcore::shared::utils::get_stack_path();
    let settings_path = format!("{}/conf/directory/org-settings.json", stack);
    if let Ok(settings_str) = std::fs::read_to_string(&settings_path) {
        if let Ok(settings) = serde_json::from_str::<serde_json::Value>(&settings_str) {
            export["settings"] = settings;
        }
    }

    let export_path = format!(
        "{}/tmp/org-export-{}.json",
        stack,
        chrono::Utc::now().timestamp()
    );
    if let Err(e) = std::fs::write(
        &export_path,
        serde_json::to_string_pretty(&export).map_or_else(
            |_| {
                log::warn!("defaulting after error at {}:{}", file!(), line!());
                Default::default()
            },
            |v| v,
        ),
    ) {
        log::warn!("organization export could not be written: {e}");
    }

    Ok(Json(serde_json::json!({
        "success": true,
        "message": "Export complete",
        "download_url": format!("/api/files/download?path={}", export_path)
    })))
}

/// #3623 — settings and contact bodies are arbitrary client JSON merged into
/// `org-settings.json`: SMTP/API keys, webhook secrets and contact PII must
/// never reach INFO. The operation and the number of fields stay visible.
fn settings_update_log_message(action: &str, body: &serde_json::Value) -> String {
    format!(
        "{action}: {} field(s)",
        body.as_object().map_or(0, |fields| fields.len())
    )
}

/// Emit one settings-update line at INFO with the redacted payload.
fn log_settings_update(action: &str, body: &serde_json::Value) {
    info!("{}", settings_update_log_message(action, body));
}

pub async fn handle_update_organization(
    State(_state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, Json<serde_json::Value>)> {
    // #3623 — the body is arbitrary client JSON merged into org-settings.json:
    // credential values (SMTP, API keys, webhook secrets) and contact PII must
    // never reach the log. Only the number of fields is operationally useful.
    log_settings_update("Organization settings update", &body);
    let locale = botcore::i18n::locale_from_headers(&headers);

    let stack = botcore::shared::utils::get_stack_path();
    let config_path = format!("{}/conf/directory/org-settings.json", stack);

    if let Some(parent) = std::path::Path::new(&config_path).parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            log::error!("Failed to create config directory: {}", e);
        }
    }

    let existing = std::fs::read_to_string(&config_path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));

    let mut merged = existing;
    if let (Some(obj), Some(patch)) = (merged.as_object_mut(), body.as_object()) {
        for (k, v) in patch {
            obj.insert(k.clone(), v.clone());
        }
    }

    if let Err(e) = std::fs::write(
        &config_path,
        serde_json::to_string_pretty(&merged).map_or_else(
            |_| {
                log::warn!("defaulting after error at {}:{}", file!(), line!());
                Default::default()
            },
            |v| v,
        ),
    ) {
        log::error!("Failed to save organization settings: {}", e);
        return Err((
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(botcore::i18n::error_body(
                &locale,
                "error-org-settings-save-failed",
            )),
        ));
    }

    append_audit_log(
        "settings_updated",
        &body
            .as_object()
            .map(|o| o.keys().cloned().collect::<Vec<_>>().join(","))
            .map_or_else(Default::default, |v| v),
    );

    Ok(Json(serde_json::json!({"success": true})))
}
pub(super) fn append_audit_log(action: &str, detail: &str) {
    let stack = botcore::shared::utils::get_stack_path();
    let log_path = format!("{}/conf/directory/audit-log.json", stack);

    if let Some(parent) = std::path::Path::new(&log_path).parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            log::warn!("audit log directory could not be created: {e}");
        }
    }

    let mut entries: Vec<serde_json::Value> = std::fs::read_to_string(&log_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Default::default());

    entries.push(serde_json::json!({
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "actor": "admin",
        "action": action,
        "detail": detail
    }));

    if entries.len() > 500 {
        entries = entries.split_off(entries.len() - 500);
    }

    if let Err(e) = std::fs::write(
        &log_path,
        serde_json::to_string_pretty(&entries).map_or_else(
            |_| {
                log::warn!("defaulting after error at {}:{}", file!(), line!());
                Default::default()
            },
            |v| v,
        ),
    ) {
        log::warn!("audit log could not be written: {e}");
    }
}
pub async fn handle_update_organization_contact(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, Json<serde_json::Value>)> {
    // #3623 — contact fields include PII; log the field count, not the values.
    log_settings_update("Organization contact update", &body);
    let result = handle_update_organization(State(state), headers, Json(body.clone())).await?;
    append_audit_log(
        "contact_updated",
        &body
            .as_object()
            .map(|o| o.keys().cloned().collect::<Vec<_>>().join(","))
            .map_or_else(Default::default, |v| v),
    );
    Ok(result)
}
pub async fn handle_update_organization_branding(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, Json<serde_json::Value>)> {
    // #3623 — branding shares the settings body, so log the field count too;
    // never `{:?}` the arbitrary client JSON.
    log_settings_update("Organization branding update", &body);
    let result = handle_update_organization(State(state), headers, Json(body.clone())).await?;
    append_audit_log(
        "branding_updated",
        &body
            .as_object()
            .map(|o| o.keys().cloned().collect::<Vec<_>>().join(","))
            .map_or_else(Default::default, |v| v),
    );
    Ok(result)
}

#[cfg(test)]
#[path = "handle_get_organization_tests.rs"]
mod tests;
