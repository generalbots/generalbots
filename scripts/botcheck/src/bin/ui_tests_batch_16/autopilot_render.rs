//! Rendering port of botui/ui/suite/goals/tests/3227_autopilot_test.js and
//! modules 13b_autopilot_render.js.

use serde_json::Value;

use super::autopilot_app::AutopilotApp;
use super::autopilot_state::{autopilot_state, AUTOPILOT_STATES};
use super::common::html_escape;

const ICON_MANUAL: &str = concat!(
    r#"<path d="M9 11V6a1.5 1.5 0 0 1 3 0v5"/><path d="M12 11V4.5a1.5 1.5 0 0 1 3 0V11"/>"#,
    r#"<path d="M15 11V6.5a1.5 1.5 0 0 1 3 0V14a7 7 0 0 1-7 7h-1.4a6.5 6.5 0 0 1-5.2-2.6L4 16.5a1.8 1.8 0 0 1 2.7-2.4L9 16"/>"#
);
const ICON_RUNNING: &str = r#"<polygon points="13 2 4 14 11 14 10 22 20 10 13 10 13 2"/>"#;
const ICON_PAUSED: &str = concat!(
    r#"<rect x="7" y="5" width="3.5" height="14" rx="1"/>"#,
    r#"<rect x="13.5" y="5" width="3.5" height="14" rx="1"/>"#
);
const ICON_FAILED: &str = concat!(
    r#"<path d="M10.3 4.4 2.6 17.6A1.6 1.6 0 0 0 4 20h16a1.6 1.6 0 0 0 1.4-2.4L13.7 4.4a1.9 1.9 0 0 0-3.4 0z"/>"#,
    r#"<line x1="12" y1="9" x2="12" y2="13.5"/><line x1="12" y1="16.5" x2="12.01" y2="16.5"/>"#
);
const ICON_DONE: &str = r#"<polyline points="20 6 9 17 4 12"/>"#;

pub fn icon_svg(state_name: &str, size: u32) -> String {
    let body = match state_name {
        "running" => ICON_RUNNING,
        "paused" => ICON_PAUSED,
        "failed" => ICON_FAILED,
        "done" => ICON_DONE,
        _ => ICON_MANUAL,
    };
    let px = if size == 0 { 14 } else { size };
    format!(
        r#"<svg viewBox="0 0 24 24" width="{px}" height="{px}" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">{body}</svg>"#
    )
}

fn kr_id(kr: &Value) -> String {
    kr.get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

pub fn badge_button(app: &mut AutopilotApp, kr: &Value) -> String {
    let resolved = app.state_of(kr);
    let label = {
        let value = app.state_label(resolved.state);
        if value.is_empty() {
            "Autopilot".to_string()
        } else {
            value
        }
    };
    let accessible = {
        let value = app.accessible_name(kr);
        if value.is_empty() {
            format!("Autopilot: {label}")
        } else {
            value
        }
    };
    let action = app.translate("goals-autopilot-open-runs", "Open in the Runs tab", &[]);
    let name = format!("{accessible}—{action}");
    let escaped_name = html_escape(&name);
    let escaped_label = html_escape(&label);
    format!(
        r#"<button type="button" class="autopilot-badge" data-autopilot-state="{}" data-kr-autopilot="{}" aria-label="{}" title="{}"><span class="autopilot-badge-mark" aria-hidden="true">{}</span><span class="autopilot-badge-text">{}</span></button>"#,
        resolved.state,
        html_escape(&kr_id(kr)),
        escaped_name,
        escaped_name,
        icon_svg(resolved.state, 0),
        escaped_label
    )
}

pub fn kr_autopilot_body(app: &mut AutopilotApp, kr: &Value) -> String {
    let resolved = app.state_of(kr);
    let detail = match &resolved.run {
        Some(run) => app.detail_text(run),
        None => String::new(),
    };
    let badge = badge_button(app, kr);
    if detail.is_empty() {
        badge
    } else {
        format!(
            "{badge}<span class=\"autopilot-detail\">{}</span>",
            html_escape(&detail)
        )
    }
}

pub fn render_kr_autopilot(app: &mut AutopilotApp, kr: &Value) -> String {
    let body = kr_autopilot_body(app, kr);
    format!(
        r#"<div class="kr-autopilot" data-kr-autopilot-host="{}">{body}</div>"#,
        html_escape(&kr_id(kr))
    )
}

pub fn render_run_autopilot(app: &AutopilotApp, run: &Value) -> String {
    let info = autopilot_state(Some(run));
    let label = app.state_label(info.state);
    let raw = if info.raw_status.is_empty() {
        "?".to_string()
    } else {
        info.raw_status.clone()
    };
    let reason = app.reason_text(run);
    let failures = app.failure_text(run);
    let output = app.last_output_text(run);
    let base_fallback = format!("Autopilot: {label}");
    let mut name = app.translate(
        "goals-autopilot-a11y",
        &base_fallback,
        &[("state", &label)],
    );
    let api_fallback = format!("API status: {raw}");
    name.push_str(" · ");
    name.push_str(&app.translate(
        "goals-autopilot-api-status",
        &api_fallback,
        &[("status", &raw)],
    ));
    if !reason.is_empty() {
        name.push_str(" · ");
        name.push_str(&reason);
    }
    if !failures.is_empty() {
        name.push_str(" · ");
        name.push_str(&failures);
    }
    if !output.is_empty() {
        name.push_str(" · ");
        name.push_str(&output);
    }
    let escaped_name = html_escape(&name);
    format!(
        r#"<span class="autopilot-badge is-static" data-autopilot-state="{}" aria-label="{}" title="{}"><span class="autopilot-badge-mark" aria-hidden="true">{}</span><span class="autopilot-badge-text">{}</span></span>"#,
        info.state,
        escaped_name,
        escaped_name,
        icon_svg(info.state, 0),
        html_escape(&label)
    )
}

pub fn render_objective_summary(app: &AutopilotApp, objective_id: &str) -> String {
    let runs = match app.runs_by_objective.get(objective_id) {
        Some(runs) => runs,
        None => return String::new(),
    };
    if runs.is_empty() {
        return String::new();
    }
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for run in runs {
        let info = autopilot_state(Some(run));
        *counts.entry(info.state.to_string()).or_insert(0usize) += 1;
    }
    let present: Vec<&str> = AUTOPILOT_STATES
        .iter()
        .copied()
        .filter(|name| counts.get(*name).copied().unwrap_or(0) > 0)
        .collect();
    let chips: String = present
        .iter()
        .map(|name| {
            format!(
                r#"<span class="autopilot-chip" data-autopilot-state="{name}" aria-hidden="true">{}<span>{}</span></span>"#,
                icon_svg(*name, 12),
                counts.get(*name).copied().unwrap_or(0)
            )
        })
        .collect();
    let spoken = present
        .iter()
        .map(|name| {
            format!(
                "{} {}",
                app.state_label(*name),
                counts.get(*name).copied().unwrap_or(0)
            )
        })
        .collect::<Vec<String>>()
        .join(", ");
    let fallback = format!("Autopilot: {spoken}");
    let label = app.translate(
        "goals-autopilot-objective-summary",
        &fallback,
        &[("states", &spoken)],
    );
    let escaped_label = html_escape(&label);
    let visible = app.translate("goals-autopilot-label", "Autopilot", &[]);
    format!(
        r#"<span class="autopilot-summary" data-autopilot-summary="{}" role="img" aria-label="{}" title="{}"><span class="autopilot-summary-label">{}</span>{chips}</span>"#,
        html_escape(objective_id),
        escaped_label,
        escaped_label,
        html_escape(&visible)
    )
}

pub fn render_autopilot_legend(app: &AutopilotApp) -> String {
    let title = app.translate("goals-autopilot-legend-title", "Autopilot states", &[]);
    let items: String = AUTOPILOT_STATES
        .iter()
        .map(|name| {
            format!(
                r#"<li class="autopilot-legend-item" data-autopilot-state="{name}"><span class="autopilot-legend-mark" aria-hidden="true">{}</span><span class="autopilot-legend-name">{}</span><span class="autopilot-legend-meaning">{}</span></li>"#,
                icon_svg(*name, 14),
                html_escape(&app.state_label(*name)),
                html_escape(&app.state_hint(*name))
            )
        })
        .collect();
    let hint = app.translate(
        "goals-autopilot-legend-hint",
        "The state comes from the goal-run API: status, reason, failures and last output.",
        &[],
    );
    let foot = app.translate(
        "goals-autopilot-binding-note",
        "A key result without a run stays manual.",
        &[],
    );
    format!(
        r#"<h3 class="autopilot-legend-title" id="goals-autopilot-legend-heading">{}</h3><p class="autopilot-legend-hint">{}</p><ul class="autopilot-legend-list" role="list">{items}</ul><p class="autopilot-legend-foot">{}</p>"#,
        html_escape(&title),
        html_escape(&hint),
        html_escape(&foot)
    )
}
