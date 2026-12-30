use super::*;

/// #3890 — the three built-in templates are real draft seeds: each row is a
/// button carrying its own subject and body, so a click needs no page-global
/// callback (the old inline handler named a function nothing defined).
/// Ids are stable because the client and the offline regression name them.
const BUILTIN_TEMPLATES: [(&str, &str, &str, &str, &str); 3] = [
    (
        "welcome",
        "Welcome Email",
        "Standard welcome message for new contacts",
        "Welcome to {{company}}",
        "<p>Hi {{name}},</p><p>Welcome aboard! Your account is ready, and I am here if you need anything.</p><p>To get started, reply to this message and tell me what you would like to set up first.</p><p>Best regards</p>",
    ),
    (
        "followup",
        "Follow Up",
        "General follow-up template",
        "Following up on our conversation",
        "<p>Hi {{name}},</p><p>I wanted to follow up on our last conversation and see whether you had any questions.</p><p>If it helps, I can send a short summary or propose the next steps.</p><p>Best regards</p>",
    ),
    (
        "meeting",
        "Meeting Request",
        "Request a meeting with scheduling options",
        "Meeting request",
        "<p>Hi {{name}},</p><p>Would you be available for a short meeting this week? I would like to align on priorities and next steps.</p><p>Please share two or three times that work for you, and I will send an invitation.</p><p>Best regards</p>",
    ),
];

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
        let mut html = String::new();
        use std::fmt::Write;
        for (id, name, description, subject, body) in BUILTIN_TEMPLATES {
            // A template row is a button: it is reachable by keyboard, has a
            // 44px target and carries the payload as data, never as a handler.
            if let Err(e) = write!(
                html,
                r##"<button type="button" class="template-item" data-template-id="{id}" data-template-name="{name}" data-template-subject="{subject}" data-template-body="{body}"><h4>{name}</h4><p class="text-sm text-gray">{description}</p></button>"##,
                id = id,
                name = escape_html(name),
                description = escape_html(description),
                subject = escape_html(subject),
                body = escape_html(body),
            ) {
                log::warn!("Failed to render built-in mail template row: {e}");
            }
        }
        if let Err(e) = writeln!(html, r#"<p class="text-sm text-gray" style="margin-top: 1rem; text-align: center;">Click a template to use it</p>"#) {
            log::warn!("Failed to render template hint: {e}");
        }
        return axum::response::Html(html);
    }

    let mut html = String::new();
    use std::fmt::Write;
    for temp in temps {
        // Saved rows carry the stored subject and body too, so the same
        // delegated handler fills the composer without another round trip.
        let name = escape_html(&temp.name);
        let subject = escape_html(&temp.subject_template);
        if let Err(e) = write!(html, r##"<button type="button" class="template-item" data-template-id="{id}" data-template-name="{name}" data-template-subject="{subject}" data-template-body="{body}"><h4>{name}</h4><p class="text-sm text-gray">{subject}</p></button>"##, id = temp.id, name = name, subject = subject, body = escape_html(&temp.body_html_template)) {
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
        Err(_) => {
            return axum::response::Html(
                r#"<div class="signature-item">Please sign in</div>"#.to_string(),
            )
                .into_response();
        }
    };

    let pool = state.pool.clone();
    let sigs_result = tokio::task::spawn_blocking(move || {
        crate::signature_list::load_active_signatures(&pool, user_id)
    })
    .await;

    let sigs = match sigs_result {
        Ok(Ok(list)) => list,
        Ok(Err(error)) => {
            log::error!("Failed to load mail signatures: {error}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                axum::response::Html(String::new()),
            )
                .into_response();
        }
        Err(error) => {
            log::error!("Failed to load mail signatures task: {error}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                axum::response::Html(String::new()),
            )
                .into_response();
        }
    };

    if sigs.is_empty() {
        // Let the shared empty-state render "No signatures yet" and its
        // create action; fabricated rows used to fail when clicked.
        return axum::response::Html(String::new()).into_response();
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

    axum::response::Html(html).into_response()
}
pub async fn list_rules_htmx(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => return axum::response::Html(r#"<div class="rule-item">Please sign in</div>"#.to_string()).into_response(),
    };

    let pool = state.pool.clone();
    let rules_result = tokio::task::spawn_blocking(move || {
        let mut db_conn = pool.get().map_err(|e| format!("DB connection error: {}", e))?;
        diesel::sql_query("SELECT id, name, conditions_json, actions_json, is_active FROM email_rules WHERE user_id = $1 ORDER BY name ASC")
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .get_results::<RuleRow>(&mut db_conn)
            .map_err(|e| format!("Failed to load rules: {}", e))
    }).await;

    // #3892 — an empty lookup is a real, successful empty list: return no rows
    // so the list host paints its localized "No rules yet" state. A failed
    // query is a 5xx so the shared list renderer paints its localized error
    // and retry action. Neither branch may invent sample rules.
    let rules = match rules_result {
        Ok(Ok(list)) => list,
        Ok(Err(error)) => {
            log::error!("Failed to load mail rules: {error}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                axum::response::Html(String::new()),
            )
                .into_response();
        }
        Err(error) => {
            log::error!("Failed to load mail rules task: {error}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                axum::response::Html(String::new()),
            )
                .into_response();
        }
    };

    if rules.is_empty() {
        return axum::response::Html(String::new()).into_response();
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
            r##"<div class="rule-item" data-rule-id="{id}"><div class="rule-header"><span class="rule-name">{name}</span><label class="toggle-label"><input type="checkbox" class="rule-toggle" role="switch" data-rule-id="{id}" data-rule-active="{active}" aria-label="{name}"{checked}><span class="toggle-switch" aria-hidden="true"></span></label><button type="button" class="btn-link rule-delete" onclick="deleteRule('{id}')" data-i18n="action-delete">Delete</button></div><p class="text-sm text-gray">If: {conditions} → Action: {actions}</p><p class="rule-status" data-rule-status role="status" aria-live="polite" hidden></p></div>"##,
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

    axum::response::Html(html).into_response()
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
    let default_bot = state.get_default_bot.clone();
    let insert_result = tokio::task::spawn_blocking(move || {
        let mut db_conn = pool.get().map_err(|e| format!("DB connection error: {}", e))?;
        let (branch_id, bot_id) = crate::models::workspace_ids(&mut db_conn, &default_bot)?;
        diesel::sql_query("INSERT INTO email_templates (id, bot_id, branch_id, user_id, name, subject_template, body_html_template, variables_json, is_shared, usage_count, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NOW(), NOW())")
            .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
            .bind::<diesel::sql_types::Uuid, _>(bot_id)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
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
