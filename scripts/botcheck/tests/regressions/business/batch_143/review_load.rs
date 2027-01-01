use super::review_state::{field_str, fill_filters, ReviewElements, ReviewState};
use super::support::escape_html;
use serde_json::Value;

fn incomplete_html(state: &ReviewState) -> String {
    let message = if state.truncated {
        "The review is partial: it reached the scan limit. Results may be missing."
    } else {
        "The review is partial: more results exist. Load more or retry."
    };
    let more = match (state.has_more, state.cursor.as_deref()) {
        (true, Some(cursor)) => format!(
            " <button class=\"btn-runs\" type=\"button\" data-review-more=\"{}\">Load more</button>",
            escape_html(cursor)
        ),
        _ => String::new(),
    };
    let retry = " <button class=\"btn-run\" type=\"button\" data-review-retry=\"1\">Retry</button>";
    format!(
        "<p class=\"review-incomplete-message\" role=\"status\">{}{}{}</p>",
        escape_html(message),
        more,
        retry
    )
}

fn render_incomplete(state: &ReviewState, elements: &mut ReviewElements) -> bool {
    let incomplete = state.review_is_incomplete();
    elements.incomplete_hidden = !incomplete;
    elements.incomplete_html = if incomplete {
        incomplete_html(state)
    } else {
        String::new()
    };
    true
}

fn visible_indices(state: &ReviewState) -> Vec<usize> {
    state
        .items
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            if !state.filters.period.is_empty() && field_str(entry, "period") != state.filters.period {
                return false;
            }
            if !state.filters.owner.is_empty() && field_str(entry, "owner_id") != state.filters.owner {
                return false;
            }
            if !state.filters.team.is_empty()
                && field_str(entry, "team_id") != state.filters.team
                && field_str(entry, "department_id") != state.filters.team
            {
                return false;
            }
            true
        })
        .map(|(index, _)| index)
        .collect()
}

fn item_html(entry: &Value, index: usize) -> String {
    let key = escape_html(field_str(entry, "key_result_id"));
    let title = escape_html(field_str(entry, "key_result_title"));
    format!(
        "<article class=\"review-item\" role=\"listitem\" tabindex=\"{}\" \
         data-review-item=\"{}\" data-review-action=\"{}\"><h3>{}</h3></article>",
        if index == 0 { "0" } else { "-1" },
        key,
        escape_html(field_str(entry, "next_action")),
        title
    )
}

fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            )
        {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn review_fetch_url(state: &ReviewState, cursor: Option<&str>) -> String {
    let mut params = Vec::new();
    if !state.filters.period.is_empty() {
        params.push(format!("period={}", encode_uri_component(&state.filters.period)));
    }
    if !state.filters.owner.is_empty() {
        params.push(format!("owner={}", encode_uri_component(&state.filters.owner)));
    }
    if !state.filters.team.is_empty() {
        params.push(format!("team={}", encode_uri_component(&state.filters.team)));
    }
    if let Some(cursor) = cursor {
        params.push(format!("cursor={}", encode_uri_component(cursor)));
    }
    if params.is_empty() {
        "/api/goals/review".to_string()
    } else {
        format!("/api/goals/review?{}", params.join("&"))
    }
}

pub(crate) fn render_weekly_review(state: &ReviewState, elements: &mut ReviewElements) {
    if !state.loaded {
        elements.list_html = format!(
            "<p class=\"empty-message\">{}</p>",
            escape_html("Loading the weekly review…")
        );
        return;
    }
    let incomplete = state.review_is_incomplete();
    let external_incomplete = render_incomplete(state, elements);
    match state.briefing.as_ref() {
        Some(briefing) => {
            elements.briefing_hidden = false;
            elements.briefing_html = super::briefing_distinguishes_first_review_and_zero_change::render_review_briefing(briefing);
        }
        None => {
            elements.briefing_hidden = true;
            elements.briefing_html.clear();
        }
    }
    let visible = visible_indices(state);
    if visible.is_empty() {
        if incomplete {
            let prefix = if external_incomplete {
                String::new()
            } else {
                incomplete_html(state)
            };
            elements.list_html = format!(
                "{}<p class=\"empty-message\">{}</p>",
                prefix,
                escape_html("No loaded result matches yet, but the review is incomplete.")
            );
        } else {
            let message = if state.items.is_empty() {
                "Nothing needs review this week."
            } else {
                "No item matches these filters."
            };
            elements.list_html = format!("<p class=\"empty-message\">{}</p>", escape_html(message));
        }
        return;
    }
    let mut html = visible
        .iter()
        .enumerate()
        .map(|(position, index)| item_html(&state.items[*index], position))
        .collect::<Vec<_>>()
        .join("");
    if incomplete && !external_incomplete {
        html.push_str(&format!(
            "<div class=\"goals-review-incomplete\">{}</div>",
            incomplete_html(state)
        ));
    }
    elements.list_html = html;
}

pub(crate) fn load_weekly_review<F>(
    state: &mut ReviewState,
    elements: &mut ReviewElements,
    fetch: &F,
    append: bool,
) -> bool
where
    F: Fn(&str) -> (u16, Value),
{
    if append && state.loading {
        return true;
    }
    state.loading = true;
    elements.status_text = "Loading the weekly review…".to_string();
    elements.status_kind = "loading".to_string();
    let url = review_fetch_url(state, if append { state.cursor.as_deref() } else { None });
    let (status, payload) = fetch(&url);
    if !(200..300).contains(&status) || !state.apply_payload(&payload, append) {
        state.failed = true;
        if !state.loaded {
            elements.list_html = format!(
                "<p class=\"empty-message\">{}</p>",
                escape_html("The review could not be loaded.")
            );
        } else {
            render_weekly_review(state, elements);
        }
        elements.status_text = "The review could not be loaded.".to_string();
        elements.status_kind = "error".to_string();
        state.loading = false;
        return false;
    }
    fill_filters(state, elements);
    render_weekly_review(state, elements);
    elements.status_text.clear();
    elements.status_kind.clear();
    state.loading = false;
    true
}

pub(crate) fn load_more_weekly_review<F>(
    state: &mut ReviewState,
    elements: &mut ReviewElements,
    fetch: &F,
) -> bool
where
    F: Fn(&str) -> (u16, Value),
{
    if !state.has_more || state.cursor.is_none() {
        return true;
    }
    load_weekly_review(state, elements, fetch, true)
}
