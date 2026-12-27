//! The check-in form fragment (#3215).
//!
//! The Goals app opens the check-in modal with
//! `GET /api/goals/key-results/:id/check-in` and swaps the HTML into
//! `#goals-modal`. Only the `POST` half existed, so the app received a 405 and
//! the modal stayed empty. This handler renders the form for one key result;
//! the submit is handled in `goals-inline.js` (`submitCheckIn`), which posts the
//! JSON contract `create_check_in` expects.

use super::*;
use axum::response::Html;

fn escape(value: &str) -> String {
    crate::analytics_types::html_escape(value)
}

fn decimal_text(value: &BigDecimal) -> String {
    value.to_string()
}

/// `GET /api/goals/key-results/:id/check-in`
pub async fn check_in_form(
    State((pool, _)): State<(Arc<DbPool>, GetBotContextFn)>,
    Path(key_result_id): Path<Uuid>,
) -> Html<String> {
    let row = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;
        okr_key_results::table
            .find(key_result_id)
            .select((
                okr_key_results::title,
                okr_key_results::current_value,
                okr_key_results::target_value,
                okr_key_results::unit,
            ))
            .first::<(String, BigDecimal, BigDecimal, Option<String>)>(&mut conn)
            .ok()
    })
    .await
    .ok()
    .flatten();

    let (title, current, target, unit) = match row {
        Some((title, current, target, unit)) => (title, current, target, unit),
        None => {
            return Html(
                r#"<div class="modal-header"><h3><span data-i18n="goals-check-in-title">Check-in</span></h3><button class="btn-close" type="button" aria-label="Close" data-i18n-aria-label="goals-key-result-close" onclick="window.closeModal && window.closeModal()">&times;</button></div><p class="empty-state" data-i18n="goals-check-in-not-found">Key result not found.</p>"#
                    .to_string(),
            )
        }
    };

    let unit = unit.unwrap_or_default();
    let unit_label = if unit.is_empty() {
        String::new()
    } else {
        format!(" ({})", escape(&unit))
    };

    Html(format!(
        r##"<div class="modal-header">
<h3><span data-i18n="goals-check-in-title">Check-in</span>: {title}</h3>
<button class="btn-close" type="button" aria-label="Close" data-i18n-aria-label="goals-key-result-close" onclick="window.closeModal && window.closeModal()">&times;</button>
</div>
<form class="check-in-form" onsubmit="window.submitCheckIn && window.submitCheckIn(event, '{id}')">
<div class="form-hint"><span data-i18n="goals-check-in-target">Target</span> {target}{unit_label} · <span data-i18n="goals-check-in-current">current</span> {current}{unit_label}</div>
<div class="form-group">
<label for="check-in-value"><span data-i18n="goals-check-in-value">New value</span>{unit_label}</label>
<input id="check-in-value" name="new_value" type="text" inputmode="decimal" autocomplete="off" value="{current}" required />
</div>
<div class="form-group">
<label for="check-in-confidence" data-i18n="goals-check-in-confidence">Confidence</label>
<select id="check-in-confidence" name="confidence">
<option value="high" data-i18n="goals-confidence-high">High</option>
<option value="medium" selected data-i18n="goals-confidence-medium">Medium</option>
<option value="low" data-i18n="goals-confidence-low">Low</option>
</select>
</div>
<div class="form-group">
<label for="check-in-note" data-i18n="goals-check-in-note">Note</label>
<textarea id="check-in-note" name="note" rows="3" placeholder="What changed since the last check-in?" data-i18n-placeholder="goals-check-in-note-placeholder"></textarea>
</div>
<div class="form-group">
<label for="check-in-blockers" data-i18n="goals-check-in-blockers">Blockers</label>
<input id="check-in-blockers" name="blockers" type="text" placeholder="Anything in the way? (optional)" data-i18n-placeholder="goals-check-in-blockers-placeholder" />
</div>
<div class="form-actions">
<button class="btn btn-primary" type="submit" data-i18n="goals-check-in-save">Save check-in</button>
<button class="btn btn-secondary" type="button" data-i18n="goals-objective-cancel" onclick="window.closeModal && window.closeModal()">Cancel</button>
</div>
</form>"##,
        title = escape(&title),
        id = key_result_id,
        target = escape(&decimal_text(&target)),
        current = escape(&decimal_text(&current)),
        unit_label = unit_label,
    ))
}
