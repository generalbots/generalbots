/* =============================================================================
 * ui_fragments/minutes_app_forms.rs — POST handlers and ensure_*_table
 * =============================================================================*/
use super::*;
use crate::db;
use axum::http::HeaderMap;
use axum::Json;

pub(super) async fn complete_action(headers: HeaderMap, Path(id): Path<String>) -> Result<Html<String>, (StatusCode, String)> {
    let parsed = Uuid::parse_str(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id '{id}': {e}")))?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool: {e}")))?;
    let branch = botminutes::request_branch(&headers, &mut conn)?;
    ensure_actions_table(&mut conn).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let updated = diesel::sql_query("UPDATE minutes_actions SET status = 'done' WHERE id = $1 AND branch_id = $2")
        .bind::<diesel::sql_types::Uuid, _>(parsed)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(&mut conn)
        .map_err(db::map_diesel_err)?;
    if updated == 0 {
        return Err((StatusCode::NOT_FOUND, "Action not found".into()));
    }
    Ok(Html(r#"<span class="gb-ok">✓ <span data-i18n="minutes-status-done">Done</span></span>"#.to_string()))
}

pub(super) async fn update_document(headers: HeaderMap, Path(id): Path<String>) -> Result<Html<String>, (StatusCode, String)> {
    let parsed = Uuid::parse_str(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id '{id}': {e}")))?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool: {e}")))?;
    let branch = botminutes::request_branch(&headers, &mut conn)?;
    ensure_documents_table(&mut conn).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let updated = diesel::sql_query("UPDATE minutes_documents SET updated_at = NOW() WHERE id = $1 AND branch_id = $2")
        .bind::<diesel::sql_types::Uuid, _>(parsed)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(&mut conn)
        .map_err(db::map_diesel_err)?;
    if updated == 0 {
        return Err((StatusCode::NOT_FOUND, "Document not found".into()));
    }
    Ok(Html(r#"<span class="gb-ok">✓ <span data-i18n="label-updated">Updated</span></span>"#.to_string()))
}

pub(super) fn ensure_actions_table(conn: &mut diesel::PgConnection) -> Result<(), String> {
    let updated = diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS minutes_actions (
            id UUID PRIMARY KEY,
            title TEXT NOT NULL,
            owner TEXT NOT NULL DEFAULT '',
            due DATE,
            priority TEXT NOT NULL DEFAULT 'medium',
            status TEXT NOT NULL DEFAULT 'open',
            notes TEXT,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(conn)
    .map_err(|e| format!("{e}"))?;
    Ok(())
}

pub(super) fn ensure_documents_table(conn: &mut diesel::PgConnection) -> Result<(), String> {
    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS minutes_documents (
            id UUID PRIMARY KEY,
            meeting_id TEXT,
            title TEXT NOT NULL,
            content TEXT NOT NULL DEFAULT '',
            version BIGINT NOT NULL DEFAULT 1,
            status TEXT NOT NULL DEFAULT 'draft',
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(conn)
    .map_err(|e| format!("{e}"))?;
    Ok(())
}

/// `GET /suite/minutes/forms/meeting-modal` — the Agendar form the Upcoming
/// fragment links to. It used to be an unregistered route (#3042 D5), so the
/// "+ Agendar reunião" button inside the dashboard answered 404.
pub(super) async fn meeting_modal() -> Html<String> {
    Html(
        r##"<form class="min-modal-form" onsubmit="return submitMinuteForm(event, '/api/minutes/forms/meeting')">
  <h3 data-i18n="minutes-action-schedule">Schedule meeting</h3>
  <label><span data-i18n="minutes-label-title">Title</span> <input type="text" name="title" required></label>
  <label><span data-i18n="minutes-label-date">Date</span> <input type="date" name="date" required></label>
  <label><span data-i18n="minutes-label-time">Time</span> <input type="time" name="time" required></label>
  <label><span data-i18n="minutes-label-duration">Duration (min)</span> <input type="number" name="duration" value="30" min="5" required></label>
  <label><span data-i18n="minutes-label-location">Location</span> <input type="text" name="location" data-i18n-placeholder="minutes-placeholder-online" placeholder="Online"></label>
  <footer class="gb-form-actions">
    <button type="submit" class="gb-btn gb-btn-primary" data-i18n="minutes-action-schedule-submit">Schedule</button>
  </footer>
</form>"##
            .to_string(),
    )
}

/// `GET /suite/minutes/forms/edit/:id` — read/edit one minutes document.
/// The documents list's Editar button hit an unregistered route, so the ata
/// was unreadable for both users (#3042 D5).
pub(super) async fn edit_document(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Html<String>, (StatusCode, String)> {
    let parsed = Uuid::parse_str(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id '{id}': {e}")))?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool: {e}")))?;
    let branch = botminutes::request_branch(&headers, &mut conn)?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Text)] title: String,
        #[diesel(sql_type = diesel::sql_types::Text)] content: String,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
    }
    let row = diesel::sql_query("SELECT title, content, status FROM minutes_documents WHERE id = $1 AND branch_id = $2")
        .bind::<diesel::sql_types::Uuid, _>(parsed)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<Row>(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Minutes not found".to_string()))?;
    Ok(Html(format!(
        r##"<form class="min-modal-form" onsubmit="return submitMinuteForm(event, '/api/minutes/forms/document/{id}/save')">
  <h3>{title}</h3>
  <p class="min-muted"><span data-i18n="minutes-label-status">Status</span>: {status}</p>
  <label><span data-i18n="minutes-label-title">Title</span> <input type="text" name="title" value="{title}" required></label>
  <label><span data-i18n="minutes-label-content">Content</span> <textarea name="content" rows="8">{content}</textarea></label>
  <footer class="gb-form-actions">
    <button type="submit" class="gb-btn gb-btn-primary" data-i18n="action-save">Save</button>
  </footer>
</form>"##,
        id = htmx_escape(&id),
        title = htmx_escape(&row.title),
        content = htmx_escape(&row.content),
        status = htmx_escape(&row.status),
    )))
}

/// `POST /api/minutes/forms/document/:id/save` — persist the edit form.
pub(super) async fn save_document(
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let parsed = Uuid::parse_str(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id '{id}': {e}")))?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool: {e}")))?;
    let branch = botminutes::request_branch(&headers, &mut conn)?;
    let title = req.get("title").and_then(|v| v.as_str()).map(str::to_string);
    let content = req.get("content").and_then(|v| v.as_str()).map(str::to_string);
    let updated = diesel::sql_query(
        "UPDATE minutes_documents SET \
         title = COALESCE($2, title), content = COALESCE($3, content), \
         version = version + 1, updated_at = NOW() WHERE id = $1 AND branch_id = $4",
    )
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(title)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(content)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    if updated == 0 {
        return Err((StatusCode::NOT_FOUND, "Document not found".into()));
    }
    Ok(Json(serde_json::json!({ "ok": true, "id": parsed })))
}

/// `POST /api/minutes/forms/document/:id/approve` — the documents list's
/// Aprovar button had no route (#3042 D5); approval bumps the version so the
/// trail shows the review.
pub(super) async fn approve_document(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Html<String>, (StatusCode, String)> {
    let parsed = Uuid::parse_str(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id '{id}': {e}")))?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool: {e}")))?;
    let branch = botminutes::request_branch(&headers, &mut conn)?;
    let updated = diesel::sql_query(
        "UPDATE minutes_documents SET status = 'approved', version = version + 1, \
         updated_at = NOW() WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    if updated == 0 {
        return Err((StatusCode::NOT_FOUND, "Document not found".into()));
    }
    Ok(Html(r#"<span class="gb-ok">✓ <span data-i18n="minutes-status-approved">Approved</span></span>"#.to_string()))
}

/// `POST /api/minutes/forms/template/:name` — create a minutes document from
/// one of the gallery templates. The gallery's button answered 404 (#3042 D5).
pub(super) async fn apply_template(
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (title, content) = match name.as_str() {
        "standup" => (
            "Daily stand-up",
            "What I did yesterday\nWhat I will do today\nBlockers\n",
        ),
        "1on1" => (
            "Quarterly 1:1",
            "Wins and challenges\nCareer goals\nMutual feedback\n",
        ),
        "retro" | "retrospective" => (
            "Retrospective",
            "What went well\nWhat to improve\nActions\n",
        ),
        other => {
            return Err((
                StatusCode::NOT_FOUND,
                format!("Template '{other}' not found"),
            ))
        }
    };
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool: {e}")))?;
    let branch = botminutes::request_branch(&headers, &mut conn)?;
    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO minutes_documents (id, title, kind, content, version, created_at, updated_at, branch_id) \
         VALUES ($1, $2, 'minutes', $3, 1, NOW(), NOW(), $4)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(title)
    .bind::<diesel::sql_types::Text, _>(content)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(serde_json::json!({ "ok": true, "id": id })))
}
