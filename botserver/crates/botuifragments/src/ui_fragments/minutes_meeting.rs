/* =============================================================================
 * ui_fragments/minutes_meeting.rs — #3377 one meeting's Minutes, embedded in
 * Meet's meeting details (attendees, decisions, actions, signatures).
 * =============================================================================*/
use super::*;
use axum::Json;
use axum::extract::Path;
use axum::http::HeaderMap;
use crate::db;
use botminutes::handlers as minutes;

use super::minutes_app_forms::ensure_actions_table;

/// #3377 — one meeting's Minutes, embedded in Meet's meeting details.
///
/// It binds notes/documents, attendees, actions (owner + due date) and
/// signatures to that one meeting, and links into the full Minutes app (with
/// its searchable historical/unlinked tabs) without leaving the meeting.
pub(super) async fn meeting_minutes(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Html<String>, (StatusCode, String)> {
    let Ok(meeting_id) = uuid::Uuid::parse_str(&id) else {
        return Ok(Html(format!(
            "<div class=\"gb-empty\" data-i18n=\"minutes-meeting-invalid\">Invalid meeting: {}</div>",
            htmx_escape(&id)
        )));
    };
    let branch = botcore::shared::tenant::branch_from_claims(&headers).unwrap_or_default();
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool: {e}")))?;
    ensure_actions_table(&mut conn).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;

    #[derive(diesel::QueryableByName)]
    struct MeetingRow {
        #[diesel(sql_type = diesel::sql_types::Text)] title: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] meeting_date: chrono::DateTime<chrono::Utc>,
        #[diesel(sql_type = diesel::sql_types::BigInt)] duration_minutes: i64,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
    }
    let meetings: Vec<MeetingRow> = diesel::sql_query(
        "SELECT title, meeting_date, duration_minutes, status FROM minutes_meetings \
         WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(meeting_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let Some(meeting) = meetings.into_iter().next() else {
        return Ok(Html(format!(
            "<div class=\"gb-empty\" data-i18n=\"minutes-meeting-not-found\">Meeting not found: {}</div>",
            htmx_escape(&id)
        )));
    };

    #[derive(diesel::QueryableByName)]
    struct DocRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: uuid::Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] title: String,
        #[diesel(sql_type = diesel::sql_types::Text)] kind: String,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] updated_at: chrono::DateTime<chrono::Utc>,
    }
    let documents: Vec<DocRow> = diesel::sql_query(
        "SELECT id, title, kind, status, updated_at FROM minutes_documents \
         WHERE meeting_id = $1 AND branch_id = $2 ORDER BY updated_at DESC",
    )
    .bind::<diesel::sql_types::Uuid, _>(meeting_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;

    #[derive(diesel::QueryableByName)]
    struct ActionRow {
        #[diesel(sql_type = diesel::sql_types::Text)] title: String,
        #[diesel(sql_type = diesel::sql_types::Text)] owner: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
        due: Option<chrono::DateTime<chrono::Utc>>,
        #[diesel(sql_type = diesel::sql_types::Text)] priority: String,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
    }
    let actions: Vec<ActionRow> = diesel::sql_query(
        "SELECT title, owner, due, priority, status FROM minutes_actions \
         WHERE meeting_id = $1 AND branch_id = $2 ORDER BY created_at DESC",
    )
    .bind::<diesel::sql_types::Uuid, _>(meeting_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;

    #[derive(diesel::QueryableByName)]
    struct SignatureRow {
        #[diesel(sql_type = diesel::sql_types::Text)] signer: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] signed_at: chrono::DateTime<chrono::Utc>,
    }
    let signatures: Vec<SignatureRow> = diesel::sql_query(
        "SELECT s.signer, s.signed_at FROM minutes_signatures s \
         JOIN minutes_documents d ON d.id = s.document_id \
         WHERE d.meeting_id = $1 AND s.branch_id = $2 ORDER BY s.signed_at DESC",
    )
    .bind::<diesel::sql_types::Uuid, _>(meeting_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;

    let attendees = match minutes::list_attendance(headers, axum::extract::Path(meeting_id)).await {
        Ok(Json(value)) => value
            .get("items")
            .and_then(|items| items.as_array())
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|row| {
                let name = row.get("attendee").and_then(|v| v.as_str()).unwrap_or("");
                let status = row.get("status").and_then(|v| v.as_str()).unwrap_or("");
                format!(
                    "<li><span>{}</span><span class=\"min-badge\">{}</span></li>",
                    htmx_escape(name),
                    htmx_escape(status),
                )
            })
            .collect::<Vec<_>>(),
        Err((_, e)) => vec![format!("<li class=\"gb-empty\">{}</li>", htmx_escape(&e))],
    };
    let attendee_list = if attendees.is_empty() {
        "<li class=\"gb-empty\" data-i18n=\"minutes-meeting-empty-attendees\">No attendee recorded.</li>".to_string()
    } else {
        attendees.join("")
    };

    let decision_list = if documents.is_empty() {
        "<li class=\"gb-empty\" data-i18n=\"minutes-meeting-empty-decisions\">No minutes or decision linked.</li>".to_string()
    } else {
        documents
            .iter()
            .map(|doc| {
                format!(
                    "<li><button class=\"gb-btn gb-btn-link\" hx-get=\"/suite/minutes/forms/edit/{id}\" hx-target=\"#min-edit-modal\" hx-swap=\"innerHTML\">{title}</button>\
                     <span class=\"min-badge\">{kind}</span><span class=\"min-badge\">{status}</span>\
                     <time datetime=\"{updated}\">{updated}</time></li>",
                    id = doc.id,
                    title = htmx_escape(&doc.title),
                    kind = htmx_escape(&doc.kind),
                    status = htmx_escape(&doc.status),
                    updated = doc.updated_at.format("%Y-%m-%d %H:%M"),
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };

    let action_rows = if actions.is_empty() {
        "<tr><td colspan=\"5\" class=\"gb-empty\" data-i18n=\"minutes-meeting-empty-actions\">No action linked.</td></tr>".to_string()
    } else {
        actions
            .iter()
            .map(|action| {
                let due = action
                    .due
                    .map(|d| d.format("%Y-%m-%d").to_string())
                    .unwrap_or_else(|| "—".to_string());
                format!(
                    "<tr><td>{title}</td><td>{owner}</td><td>{due}</td><td>{priority}</td><td>{status}</td></tr>",
                    title = htmx_escape(&action.title),
                    owner = htmx_escape(&action.owner),
                    due = due,
                    priority = htmx_escape(&action.priority),
                    status = htmx_escape(&action.status),
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };

    let signature_list = if signatures.is_empty() {
        "<li class=\"gb-empty\" data-i18n=\"minutes-meeting-empty-signatures\">No signature recorded.</li>".to_string()
    } else {
        signatures
            .iter()
            .map(|sig| {
                format!(
                    "<li><span>{}</span><time datetime=\"{}\">{}</time></li>",
                    htmx_escape(&sig.signer),
                    sig.signed_at.format("%Y-%m-%d %H:%M"),
                    sig.signed_at.format("%Y-%m-%d %H:%M"),
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };

    Ok(Html(format!(
        r##"<section class="min-meeting" id="min-meeting-{id}" data-meeting-id="{id}"
  hx-get="/suite/minutes/fragments/meeting/{id}" hx-trigger="every 60s" hx-swap="outerHTML">
  <header class="min-meeting-head">
    <h4>{title}</h4>
    <span class="min-badge">{status}</span>
    <time datetime="{date}">{date} · {duration} min</time>
  </header>
  <div class="min-meeting-panels">
    <section><h5 data-i18n="minutes-meeting-attendees">Attendees</h5><ul class="min-att-list">{attendees}</ul></section>
    <section>
      <h5 data-i18n="minutes-meeting-decisions">Notes and decisions</h5>
      <div class="min-live-notes" data-minutes-notes data-meeting-id="{id}">
        <label class="min-live-notes-label"><span data-i18n="minutes-live-notes">Live notes</span>
          <textarea class="min-live-notes-text" rows="4" data-minutes-notes-text data-i18n-placeholder="minutes-live-notes-placeholder" placeholder="Write notes for this meeting. Select a line to turn it into a decision or follow-up."></textarea>
        </label>
        <div class="min-live-notes-actions">
          <button type="button" class="gb-btn" data-minutes-to-decision data-i18n="minutes-to-decision">Turn selection into decision</button>
          <button type="button" class="gb-btn" data-minutes-to-followup data-i18n="minutes-to-followup">Turn selection into follow-up</button>
          <button type="button" class="gb-btn" data-minutes-ask data-i18n="minutes-draft-followups">Draft follow-ups in Chat</button>
        </div>
        <p class="min-live-notes-status" data-minutes-notes-status role="status" aria-live="polite"></p>
      </div>
      <ul class="min-doc-list">{decisions}</ul>
      <!-- #3537 — a decision is captured in the meeting and lands in the list above. -->
      <form class="min-inline-form" data-minutes-inline-form data-minutes-endpoint="/api/minutes/forms/document">
        <input type="hidden" name="meeting_id" value="{id}">
        <input type="hidden" name="kind" value="decision">
        <label><span data-i18n="minutes-decision-label">Decision</span>
          <input type="text" name="title" required data-i18n-placeholder="minutes-decision-placeholder" placeholder="What was decided?"></label>
        <label><span data-i18n="minutes-decision-context">Context (optional)</span>
          <textarea name="content" rows="2"></textarea></label>
        <footer class="min-inline-actions">
          <button type="submit" class="gb-btn gb-btn-primary" data-i18n="minutes-decision-save">Record decision</button>
          <span class="min-inline-status" role="status" aria-live="polite"></span>
        </footer>
      </form>
    </section>
    <section>
      <h5 data-i18n="minutes-meeting-actions">Actions (owner, due date)</h5>
      <div class="gb-table-wrapper"><table class="gb-table">
        <thead><tr><th data-i18n="minutes-label-title">Title</th><th data-i18n="minutes-col-owner">Owner</th><th data-i18n="minutes-col-due">Due date</th><th data-i18n="minutes-col-priority">Priority</th><th data-i18n="minutes-label-status">Status</th></tr></thead>
        <tbody>{actions}</tbody>
      </table></div>
      <!-- #3537 — a follow-up assigned here is bound to this meeting. -->
      <form class="min-inline-form" data-minutes-inline-form data-minutes-endpoint="/api/minutes/forms/action">
        <input type="hidden" name="meeting_id" value="{id}">
        <div class="min-inline-row">
          <label><span data-i18n="minutes-followup-label">Follow-up</span>
            <input type="text" name="title" required data-i18n-placeholder="minutes-followup-placeholder" placeholder="What must be done?"></label>
          <label><span data-i18n="minutes-followup-owner">Owner</span>
            <input type="text" name="owner" required data-i18n-placeholder="minutes-followup-owner-placeholder" placeholder="Name or email"></label>
        </div>
        <div class="min-inline-row">
          <label><span data-i18n="minutes-followup-due">Due date</span>
            <input type="date" name="due"></label>
          <label><span data-i18n="minutes-followup-priority">Priority</span>
            <select name="priority">
              <option value="low" data-i18n="minutes-priority-low">Low</option>
              <option value="medium" selected data-i18n="minutes-priority-medium">Medium</option>
              <option value="high" data-i18n="minutes-priority-high">High</option>
              <option value="critical" data-i18n="minutes-priority-critical">Critical</option>
            </select></label>
        </div>
        <footer class="min-inline-actions">
          <button type="submit" class="gb-btn gb-btn-primary" data-i18n="minutes-followup-save">Assign follow-up</button>
          <span class="min-inline-status" role="status" aria-live="polite"></span>
        </footer>
      </form>
    </section>
    <section><h5 data-i18n="minutes-meeting-signatures">Signatures</h5><ul class="min-sig-list">{signatures}</ul></section>
  </div>
  <footer class="min-card-actions">
    <button class="gb-btn gb-btn-primary" type="button"
      onclick="if(window.openDeepLink){{window.openDeepLink('minutes',{{meeting_id:'{id}'}})}}else{{location.href='/suite/minutes/minutes.html?meeting_id={id}'}}" data-i18n="minutes-meeting-open">Open Minutes</button>
    <a class="gb-btn" href="/suite/minutes/minutes.html?meeting_id={id}" data-i18n="minutes-meeting-search">Search minutes</a>
  </footer>
</section>"##,
        id = meeting_id,
        title = htmx_escape(&meeting.title),
        status = htmx_escape(&meeting.status),
        date = meeting.meeting_date.format("%Y-%m-%d %H:%M"),
        duration = meeting.duration_minutes,
        attendees = attendee_list,
        decisions = decision_list,
        actions = action_rows,
        signatures = signature_list,
    )))
}
