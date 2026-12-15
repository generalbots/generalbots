use super::*;

pub async fn list_templates_htmx(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => return axum::response::Html(r#"<div class="template-item">Please sign in</div>"#.to_string()),
    };

    let pool = state.pool.clone();
    let temps_result = tokio::task::spawn_blocking(move || {
        let mut db_conn = pool.get().map_err(|e| format!("DB connection error: {}", e))?;
        diesel::sql_query("SELECT id, name, subject_template, body_html_template FROM email_templates WHERE user_id = $1 OR user_id IS NULL ORDER BY name ASC")
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .get_results::<TemplateRow>(&mut db_conn)
            .map_err(|e| format!("Failed to load templates: {}", e))
    }).await;

    let temps = match temps_result {
        Ok(Ok(list)) => list,
        _ => Vec::new(),
    };

    if temps.is_empty() {
        return axum::response::Html(r#"<div class="template-item" onclick="useTemplate('welcome')"><h4>Welcome Email</h4><p>Standard welcome message for new contacts</p></div><div class="template-item" onclick="useTemplate('followup')"><h4>Follow Up</h4><p>General follow-up template</p></div><div class="template-item" onclick="useTemplate('meeting')"><h4>Meeting Request</h4><p>Request a meeting with scheduling options</p></div><p class="text-sm text-gray" style="margin-top: 1rem; text-align: center;">Click a template to use it</p>"#.to_string());
    }

    let mut html = String::new();
    use std::fmt::Write;
    for temp in temps {
        if let Err(e) = write!(html, r##"<div class="template-item" onclick="useTemplate('{}')"><h4>{}</h4><p class="text-sm text-gray">{}</p></div>"##, temp.id, temp.name, temp.subject_template) {
            log::warn!("Failed to render mail template row: {e}");
        }
    }
    if let Err(e) = writeln!(html, r#"<p class="text-sm text-gray" style="margin-top: 1rem; text-align: center;">Click a template to use it</p>"#) {
        log::warn!("Failed to render template hint: {e}");
    }

    axum::response::Html(html)
}
fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// A short, safe preview for the signature row. The delivered HTML never goes
/// into the list fragment: the stored plain text is what the user recognises.
fn signature_excerpt(plain: &str) -> String {
    let collapsed = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let excerpt = collapsed.chars().take(140).collect::<String>();
    escape_html(&excerpt)
}

pub async fn list_signatures_htmx(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => return axum::response::Html(r#"<div class="signature-item">Please sign in</div>"#.to_string()),
    };

    let pool = state.pool.clone();
    let sigs_result = tokio::task::spawn_blocking(move || {
        let mut db_conn = pool.get().map_err(|e| format!("DB connection error: {}", e))?;
        diesel::sql_query("SELECT id, name, content_plain, is_default FROM email_signatures WHERE user_id = $1 AND is_active = true ORDER BY is_default DESC, name ASC")
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .get_results::<SignatureRow>(&mut db_conn)
            .map_err(|e| format!("Failed to load signatures: {}", e))
    }).await;

    let sigs = match sigs_result {
        Ok(Ok(list)) => list,
        _ => Vec::new(),
    };

    if sigs.is_empty() {
        // Let the shared empty-state render "No signatures yet" and its
        // create action; fabricated rows used to fail when clicked.
        return axum::response::Html(String::new());
    }

    let mut html = String::new();
    use std::fmt::Write;
    for sig in sigs {
        let name = escape_html(&sig.name);
        let excerpt = signature_excerpt(&sig.content_plain);
        let default = if sig.is_default.unwrap_or(false) {
            r#"<span class="signature-item-default" data-i18n="mail-signature-default">Default</span>"#
        } else {
            ""
        };
        if let Err(e) = write!(
            html,
            r##"<div class="signature-item" data-signature-id="{id}">
  <button type="button" class="signature-item-main" onclick="useSignature('{id}')" data-i18n-title="mail-signature-insert" data-i18n-aria-label="mail-signature-insert">
    <span class="signature-item-title">{name}</span>
    <span class="text-sm text-gray">{excerpt}</span>
  </button>
  {default}
  <button type="button" class="btn-link" onclick="editSignature('{id}')" data-i18n="action-edit">Edit</button>
</div>"##,
            id = sig.id,
            name = name,
            excerpt = excerpt,
            default = default,
        ) {
            log::warn!("Failed to render mail signature row: {e}");
        }
    }

    axum::response::Html(html)
}
pub async fn list_rules_htmx(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => return axum::response::Html(r#"<div class="rule-item">Please sign in</div>"#.to_string()),
    };

    let pool = state.pool.clone();
    let rules_result = tokio::task::spawn_blocking(move || {
        let mut db_conn = pool.get().map_err(|e| format!("DB connection error: {}", e))?;
        diesel::sql_query("SELECT id, name, conditions_json, actions_json, is_active FROM email_rules WHERE user_id = $1 ORDER BY name ASC")
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .get_results::<RuleRow>(&mut db_conn)
            .map_err(|e| format!("Failed to load rules: {}", e))
    }).await;

    let rules = match rules_result {
        Ok(Ok(list)) => list,
        _ => Vec::new(),
    };

    if rules.is_empty() {
        return axum::response::Html(r#"<div class="rule-item"><div class="rule-header"><span class="rule-name">Auto-archive newsletters</span><label class="toggle-label"><input type="checkbox" checked><span class="toggle-switch"></span></label></div><p class="text-sm text-gray">From: *@newsletter.* → Archive</p></div><div class="rule-item"><div class="rule-header"><span class="rule-name">Label work emails</span><label class="toggle-label"><input type="checkbox" checked><span class="toggle-switch"></span></label></div><p class="text-sm text-gray">From: *@company.com → Label: Work</p></div>"#.to_string());
    }

    let mut html = String::new();
    use std::fmt::Write;
    for rule in rules {
        let checked = if rule.is_active { " checked" } else { "" };
        let active = if rule.is_active { "true" } else { "false" };
        let name = escape_html(&rule.name);
        // #3902 — the switch carries the rule's stable id and the state the
        // list query just read, so a flip can name one rule and roll back to
        // the last acknowledged value.
        if let Err(e) = write!(
            html,
            r##"<div class="rule-item" data-rule-id="{id}"><div class="rule-header"><span class="rule-name">{name}</span><label class="toggle-label"><input type="checkbox" class="rule-toggle" role="switch" data-rule-id="{id}" data-rule-active="{active}" aria-label="{name}"{checked}><span class="toggle-switch" aria-hidden="true"></span></label></div><p class="text-sm text-gray">If: {conditions} → Action: {actions}</p><p class="rule-status" data-rule-status role="status" aria-live="polite" hidden></p></div>"##,
            id = rule.id,
            name = name,
            active = active,
            checked = checked,
            conditions = escape_html(&rule.conditions_json),
            actions = escape_html(&rule.actions_json),
        ) {
            log::warn!("Failed to render mail rule row: {e}");
        }
    }

    axum::response::Html(html)
}

/// #3902 — persist one rule's enabled flag for the signed-in user. The reply
/// echoes the stored value so the list can show the acknowledged state.
pub async fn update_rule_status(
    State(state): State<Arc<AppState>>,
    Path(rule_id): Path<String>,
    headers: axum::http::HeaderMap,
    axum::Json(payload): axum::Json<serde_json::Value>,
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
    let Some(is_active) = payload.get("is_active").and_then(|value| value.as_bool()) else {
        return (
            StatusCode::BAD_REQUEST,
            axum::Json(serde_json::json!({ "success": false, "error": "is_active must be a boolean" })),
        )
            .into_response();
    };

    let pool = state.pool.clone();
    let update_result = tokio::task::spawn_blocking(move || -> Result<Option<RuleActiveRow>, String> {
        let mut db_conn = pool
            .get()
            .map_err(|e| format!("DB connection error: {e}"))?;
        // The user_id predicate is the ownership check: a rule id from another
        // account updates nothing and is reported as not found.
        match diesel::sql_query(
            "UPDATE email_rules SET is_active = $1, updated_at = NOW() WHERE id = $2 AND user_id = $3 RETURNING is_active",
        )
        .bind::<diesel::sql_types::Bool, _>(is_active)
        .bind::<diesel::sql_types::Uuid, _>(rule_id)
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result::<RuleActiveRow>(&mut db_conn)
        {
            Ok(row) => Ok(Some(row)),
            Err(diesel::result::Error::NotFound) => Ok(None),
            Err(e) => Err(format!("Failed to update rule: {e}")),
        }
    })
    .await;

    match update_result {
        Ok(Ok(Some(row))) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({
                "success": true,
                "id": rule_id,
                "is_active": row.is_active,
            })),
        )
            .into_response(),
        Ok(Ok(None)) => (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({ "success": false, "error": "Rule not found" })),
        )
            .into_response(),
        Ok(Err(e)) => {
            log::warn!("Failed to update mail rule {rule_id}: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                axum::Json(serde_json::json!({ "success": false, "error": "Database error" })),
            )
                .into_response()
        }
        Err(e) => {
            log::warn!("Failed to update mail rule task {rule_id}: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                axum::Json(serde_json::json!({ "success": false, "error": "Database error" })),
            )
                .into_response()
        }
    }
}

pub async fn create_rule(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    axum::Json(payload): axum::Json<serde_json::Value>,
) -> impl IntoResponse {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => return (StatusCode::UNAUTHORIZED, axum::Json(serde_json::json!({ "success": false, "error": "Unauthorized" }))).into_response(),
    };

    let name = payload.get("name").and_then(|v| v.as_str()).unwrap_or("Unnamed Rule").to_string();
    let condition = payload.get("condition").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let action = payload.get("action").and_then(|v| v.as_str()).unwrap_or("archive").to_string();

    let pool = state.pool.clone();
    let insert_result = tokio::task::spawn_blocking(move || {
        let mut db_conn = pool.get().map_err(|e| format!("DB connection error: {}", e))?;
        let bot_id = Uuid::nil();
        diesel::sql_query("INSERT INTO email_rules (id, user_id, bot_id, name, conditions_json, actions_json, is_active, priority, stop_processing, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, NOW(), NOW())")
            .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .bind::<diesel::sql_types::Uuid, _>(bot_id)
            .bind::<diesel::sql_types::Varchar, _>(&name)
            .bind::<diesel::sql_types::Text, _>(&condition)
            .bind::<diesel::sql_types::Text, _>(&action)
            .bind::<diesel::sql_types::Bool, _>(true)
            .bind::<diesel::sql_types::Integer, _>(0)
            .bind::<diesel::sql_types::Bool, _>(true)
            .execute(&mut db_conn)
            .map_err(|e| format!("Failed to insert rule: {}", e))
    }).await;

    match insert_result {
        Ok(Ok(_)) => (StatusCode::OK, axum::Json(serde_json::json!({ "success": true }))).into_response(),
        _ => (StatusCode::INTERNAL_SERVER_ERROR, axum::Json(serde_json::json!({ "success": false, "error": "Database error" }))).into_response(),
    }
}
pub async fn create_template(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    axum::Json(payload): axum::Json<serde_json::Value>,
) -> impl IntoResponse {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => return (StatusCode::UNAUTHORIZED, axum::Json(serde_json::json!({ "success": false, "error": "Unauthorized" }))).into_response(),
    };

    let name = payload.get("name").and_then(|v| v.as_str()).unwrap_or("Unnamed Template").to_string();
    let subject = payload.get("subject").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let body = payload.get("body").and_then(|v| v.as_str()).unwrap_or("").to_string();

    let pool = state.pool.clone();
    let insert_result = tokio::task::spawn_blocking(move || {
        let mut db_conn = pool.get().map_err(|e| format!("DB connection error: {}", e))?;
        let bot_id = Uuid::nil();
        diesel::sql_query("INSERT INTO email_templates (id, bot_id, user_id, name, subject_template, body_html_template, variables_json, is_shared, usage_count, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, NOW(), NOW())")
            .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
            .bind::<diesel::sql_types::Uuid, _>(bot_id)
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .bind::<diesel::sql_types::Varchar, _>(&name)
            .bind::<diesel::sql_types::Text, _>(&subject)
            .bind::<diesel::sql_types::Text, _>(&body)
            .bind::<diesel::sql_types::Text, _>("{}")
            .bind::<diesel::sql_types::Bool, _>(false)
            .bind::<diesel::sql_types::Integer, _>(0)
            .execute(&mut db_conn)
            .map_err(|e| format!("Failed to insert template: {}", e))
    }).await;

    match insert_result {
        Ok(Ok(_)) => (StatusCode::OK, axum::Json(serde_json::json!({ "success": true }))).into_response(),
        _ => (StatusCode::INTERNAL_SERVER_ERROR, axum::Json(serde_json::json!({ "success": false, "error": "Database error" }))).into_response(),
    }
}
