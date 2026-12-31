/* =============================================================================
 * ui_fragments/minutes_app.rs — meetings, transcripts, documents
 * =============================================================================*/
use super::*;
use axum::Json;
use axum::http::HeaderMap;
use crate::db;
use botminutes::handlers as minutes;

use super::minutes_app_forms::{
    apply_template, approve_document, complete_action, edit_document, ensure_actions_table,
    meeting_modal, save_document, update_document,
};

pub fn configure<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/suite/minutes/fragments/upcoming", get(upcoming))
        .route("/suite/minutes/fragments/live", get(live))
        .route("/suite/minutes/fragments/transcripts", get(transcripts))
        .route("/suite/minutes/fragments/documents", get(documents))
        .route("/suite/minutes/fragments/actions", get(actions))
        .route("/suite/minutes/fragments/templates", get(templates))
        .route("/suite/minutes/fragments/signatures", get(signatures))
        .route("/suite/minutes/fragments/attendance/:id", get(attendance))
        // #3377 — the meeting details embedded in Meet render this fragment:
        // attendees, decisions/documents, actions and signatures for one
        // meeting, plus the link into the full Minutes app.
        .route("/suite/minutes/fragments/meeting/:id", get(super::minutes_meeting::meeting_minutes))
        .route("/suite/minutes/forms/meeting-modal", get(meeting_modal))
        .route("/suite/minutes/forms/edit/:id", get(edit_document))
        .route("/api/minutes/forms/document/:id/approve", post(approve_document))
        .route("/api/minutes/forms/document/:id/save", post(save_document))
        .route("/api/minutes/forms/template/:name", post(apply_template))
        .route("/api/minutes/forms/action/:id/done", post(complete_action))
        .route("/api/minutes/forms/document/:id", post(update_document))
}

async fn upcoming(headers: HeaderMap) -> Result<Html<String>, (StatusCode, String)> {
    match minutes::list_meetings(headers).await {
        Ok(Json(value)) => {
            let items = value.get("items").cloned().unwrap_or(serde_json::Value::Array(vec![]));
            if let Some(arr) = items.as_array() {
                if arr.is_empty() {
                    return Ok(Html(render_meetings_empty()));
                }
                let count = arr.len();
                let cards = arr.iter().map(|m| {
                    let id = m.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    let title = m.get("title").and_then(|v| v.as_str()).unwrap_or("");
                    let date_full = m.get("date").and_then(|v| v.as_str()).unwrap_or("");
                    // The card shows a calendar date; the API sends RFC 3339.
                    let date = date_full.split('T').next().unwrap_or(date_full);
                    let time = m.get("time").and_then(|v| v.as_str()).unwrap_or("");
                    let dur = m.get("duration_minutes").and_then(|v| v.as_u64()).unwrap_or(30);
                    let loc = m.get("location").and_then(|v| v.as_str()).unwrap_or("Online");
                    let status = m.get("status").and_then(|v| v.as_str()).unwrap_or("scheduled");
                    let parts: Vec<String> = m.get("participants")
                        .and_then(|v| v.as_array())
                        .map(|a| a.iter().filter_map(|p| p.get("name").and_then(|n| n.as_str()).map(String::from)).collect())
                        .unwrap_or_else(Vec::new);
                    render_meeting_card(&MeetingCard {
                        id,
                        title,
                        date,
                        time,
                        duration_minutes: dur,
                        location: &loc,
                        status: &status,
                        participants: &parts,
                    })
                }).collect::<String>();
                Ok(Html(format!(
                    r##"<div class="min-upcoming" data-count="{count}" hx-get="/suite/minutes/fragments/upcoming" hx-trigger="every 60s" hx-swap="outerHTML">
  <header class="gb-toolbar">
<button class="gb-btn gb-btn-primary" hx-get="/suite/minutes/forms/meeting-modal" hx-target="#min-meeting-modal" hx-swap="innerHTML">+ <span data-i18n="minutes-action-schedule">Schedule meeting</span></button>
  </header>
  <div class="min-meeting-grid">{cards}</div>
</div>"##,
                    cards = cards,
                    count = count,
                )))
            } else {
                Ok(Html(render_meetings_empty()))
            }
        }
        Err((_, e)) => Ok(Html(err_fragment(&format!("meetings: {e}")))),
    }
}

fn render_meetings_empty() -> String {
    r##"<div class="gb-empty">
  <div class="gb-empty-icon">📅</div>
  <h3 data-i18n="minutes-state-empty-title">No meetings scheduled</h3>
  <p data-i18n="minutes-upcoming-empty-desc">Use the button above to create one.</p>
</div>"##.to_string()
}

/// One meeting as the minutes dashboard renders it.
#[derive(Clone, Copy)]
struct MeetingCard<'a> {
    id: &'a str,
    title: &'a str,
    date: &'a str,
    time: &'a str,
    duration_minutes: u64,
    location: &'a str,
    status: &'a str,
    participants: &'a [String],
}

fn render_meeting_card(card: &MeetingCard<'_>) -> String {
    let MeetingCard {
        id,
        title,
        date,
        time,
        duration_minutes: dur,
        location: loc,
        status,
        participants: parts,
    } = *card;
    let participants = if parts.is_empty() {
        String::new()
    } else {
        format!(
            r#"<div class="min-participant-list">{}</div>"#,
            parts.iter().map(|p| format!(r#"<span class="min-participant">{}</span>"#, htmx_escape(p))).collect::<String>()
        )
    };
    let cls = match status { "active" => "active", "completed" => "completed", _ => "scheduled" };
    format!(
        r##"<article class="min-card" data-id="{id}">
  <header><h4>{title}</h4><span class="min-badge {cls}">{status}</span></header>
  <dl>
<dt data-i18n="minutes-label-date">Date</dt><dd>{date}</dd>
<dt data-i18n="minutes-label-time">Time</dt><dd>{time} ({dur} min)</dd>
<dt data-i18n="minutes-label-location">Location</dt><dd>{loc}</dd>
  </dl>
  {participants}
  <footer class="min-card-actions">
<button class="gb-btn gb-btn-primary" hx-post="/api/minutes/forms/meeting/start/{id}" hx-swap="none"><span data-i18n="minutes-action-start">Start</span></button>
<button class="gb-btn" hx-get="/suite/minutes/fragments/attendance/{id}" hx-target="#min-attendance-modal" hx-swap="innerHTML"><span data-i18n="minutes-attendance-button">Attendance</span></button>
<button class="gb-btn" type="button" data-i18n="minutes-meeting-open"
  onclick="if(window.minutesOpenMeeting){{window.minutesOpenMeeting('{id}')}}else if(window.openDeepLink){{window.openDeepLink('minutes',{{meeting_id:'{id}'}})}}else{{location.href='/suite/minutes/minutes.html?meeting_id={id}'}}">Open Minutes</button>
  </footer>
  <!-- #3377 — Minutes embedded in the meeting details: notes/decisions,
       attendees, owners/due dates and signatures are bound to this meeting. -->
  <div class="min-card-minutes" hx-get="/suite/minutes/fragments/meeting/{id}" hx-trigger="revealed" hx-target="this"></div>
</article>"##,
        id = htmx_escape(id),
        title = htmx_escape(title),
        cls = cls,
        status = htmx_escape(status),
        date = htmx_escape(date),
        time = htmx_escape(time),
        dur = dur,
        loc = htmx_escape(loc),
        participants = participants,
    )
}

/// #3049 — the live panel shows the branch's real in-progress meeting. The
/// previous fragment hard-coded a rehearsal (Alice/Bruno, fake transcript and
/// AI summary), which read as data that never existed.
async fn live(headers: HeaderMap) -> Result<Html<String>, (StatusCode, String)> {
    let empty = Html(
        r##"<section class="min-live" hx-get="/suite/minutes/fragments/live" hx-trigger="every 30s" hx-swap="outerHTML">
  <div class="gb-empty" data-i18n="minutes-live-empty">No meeting in progress.</div>
</section>"##
            .to_string(),
    );
    let Json(value) = minutes::list_meetings(headers).await?;
    let arr = value
        .get("items")
        .and_then(|items| items.as_array())
        .cloned()
        .unwrap_or_else(Default::default);
    let Some(meeting) = arr.iter().find(|m| {
        matches!(
            m.get("status").and_then(|s| s.as_str()),
            Some("in_progress" | "live" | "recording")
        )
    }) else {
        return Ok(empty);
    };
    let title = match meeting
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(value) => htmx_escape(value),
        None => i18n_span("minutes-live-default-title", "Meeting in progress"),
    };
    let started = meeting
        .get("date")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let participants: String = meeting
        .get("participants")
        .and_then(|v| v.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|p| p.get("name").and_then(|n| n.as_str()))
                .map(|name| format!("<li class=\"online\">{}</li>", htmx_escape(name)))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_else(Default::default);
    Ok(Html(format!(
        r##"<section class="min-live" hx-get="/suite/minutes/fragments/live" hx-trigger="every 30s" hx-swap="outerHTML">
  <header class="min-live-header">
<h3>{title}</h3>
<span class="min-rec-dot"></span>
<span id="min-timer">{started}</span>
  </header>
  <div class="min-live-grid">
<article class="min-live-transcript">
  <p class="min-live-placeholder" data-i18n="minutes-live-transcript-placeholder">The transcript appears on the Transcripts tab when the meeting ends.</p>
</article>
<aside class="min-live-side">
  <h4 data-i18n="minutes-live-participants">Participants</h4>
  <ul class="min-participants-list">{participants}</ul>
</aside>
  </div>
</section>"##,
        title = title,
        started = htmx_escape(&started),
        participants = participants,
    )))
}

async fn transcripts(headers: HeaderMap) -> Result<Html<String>, (StatusCode, String)> {
    match minutes::list_transcripts(headers).await {
        Ok(Json(value)) => {
            let items = value.get("items").cloned().unwrap_or(serde_json::Value::Array(vec![]));
            let arr = items.as_array().cloned().unwrap_or_else(Vec::new);
            if arr.is_empty() {
                return Ok(Html(r#"<div class="gb-empty" data-i18n="minutes-transcripts-empty">No transcripts available.</div>"#.to_string()));
            }
            let cards = arr.iter().filter_map(|t| {
                let meeting_id = t.get("meeting_id").and_then(|v| v.as_str()).unwrap_or("");
                let meeting = t.get("title").and_then(|v| v.as_str()).filter(|v| !v.trim().is_empty()).or_else(|| t.get("meeting_id").and_then(|v| v.as_str()))?;
                let content = t.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let created = t.get("created_at").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let wc = t.get("word_count").and_then(|v| v.as_u64()).unwrap_or(0);
                let meeting_params = htmx_escape(&serde_json::json!({ "meeting": meeting }).to_string());
                let word_params = htmx_escape(&serde_json::json!({ "count": wc }).to_string());
                let draft_button = if uuid::Uuid::parse_str(meeting_id).is_ok() {
                    format!(r##"<button type="button" class="gb-btn gb-btn-primary" data-minutes-draft-transcript="1" data-meeting-id="{meeting_id}" data-meeting-title="{meeting_title}"><span data-i18n="minutes-generate-draft">Generate draft</span></button>"##,
                        meeting_id = htmx_escape(meeting_id),
                        meeting_title = htmx_escape(meeting))
                } else { String::new() };
                Some(format!(
                    r##"<article class="min-card">
  <header><h4 data-i18n="minutes-transcript-meeting" data-i18n-params='{meeting_params}'>Meeting {meeting}</h4><span class="min-badge active" data-i18n="minutes-transcript-word-count" data-i18n-params='{word_params}'>{wc} words</span></header>
  <p class="min-muted">{created}</p>
  <pre class="min-transcript">{content}</pre>
  {draft_button}
</article>"##,
                    meeting = htmx_escape(&meeting),
                    wc = wc,
                    created = htmx_escape(&created),
                    content = htmx_escape(&content),
                    draft_button = draft_button,
                    meeting_params = meeting_params,
                    word_params = word_params,
                ))
            }).collect::<String>();
            Ok(Html(format!(
                r##"<div class="min-transcripts" hx-get="/suite/minutes/fragments/transcripts" hx-trigger="every 60s" hx-swap="outerHTML">
  <header class="gb-toolbar">
<input type="search" name="q" data-i18n-placeholder="minutes-transcripts-search-placeholder" placeholder="Search transcripts…" hx-get="/suite/minutes/fragments/transcripts" hx-trigger="keyup delay:300ms changed" hx-target="#min-transcripts-body" hx-swap="innerHTML" class="gb-search">
<button class="gb-btn" data-i18n="minutes-export-csv">Export CSV</button>
  </header>
  <div id="min-transcripts-body" class="min-card-grid">{cards}</div>
</div>"##,
                cards = cards,
            )))
        }
        Err((_, e)) => Ok(Html(err_fragment(&format!("transcripts: {e}")))),
    }
}

async fn documents(headers: HeaderMap) -> Result<Html<String>, (StatusCode, String)> {
    match minutes::list_documents(headers).await {
        Ok(Json(value)) => {
            let items = value.get("items").cloned().unwrap_or(serde_json::Value::Array(vec![]));
            let arr = items.as_array().cloned().unwrap_or_else(Vec::new);
            if arr.is_empty() {
                return Ok(Html(r#"<div class="gb-empty" data-i18n="minutes-documents-empty">No minutes generated.</div>"#.to_string()));
            }
            let rows = arr.iter().filter_map(|d| {
                let id = d.get("id")?.as_str()?.to_string();
                let title = d.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let status = d.get("status").and_then(|v| v.as_str()).unwrap_or("draft").to_string();
                let v = d.get("version").and_then(|x| x.as_u64()).unwrap_or(1);
                let updated = d.get("updated_at").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let cls = if status == "approved" { "ok" } else if status == "signed" { "purple" } else { "warn" };
                Some(format!(
                    r##"<tr>
<td>{title}</td><td>v{v}</td><td><span class="gb-badge {cls}">{status}</span></td><td>{updated}</td>
<td>
  <button class="gb-btn" hx-get="/suite/minutes/forms/edit/{id}" hx-target="#min-edit-modal" hx-swap="innerHTML"><span data-i18n="action-edit">Edit</span></button>
  <button class="gb-btn gb-btn-success" hx-post="/api/minutes/forms/document/{id}/approve" hx-swap="none" hx-trigger="click" hx-on::after-request="htmx.ajax('GET', '/suite/minutes/fragments/documents', '#min-documents-body')"><span data-i18n="action-approve">Approve</span></button>
</td>
</tr>"##,
                    id = htmx_escape(&id),
                    title = htmx_escape(&title),
                    v = v,
                    status = htmx_escape(&status),
                    cls = cls,
                    updated = htmx_escape(&updated),
                ))
            }).collect::<String>();
            Ok(Html(format!(
                r##"<div class="min-documents" hx-get="/suite/minutes/fragments/documents" hx-trigger="every 30s" hx-swap="outerHTML">
  <header class="gb-toolbar">
<input type="search" name="q" data-i18n-placeholder="minutes-documents-search-placeholder" placeholder="Search minutes…" class="gb-search" hx-get="/suite/minutes/fragments/documents" hx-trigger="keyup delay:300ms changed" hx-target="#min-documents-body" hx-swap="innerHTML">
  </header>
  <div id="min-documents-body" class="gb-table-wrapper"><table class="gb-table">
<thead><tr><th data-i18n="minutes-label-title">Title</th><th data-i18n="minutes-col-version">Version</th><th data-i18n="minutes-label-status">Status</th><th data-i18n="minutes-col-updated">Updated</th><th data-i18n="minutes-col-actions">Actions</th></tr></thead>
<tbody>{rows}</tbody>
  </table></div>
</div>"##,
                rows = rows,
            )))
        }
        Err((_, e)) => Ok(Html(err_fragment(&format!("documents: {e}")))),
    }
}

async fn actions(headers: HeaderMap) -> Result<Html<String>, (StatusCode, String)> {
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool: {e}")))?;
    let branch = botminutes::request_branch(&headers, &mut conn)?;
    ensure_actions_table(&mut conn).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] title: String,
        #[diesel(sql_type = diesel::sql_types::Text)] owner: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)] due: Option<chrono::NaiveDate>,
        #[diesel(sql_type = diesel::sql_types::Text)] priority: String,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, title, owner, due, priority, status FROM minutes_actions WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 200",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    if rows.is_empty() {
        return Ok(Html(r##"<div class="min-actions" hx-get="/suite/minutes/fragments/actions" hx-trigger="every 30s" hx-swap="outerHTML">
  <header class="gb-toolbar">
<button class="gb-btn gb-btn-primary" hx-get="/suite/minutes/forms/action-modal" hx-target="#min-action-modal" hx-swap="innerHTML">+ <span data-i18n="minutes-action-new">New action</span></button>
  </header>
  <p class="gb-empty" data-i18n="minutes-actions-empty">No actions recorded.</p>
</div>"##.to_string()));
    }
    let body = rows.iter().map(|r| {
        let due = r.due.map(|d| d.to_string()).unwrap_or_else(|| "—".into());
        let cls = if r.status == "done" { "ok" } else if r.priority == "critical" { "err" } else { "warn" };
        let action = if r.status != "done" {
            format!(
                r#"<button class="gb-btn" hx-post="/api/minutes/forms/action/{id}/done" hx-swap="none" hx-trigger="click" hx-on::after-request="htmx.ajax('GET', '/suite/minutes/fragments/actions', '#min-actions-body')"><span data-i18n="minutes-action-complete">Complete</span></button>"#,
                id = r.id,
            )
        } else { String::from("<span class=\"gb-ok\">✓</span>") };
        format!(
            r##"<tr>
<td>{title}</td><td>{owner}</td><td>{due}</td>
<td><span class="gb-badge {cls}">{priority}</span></td>
<td><span class="gb-badge {status_cls}">{status}</span></td>
<td>{action}</td>
</tr>"##,
            title = htmx_escape(&r.title),
            owner = htmx_escape(&r.owner),
            due = htmx_escape(&due),
            cls = cls,
            priority = htmx_escape(&r.priority),
            status_cls = if r.status == "done" { "ok" } else { "warn" },
            status = htmx_escape(&r.status),
            action = action,
        )
    }).collect::<String>();
    Ok(Html(format!(
        r##"<div class="min-actions" hx-get="/suite/minutes/fragments/actions" hx-trigger="every 30s" hx-swap="outerHTML">
  <header class="gb-toolbar">
<button class="gb-btn gb-btn-primary" hx-get="/suite/minutes/forms/action-modal" hx-target="#min-action-modal" hx-swap="innerHTML">+ <span data-i18n="minutes-action-new">New action</span></button>
<input type="search" name="q" data-i18n-placeholder="minutes-actions-filter-placeholder" placeholder="Filter…" class="gb-search" hx-get="/suite/minutes/fragments/actions" hx-trigger="keyup delay:300ms changed" hx-target="#min-actions-body" hx-swap="innerHTML">
  </header>
  <div id="min-actions-body" class="gb-table-wrapper"><table class="gb-table">
<thead><tr><th data-i18n="minutes-label-title">Title</th><th data-i18n="minutes-col-owner">Owner</th><th data-i18n="minutes-col-due">Due date</th><th data-i18n="minutes-col-priority">Priority</th><th data-i18n="minutes-label-status">Status</th><th data-i18n="minutes-col-actions">Actions</th></tr></thead>
<tbody>{body}</tbody>
  </table></div>
</div>"##,
        body = body,
    )))
}

async fn templates(headers: HeaderMap) -> Result<Html<String>, (StatusCode, String)> {
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool: {e}")))?;
    botminutes::request_branch(&headers, &mut conn)?;
    Ok(Html(r##"<div class="min-templates" hx-get="/suite/minutes/fragments/templates" hx-trigger="every 5m" hx-swap="outerHTML">
  <div class="min-template-grid">
<article class="min-template-card">
  <h4>☕ <span data-i18n="minutes-template-standup-title">Daily stand-up</span></h4>
  <p class="min-muted" data-i18n="minutes-template-duration" data-i18n-params='{"minutes":15}'>Duration: 15 min</p>
  <ul><li data-i18n="minutes-template-standup-yesterday">What I did yesterday</li><li data-i18n="minutes-template-standup-today">What I will do today</li><li data-i18n="minutes-template-standup-blockers">Blockers</li></ul>
  <button class="gb-btn gb-btn-primary" hx-post="/api/minutes/forms/template/standup" hx-swap="none" data-i18n="minutes-template-use">Use template</button>
</article>
<article class="min-template-card">
  <h4>🤝 <span data-i18n="minutes-template-1on1-title">Quarterly 1:1</span></h4>
  <p class="min-muted" data-i18n="minutes-template-duration" data-i18n-params='{"minutes":45}'>Duration: 45 min</p>
  <ul><li data-i18n="minutes-template-1on1-wins">Wins and challenges</li><li data-i18n="minutes-template-1on1-goals">Career goals</li><li data-i18n="minutes-template-1on1-feedback">Mutual feedback</li></ul>
  <button class="gb-btn gb-btn-primary" hx-post="/api/minutes/forms/template/1on1" hx-swap="none" data-i18n="minutes-template-use">Use template</button>
</article>
<article class="min-template-card">
  <h4>🔄 <span data-i18n="minutes-template-retro-title">Retrospective</span></h4>
  <p class="min-muted" data-i18n="minutes-template-duration" data-i18n-params='{"minutes":60}'>Duration: 60 min</p>
  <ul><li data-i18n="minutes-template-retro-good">What went well</li><li data-i18n="minutes-template-retro-improve">What to improve</li><li data-i18n="minutes-template-retro-actions">Actions</li></ul>
  <button class="gb-btn gb-btn-primary" hx-post="/api/minutes/forms/template/retro" hx-swap="none" data-i18n="minutes-template-use">Use template</button>
</article>
<article class="min-template-card">
  <h4>🏛️ <span data-i18n="minutes-template-board-title">Board meeting</span></h4>
  <p class="min-muted" data-i18n="minutes-template-duration" data-i18n-params='{"minutes":90}'>Duration: 90 min</p>
  <ul><li data-i18n="minutes-template-board-ceo">CEO update</li><li data-i18n="minutes-template-board-finance">Financial review</li><li data-i18n="minutes-template-board-strategy">Strategic decisions</li></ul>
  <button class="gb-btn gb-btn-primary" hx-post="/api/minutes/forms/template/board" hx-swap="none" data-i18n="minutes-template-use">Use template</button>
</article>
  </div>
</div>"##.to_string()))
}

/// #3049 — the signature list comes from `minutes_signatures` for the
/// caller's branch; the old fragment rendered two invented minutes.
async fn signatures(headers: HeaderMap) -> Result<Html<String>, (StatusCode, String)> {
    let empty = Html(r#"<div class="gb-empty" data-i18n="minutes-meeting-empty-signatures">No signature recorded.</div>"#.to_string());
    let Json(value) = minutes::list_signatures(headers).await?;
    let arr = value
        .get("items")
        .and_then(|items| items.as_array())
        .cloned()
        .unwrap_or_else(Default::default);
    if arr.is_empty() {
        return Ok(empty);
    }
    let rows: String = arr
        .iter()
        .map(|row| {
            let title = row
                .get("document_title")
                .and_then(|v| v.as_str())
                .map(htmx_escape)
                .unwrap_or_else(|| i18n_span("minutes-col-document", "Document"));
            let signer = row.get("signer").and_then(|v| v.as_str()).unwrap_or("");
            let signed = row
                .get("signed_at")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            format!(
                "<tr><td>{}</td><td>{}</td><td><span class=\"gb-badge ok\" data-i18n=\"minutes-status-signed\">Signed</span></td><td>{}</td></tr>",
                title,
                htmx_escape(signer),
                htmx_escape(signed),
            )
        })
        .collect();
    Ok(Html(format!(
        "<div class=\"gb-table-wrapper\"><table class=\"gb-table\">\
         <thead><tr><th data-i18n=\"minutes-col-document\">Document</th><th data-i18n=\"minutes-col-signer\">Signer</th><th data-i18n=\"minutes-label-status\">Status</th><th data-i18n=\"minutes-col-signed-at\">Signed at</th></tr></thead>\
         <tbody>{rows}</tbody></table></div>"
    )))
}

/// #3049 — attendance lists the meeting's recorded attendees instead of the
/// four invented names the fragment used to ship.
async fn attendance(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Html<String>, (StatusCode, String)> {
    let Ok(meeting_id) = uuid::Uuid::parse_str(&id) else {
        return Ok(Html(format!(
            "<div class=\"gb-empty\"><span data-i18n=\"minutes-meeting-invalid\">Invalid meeting:</span> {}</div>",
            htmx_escape(&id)
        )));
    };
    let Json(value) = minutes::list_attendance(headers, axum::extract::Path(meeting_id)).await?;
    let attendees = value
            .get("items")
            .and_then(|items| items.as_array())
            .cloned()
            .unwrap_or_else(Default::default)
            .iter()
            .map(|row| {
                let name = row.get("attendee").and_then(|v| v.as_str()).unwrap_or("");
                let status = row.get("status").and_then(|v| v.as_str()).unwrap_or("confirmed");
                let checked = if status == "confirmed" { " checked" } else { "" };
                let label = match status {
                    "confirmed" => i18n_span("minutes-status-confirmed", "Confirmed"),
                    "declined" => i18n_span("minutes-status-declined", "Declined"),
                    "tentative" => i18n_span("minutes-status-tentative", "Maybe"),
                    other => htmx_escape(other),
                };
                format!(
                    "<li class=\"min-att-{}\"><label><input type=\"checkbox\" name=\"{}\"{}> {} <span class=\"min-att-status\">{}</span></label></li>",
                    htmx_escape(status),
                    htmx_escape(name),
                    checked,
                    htmx_escape(name),
                    label,
                )
            })
            .collect::<Vec<_>>()
            .join("");
    let list = if attendees.is_empty() {
        "<li class=\"gb-empty\" data-i18n=\"minutes-meeting-empty-attendees\">No attendee recorded.</li>".to_string()
    } else {
        attendees
    };
    // The modal this fragment feeds is where attendance is recorded, so the
    // form must be here; the read-only list alone made the card's Presença
    // button a dead end (#3042).
    Ok(Html(format!(
        r##"<div class="min-attendance">
  <h3 data-i18n="minutes-attendance-title">Attendance confirmation</h3>
  <form onsubmit="return submitMinuteFormWithId(event, 'min-att-meeting-{id}', '/api/minutes/forms/attendance/')">
    <input type="hidden" id="min-att-meeting-{id}" value="{id}">
    <label><span data-i18n="minutes-label-participant">Participant</span> <input type="text" name="attendee" required></label>
    <label><span data-i18n="minutes-label-status">Status</span>
      <select name="status">
        <option value="confirmed" data-i18n="minutes-status-confirmed">Confirmed</option>
        <option value="declined" data-i18n="minutes-status-declined">Declined</option>
        <option value="tentative" data-i18n="minutes-status-tentative">Maybe</option>
      </select>
    </label>
    <footer class="gb-form-actions">
      <button type="button" class="gb-btn" onclick="document.getElementById('min-attendance-modal').hidden=true" data-i18n="action-close">Close</button>
      <button type="submit" class="gb-btn gb-btn-primary" data-i18n="minutes-action-register">Register</button>
    </footer>
  </form>
  <ul class="min-att-list">{list}</ul>
</div>"##,
        id = htmx_escape(&id),
        list = list,
    )))
}
