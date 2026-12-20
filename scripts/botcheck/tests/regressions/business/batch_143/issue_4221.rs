use super::support::escape_html;
use serde_json::Value;

fn field_str<'a>(value: &'a Value, key: &str) -> &'a str {
    match value.get(key) {
        Some(Value::String(text)) => text.as_str(),
        _ => "",
    }
}

fn tr(fallback: &str, params: &[(&str, &str)]) -> String {
    let mut text = fallback.to_string();
    for (name, value) in params {
        text = text.replace(&format!("{{{name}}}"), value);
        text = text.replace(&format!("{{ ${name} }}"), value);
    }
    text
}

fn is_complete(briefing: &Value) -> bool {
    briefing.get("complete") != Some(&Value::Bool(false))
        && briefing.get("truncated") != Some(&Value::Bool(true))
}

fn plain_number(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded.fract() == 0.0 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    }
}

fn number_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "—".to_string(),
        Some(Value::String(text)) if text.is_empty() => "—".to_string(),
        Some(Value::Number(number)) => match number.as_f64() {
            Some(value) if value.is_finite() => plain_number(value),
            _ => number.to_string(),
        },
        Some(Value::String(text)) => match text.parse::<f64>() {
            Ok(value) if value.is_finite() => plain_number(value),
            _ => text.clone(),
        },
        Some(other) => other.to_string(),
    }
}

fn number_display(value: Option<&Value>, unit: &str) -> String {
    let text = number_text(value);
    if text == "—" {
        return text;
    }
    if unit.is_empty() {
        text
    } else {
        format!("{text} {unit}")
    }
}

fn when(value: &str) -> String {
    if value.is_empty() {
        return "No data".to_string();
    }
    value.to_string()
}

fn count_value(counts: Option<&Value>, key: &str) -> i64 {
    let entry = match counts.and_then(|object| object.get(key)) {
        Some(value) => value,
        None => return 0,
    };
    match entry {
        Value::Number(number) => match number.as_i64() {
            Some(value) if value != 0 => value,
            _ => match number.as_f64() {
                Some(value) if value.is_finite() => value.round() as i64,
                _ => 0,
            },
        },
        Value::String(text) => match text.parse::<i64>() {
            Ok(value) => value,
            Err(_) => 0,
        },
        Value::Bool(flag) if *flag => 1,
        _ => 0,
    }
}

fn action_label(action: &str) -> String {
    match action {
        "review_outcome" => "Review outcome".to_string(),
        "fix_run" => "Fix run".to_string(),
        "open_task" => "Open task".to_string(),
        "check_in" => "Check in".to_string(),
        "review" => "Open result".to_string(),
        other => other.to_string(),
    }
}

fn decision_rows(briefing: &Value) -> String {
    let empty: &[Value] = &[];
    let decisions = match briefing.get("decisions") {
        Some(Value::Array(entries)) => entries.as_slice(),
        _ => empty,
    };
    if decisions.is_empty() {
        if !is_complete(briefing) {
            return String::new();
        }
        return format!(
            "<p class=\"empty-message\">{}</p>",
            escape_html("No decisions are due in this review.")
        );
    }
    let mut rows = String::from("<ul class=\"goals-briefing-list\" role=\"list\">");
    for decision in decisions {
        let id = escape_html(field_str(decision, "key_result_id"));
        let carried = if matches!(decision.get("carried"), Some(Value::Bool(true))) {
            format!(
                "<span class=\"review-chip\" data-briefing-carried=\"true\">{}</span>",
                escape_html("Carried from last review")
            )
        } else {
            String::new()
        };
        let proposal_text = match decision.get("recovery_proposal") {
            Some(proposal) if proposal.is_object() => match proposal.get("expected_value") {
                Some(target) if !target.is_null() => {
                    let title = field_str(decision, "key_result_title");
                    let target_text = number_display(Some(target), field_str(decision, "unit"));
                    let message = tr(
                        "Proposed recovery: move {title} toward {target}",
                        &[("title", title), ("target", target_text.as_str())],
                    );
                    format!(
                        "<p class=\"goals-briefing-proposal-text\">{}</p>",
                        escape_html(&message)
                    )
                }
                _ => String::new(),
            },
            _ => String::new(),
        };
        let owner = field_str(decision, "owner_name");
        let owner_part = if owner.is_empty() {
            String::new()
        } else {
            format!(" · {}", escape_html(owner))
        };
        let action = action_label(field_str(decision, "next_action"));
        let due = tr("Decision due: {action}", &[("action", action.as_str())]);
        let evidence_at = field_str(decision, "last_evidence_at");
        let evidence_part = if evidence_at.is_empty() {
            String::new()
        } else {
            let when_text = when(evidence_at);
            format!(
                " · {}",
                escape_html(&tr("Evidence {when}", &[("when", when_text.as_str())]))
            )
        };
        let run_id = field_str(decision, "run_id");
        let run_button = if run_id.is_empty() {
            String::new()
        } else {
            format!(
                "<button class=\"btn-run\" type=\"button\" data-briefing-run=\"{}\" \
                 data-briefing-key=\"{}\">{}</button>",
                escape_html(run_id),
                id,
                escape_html("Open run")
            )
        };
        rows.push_str(&format!(
            "<li class=\"goals-briefing-item\" data-briefing-decision=\"{id}\">\
             <strong>{}</strong> \
             <span class=\"goals-briefing-meta\">{}{}</span> {}\
             <p class=\"goals-briefing-meta\">{}{}</p>{}\
             <div class=\"review-item-actions\">\
             <button class=\"btn-runs\" type=\"button\" data-briefing-open=\"{id}\">{}</button>{}\
             <button class=\"btn-run\" type=\"button\" data-briefing-propose=\"{id}\">{}</button>\
             </div></li>",
            escape_html(field_str(decision, "key_result_title")),
            escape_html(field_str(decision, "objective_title")),
            owner_part,
            carried,
            escape_html(&due),
            evidence_part,
            proposal_text,
            escape_html("Open result"),
            run_button,
            escape_html("Preview recovery action")
        ));
    }
    rows.push_str("</ul>");
    rows
}

fn stale_rows(briefing: &Value) -> String {
    let empty: &[Value] = &[];
    let stale = match briefing.get("stale_evidence") {
        Some(Value::Array(entries)) => entries.as_slice(),
        _ => empty,
    };
    if stale.is_empty() {
        if !is_complete(briefing) {
            return String::new();
        }
        return format!(
            "<p class=\"empty-message\">{}</p>",
            escape_html("No stale evidence in this review.")
        );
    }
    let mut rows = String::from("<ul class=\"goals-briefing-list\" role=\"list\">");
    for entry in stale {
        let id = escape_html(field_str(entry, "key_result_id"));
        let days = match entry.get("evidence_age_days") {
            None | Some(Value::Null) => "—".to_string(),
            Some(Value::Number(number)) => number.to_string(),
            Some(Value::String(text)) => text.clone(),
            Some(other) => other.to_string(),
        };
        let age = tr("{days} days since evidence", &[("days", days.as_str())]);
        let evidence_at = when(field_str(entry, "last_evidence_at"));
        let run_id = field_str(entry, "run_id");
        let run_button = if run_id.is_empty() {
            String::new()
        } else {
            format!(
                "<button class=\"btn-run\" type=\"button\" data-briefing-run=\"{}\" \
                 data-briefing-key=\"{}\">{}</button>",
                escape_html(run_id),
                id,
                escape_html("Open run")
            )
        };
        rows.push_str(&format!(
            "<li class=\"goals-briefing-item\" data-briefing-stale=\"{id}\">\
             <strong>{}</strong> \
             <span class=\"goals-briefing-meta\">{} · {} · {}</span>\
             <div class=\"review-item-actions\">\
             <button class=\"btn-run\" type=\"button\" data-briefing-open=\"{id}\">{}</button>{}\
             </div></li>",
            escape_html(field_str(entry, "key_result_title")),
            escape_html(field_str(entry, "owner_name")),
            escape_html(&age),
            escape_html(&evidence_at),
            escape_html("Open result"),
            run_button
        ));
    }
    rows.push_str("</ul>");
    rows
}

fn recovered_rows(briefing: &Value) -> String {
    let empty: &[Value] = &[];
    let recovered = match briefing.get("recovered") {
        Some(Value::Array(entries)) => entries.as_slice(),
        _ => empty,
    };
    if recovered.is_empty() {
        return String::new();
    }
    let mut rows = String::from(
        "<h4>Recovered since the previous review</h4><ul class=\"goals-briefing-list\" role=\"list\">",
    );
    for entry in recovered {
        let owner = field_str(entry, "owner_name");
        let owner_part = if owner.is_empty() {
            String::new()
        } else {
            format!(" · {}", escape_html(owner))
        };
        rows.push_str(&format!(
            "<li class=\"goals-briefing-item\" data-briefing-recovered=\"{}\">\
             <strong>{}</strong> <span class=\"goals-briefing-meta\">{}{} · {}</span></li>",
            escape_html(field_str(entry, "key_result_id")),
            escape_html(field_str(entry, "key_result_title")),
            escape_html(field_str(entry, "objective_title")),
            owner_part,
            escape_html(&when(field_str(entry, "resolved_at")))
        ));
    }
    rows.push_str("</ul>");
    rows
}

pub(crate) fn render_review_briefing(briefing: &Value) -> String {
    let counts = briefing.get("counts");
    let new_count = count_value(counts, "new");
    let worsened = count_value(counts, "worsened");
    let unresolved = count_value(counts, "unresolved");
    let recovered = count_value(counts, "recovered");
    let first = matches!(briefing.get("first_review"), Some(Value::Bool(true)));
    let complete = is_complete(briefing);
    let zero_change = complete
        && !first
        && new_count == 0
        && worsened == 0
        && unresolved == 0
        && recovered == 0;
    let summary_rows = [
        ("new", "New", new_count),
        ("worsened", "Worsened", worsened),
        ("unresolved", "Unresolved", unresolved),
        ("recovered", "Recovered", recovered),
    ];
    let mut summary = String::new();
    for (key, label, count) in summary_rows {
        summary.push_str(&format!(
            "<span class=\"goals-briefing-count\" data-briefing-count=\"{}\">{}: <strong>{}</strong></span>",
            key,
            escape_html(label),
            escape_html(&count.to_string())
        ));
    }
    let period = field_str(briefing, "period");
    let team = field_str(briefing, "team");
    let context = [period, team]
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(escape_html)
        .collect::<Vec<_>>()
        .join(" · ");
    let context_html = if context.is_empty() {
        String::new()
    } else {
        format!("<p class=\"goals-briefing-context\">{context}</p>")
    };
    let note = if first {
        "First review — there is no previous review to compare."
    } else if zero_change {
        "No change since the previous review."
    } else {
        "Changes since the previous review and decisions due."
    };
    let partial = if complete {
        String::new()
    } else {
        format!(
            "<p class=\"review-incomplete-message\" role=\"status\">{}</p>",
            escape_html("This briefing is partial because the scan limit was reached.")
        )
    };
    format!(
        "<div class=\"goals-briefing-head\"><div>\
         <h3 id=\"goals-review-briefing-title\">{}</h3>{}</div></div>{}\
         <p class=\"goals-briefing-note\" data-briefing-first=\"{}\">{}</p>\
         <div class=\"goals-briefing-counts\">{}</div>\
         <h4>Decisions due</h4>{}<h4>Stale evidence</h4>{}{}",
        escape_html("Weekly briefing"),
        context_html,
        partial,
        if first { "true" } else { "false" },
        escape_html(note),
        summary,
        decision_rows(briefing),
        stale_rows(briefing),
        recovered_rows(briefing)
    )
}

#[test]
fn issue_4221_briefing_distinguishes_first_review_and_zero_change() {
    let kr_item = super::review_state::item("kr-1", None);
    let payload = serde_json::json!({
        "items": [kr_item.clone()],
        "counts": {"behind_pace": 1},
        "total": 1,
        "complete": true,
        "briefing": {
            "first_review": true,
            "complete": true,
            "period": "q4-2026",
            "counts": {"new": 1, "worsened": 0, "unresolved": 0, "recovered": 0},
            "decisions": [{
                "key_result_id": "kr-1",
                "key_result_title": "Result kr-1",
                "next_action": "review",
                "change": "new",
                "carried": false,
                "recovery_proposal": {"expected_value": 10, "expected_delta": 7}
            }],
            "stale_evidence": [{
                "key_result_id": "kr-1",
                "key_result_title": "Result kr-1",
                "evidence_age_days": 15,
                "last_evidence_at": "2026-12-01T10:00:00Z",
                "owner_name": "Ada"
            }],
            "items": [{
                "change": "new",
                "item": kr_item,
                "recovery_proposal": {"expected_value": 10, "expected_delta": 7}
            }]
        }
    });
    let fetch = |_url: &str| (200u16, payload.clone());
    let mut state = super::review_state::ReviewState::new();
    let mut elements = super::review_state::ReviewElements::new();
    assert!(super::review_load::load_weekly_review(
        &mut state,
        &mut elements,
        &fetch,
        false
    ));
    let briefing = elements.briefing_html.clone();
    assert!(briefing.contains("Weekly briefing"), "the briefing view is rendered");
    assert!(briefing.contains("First review"), "first review is distinguished");
    assert!(
        briefing.contains("New: <strong>1</strong>")
            && briefing.contains("Worsened: <strong>0"),
        "exact counts are shown"
    );
    assert!(briefing.contains("Decisions due"), "decisions due are shown");
    assert!(briefing.contains("Stale evidence"), "stale evidence is shown");
    assert!(briefing.contains("days since evidence"), "evidence age is shown");
    assert!(briefing.contains("Preview recovery action"), "recovery proposal preview");

    if let Some(Value::Object(briefing_data)) = state.briefing.as_mut() {
        briefing_data.insert("first_review".to_string(), Value::Bool(false));
        briefing_data.insert(
            "counts".to_string(),
            serde_json::json!({"new": 0, "worsened": 0, "unresolved": 0, "recovered": 0}),
        );
        briefing_data.insert("decisions".to_string(), serde_json::json!([]));
        briefing_data.insert("stale_evidence".to_string(), serde_json::json!([]));
    }
    elements.briefing_html = match state.briefing.as_ref() {
        Some(briefing_data) => render_review_briefing(briefing_data),
        None => String::new(),
    };
    let zero = &elements.briefing_html;
    assert!(zero.contains("No change since the previous review."), "zero change");
    assert!(!zero.contains("First review"), "zero change is not a first review");
}
