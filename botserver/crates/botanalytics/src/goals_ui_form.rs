//! The New Objective fragment (#2032, #3253).
//!
//! Split out of `goals_ui.rs` when the template picker was added: the fragment
//! is the only part of the dashboard UI that writes, so it owns its own module
//! and stays well under the file-size limit.

use axum::{extract::State, response::Html};
use chrono::{Datelike, Utc};
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use crate::{DbPool, GetDefaultBotFn};

const MAX_OWNER_OPTIONS: i64 = 100;

#[derive(Debug, QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct OwnerRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    username: String,
}

/// Escape usernames used as `<option>` labels; the users table is not a
/// trusted constant (#3625 follow-up).
fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub async fn new_objective_form(
    State((pool, get_default_bot)): State<(Arc<DbPool>, GetDefaultBotFn)>,
) -> Html<String> {
    let users_list = match tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;
        let bot_id = get_default_bot(&mut conn);
        let sql = format!(
            "SELECT DISTINCT u.id, u.username \
             FROM users u \
             JOIN user_organizations uo ON uo.user_id = u.id \
             JOIN bots b ON b.org_id = uo.org_id \
             WHERE b.id = $1 AND COALESCE(u.is_active, TRUE) \
             ORDER BY u.username ASC \
             LIMIT {MAX_OWNER_OPTIONS}"
        );
        diesel::sql_query(sql)
            .bind::<diesel::sql_types::Uuid, _>(bot_id)
            .load::<OwnerRow>(&mut conn)
            .ok()
    })
    .await
    .ok()
    .flatten()
    {
        Some(users) => users,
        None => {
            log::warn!("new objective form: unable to load users list");
            Vec::new()
        }
    };

    let owner_options: String = users_list
        .iter()
        .map(|row| {
            format!(
                r#"<option value="{id}">{name}</option>"#,
                id = row.id,
                name = html_escape(&row.username)
            )
        })
        .collect();

    // #2032 — the period carries its year, so the form speaks the same
    // canonical `q2-2026` the sidebar selector sends (the two used to be
    // `Q2` vs `q2-2025` and could never match).
    let year = Utc::now().year();

    Html(format!(
        r##"<div class="modal-header">
<h3 data-i18n="goals-new-objective">New Objective</h3>
<button class="btn-close" type="button" aria-label="Close" data-i18n-aria-label="goals-key-result-close" onclick="window.closeModal && window.closeModal()">&times;</button>
</div>
<form class="objective-form" hx-post="/api/goals/objectives" hx-swap="none"
      hx-on::after-request="if(event.detail.successful){{window.closeModal&&window.closeModal();document.body.dispatchEvent(new Event('objectiveCreated'));}}">
<div class="form-group">
<label data-i18n="goals-template-select">Start from a template</label>
<select id="goal-template-select" data-i18n-aria-label="goals-template-select">
<option value="" data-i18n="goals-template-none">Blank objective</option>
</select>
</div>
<div class="form-group">
<label data-i18n="goals-objective-title-field">Title</label>
<input type="text" name="title" placeholder="What do you want to achieve?" data-i18n-placeholder="goals-objective-title-placeholder" required />
</div>
<div class="form-group">
<label data-i18n="goals-objective-description-field">Description</label>
<textarea name="description" rows="3" placeholder="Describe the objective in detail" data-i18n-placeholder="goals-objective-description-placeholder"></textarea>
</div>
<div class="form-group">
<label data-i18n="goals-owner-label">Owner</label>
<select name="owner_id">
<option value="" data-i18n="goals-objective-owner-default">Assign to me (default)</option>
{owner_options}
</select>
</div>
<div class="form-group">
<label data-i18n="goals-period-label">Period</label>
<select name="period" required>
<option value="q1-{year}">Q1 {year}</option>
<option value="q2-{year}">Q2 {year}</option>
<option value="q3-{year}">Q3 {year}</option>
<option value="q4-{year}">Q4 {year}</option>
<option value="h1-{year}">H1 {year} (<span data-i18n="goals-period-half-year">Half Year</span>)</option>
<option value="h2-{year}">H2 {year} (<span data-i18n="goals-period-half-year">Half Year</span>)</option>
<option value="annual-{year}"><span data-i18n="goals-period-annual">Annual</span> {year}</option>
</select>
</div>
<div class="form-row">
<div class="form-group">
<label data-i18n="goals-period-start">Start date</label>
<input type="date" name="period_start" />
</div>
<div class="form-group">
<label data-i18n="goals-period-end">End date</label>
<input type="date" name="period_end" />
</div>
</div>
<div class="form-group">
<label data-i18n="goals-objective-visibility-field">Visibility</label>
<select name="visibility">
<option value="team" data-i18n="goals-visibility-team">Team</option>
<option value="organization" data-i18n="goals-visibility-organization">Organization</option>
<option value="private" data-i18n="goals-visibility-private">Private</option>
</select>
</div>
<div class="form-actions">
<button type="button" class="btn btn-secondary" data-i18n="goals-objective-cancel" onclick="window.closeModal && window.closeModal()">Cancel</button>
<button type="submit" class="btn btn-primary" data-i18n="goals-create-objective">Create Objective</button>
</div>
</form>"##
    ))
}
