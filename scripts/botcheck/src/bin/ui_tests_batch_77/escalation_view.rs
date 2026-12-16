//! Rust port of the Tickets escalation preview host and markup (#4112).

use crate::common::iso_utc;
use crate::escalation_model as model;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct Host {
    pub hidden: bool,
    pub html: String,
    pub attrs: BTreeMap<String, String>,
}

fn esc(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn time_html(value: Option<i64>) -> String {
    match value {
        Some(ms) => {
            let iso = iso_utc(ms);
            format!("<time datetime=\"{iso}\">fmt:{iso}</time>")
        }
        None => "<span>Not set</span>".to_string(),
    }
}

fn fact(label_key: &str, label: &str, value_key: Option<&str>, value_html: &str) -> String {
    let label_html = format!("<dt data-i18n=\"{}\">{}</dt>", esc(label_key), esc(label));
    let value = match value_key {
        Some(key) => format!("<dd data-i18n=\"{}\">{}</dd>", esc(key), value_html),
        None => format!(
            "<dd data-escalation-value=\"{}\">{}</dd>",
            esc(label_key),
            value_html
        ),
    };
    format!("<div class=\"ticket-escalation-fact\">{label_html}{value}</div>")
}

pub fn render_html(episode: &model::Episode, at: i64) -> String {
    let view = model::preview(episode, at);
    let message = model::message_fallback(episode, view.overdue);
    let owner_text = if view.owner_until_acceptance.is_empty() {
        "Unassigned".to_string()
    } else {
        esc(&view.owner_until_acceptance)
    };
    let next_owner = if view.next_owner.is_empty() {
        "Unassigned".to_string()
    } else {
        esc(&view.next_owner)
    };
    let facts = [
        fact(
            "tickets-escalation-trigger",
            "Policy trigger",
            Some("tickets-escalation-trigger-first-response"),
            &esc(&episode.trigger),
        ),
        fact(
            "tickets-escalation-obligation",
            "Active obligation",
            Some("tickets-escalation-obligation-first-response"),
            &esc(&episode.obligation),
        ),
        fact(
            "tickets-escalation-owner",
            "Responsible until acceptance",
            None,
            &owner_text,
        ),
        fact("tickets-escalation-next-owner", "Next owner", None, &next_owner),
        fact(
            "tickets-escalation-next-team",
            "Next eligible team",
            None,
            &esc(&view.next_team),
        ),
        fact(
            "tickets-escalation-ack-deadline",
            "Acknowledgment deadline",
            None,
            &time_html(view.ack_due_at),
        ),
        fact(
            "tickets-escalation-customer-deadline",
            "Customer deadline (unchanged)",
            None,
            &time_html(view.customer_deadline),
        ),
        fact(
            "tickets-escalation-fallback",
            "Fallback",
            None,
            &esc(&view.fallback_team),
        ),
    ]
    .join("");
    let timeline: String = view
        .history
        .iter()
        .map(|item| {
            format!(
                "<li class=\"ticket-escalation-event\" data-event=\"{}\"><span>{}</span>{}</li>",
                esc(&item.event),
                esc(&item.event),
                time_html(Some(item.at))
            )
        })
        .collect();
    format!(
        "<section class=\"ticket-escalation\" id=\"ticket-escalation\" role=\"group\" aria-label=\"Escalation preview\" data-escalation-case=\"{}\" data-escalation-obligation=\"{}\" data-escalation-policy-revision=\"{}\" data-escalation-trigger=\"{}\" data-escalation-owner=\"{}\" data-escalation-next-team=\"{}\" data-escalation-fallback-team=\"{}\" data-escalation-ack-minutes=\"{}\" data-escalation-ack-due-at=\"{}\" data-escalation-customer-deadline=\"{}\" data-escalation-coverage=\"unavailable\" data-escalation-state=\"{}\"><header class=\"ticket-escalation-head\"><h3 data-i18n=\"tickets-escalation-title\">Escalation preview</h3></header><p class=\"ticket-escalation-state\" role=\"status\" aria-live=\"polite\">{}</p><dl class=\"ticket-escalation-facts\">{facts}</dl><p class=\"ticket-escalation-coverage\" data-coverage=\"unavailable\"><strong data-i18n=\"tickets-escalation-coverage\">Coverage</strong> <span data-i18n=\"tickets-escalation-coverage-unavailable\">No second-line coverage is available in this window.</span></p><ol class=\"ticket-escalation-timeline\">{timeline}</ol></section>",
        esc(&episode.case_id),
        esc(&episode.obligation),
        esc(&episode.policy_revision),
        esc(&episode.trigger),
        esc(&episode.owner),
        esc(&episode.next_team),
        esc(&episode.fallback_team),
        episode.ack_minutes,
        esc(&match episode.ack_due_at {
            Some(value) => iso_utc(value),
            None => String::new(),
        }),
        esc(&match episode.customer_deadline {
            Some(value) => iso_utc(value),
            None => String::new(),
        }),
        esc(&view.state),
        esc(message)
    )
}

pub fn render_host(host: &mut Host, episode: &model::Episode, at: i64) {
    host.hidden = false;
    host.html = render_html(episode, at);
    host.attrs.insert(
        "data-escalation-state".to_string(),
        episode.state.clone(),
    );
}

impl Host {
    pub fn enhance(
        &mut self,
        fragment: &str,
        store: &mut model::EscalationStore,
        at: i64,
    ) -> Option<model::Episode> {
        self.html = fragment.to_string();
        let plan = model::read_plan(fragment);
        if plan.case_id.is_empty() {
            return None;
        }
        let key = model::episode_key(&plan.case_id, &plan.obligation, &plan.policy_revision);
        let existing = match store.episodes.get(&key) {
            Some(found) => found.clone(),
            None => model::create_episode(&plan),
        };
        let episode = model::transition(&existing, model::Action::Refresh, at, None);
        store.episodes.insert(key, episode.clone());
        render_host(self, &episode, at);
        Some(episode)
    }
}

pub fn on_after_request(
    store: &mut model::EscalationStore,
    host: &mut Host,
    hx_put: &str,
    successful: bool,
    at: i64,
) {
    if !successful {
        return;
    }
    let parts: Vec<&str> = hx_put.split('/').filter(|part| !part.is_empty()).collect();
    if parts.len() < 4 || parts[0] != "api" || parts[1] != "tickets" {
        return;
    }
    let case_id = parts[2];
    let verb = parts[3];
    if !matches!(verb, "resolve" | "close" | "reopen") {
        return;
    }
    let plan = model::read_plan(&host.html);
    if plan.case_id != case_id {
        return;
    }
    let key = model::episode_key(&plan.case_id, &plan.obligation, &plan.policy_revision);
    let Some(episode) = store.episodes.get(&key).cloned() else {
        return;
    };
    let action = if verb == "reopen" {
        model::Action::Reopen
    } else {
        model::Action::Resolve
    };
    let next = model::transition(&episode, action, at, None);
    store.episodes.insert(key, next.clone());
    render_host(host, &next, at);
}

pub fn open_preview_ajax(case_id: &str, host_id: &str) -> Vec<(String, String, String)> {
    if case_id.is_empty() {
        return Vec::new();
    }
    vec![(
        "GET".to_string(),
        format!("/api/ui/tickets/{case_id}/escalation"),
        host_id.to_string(),
    )]
}

pub fn fragment(overrides: &[(&str, &str)]) -> String {
    let mut data: BTreeMap<&str, &str> = BTreeMap::new();
    for (key, value) in [
        ("case", "case-1"),
        ("obligation", "first_response"),
        ("revision", "p1"),
        ("trigger", "first_response_at_risk"),
        ("owner", "agent@example.com"),
        ("next", "tier-1"),
        ("fallback", "tier-2"),
        ("ack", "5"),
        ("ackDue", "2026-12-15T12:05:00Z"),
        ("customer", "2026-12-15T16:00:00Z"),
    ] {
        data.insert(key, value);
    }
    for (key, value) in overrides {
        data.insert(key, value);
    }
    let get = |key: &str| data.get(key).copied().unwrap_or_default();
    format!(
        "<section class=\"ticket-escalation\" id=\"ticket-escalation\" role=\"group\" aria-label=\"Escalation preview\" data-escalation-case=\"{}\" data-escalation-obligation=\"{}\" data-escalation-policy-revision=\"{}\" data-escalation-trigger=\"{}\" data-escalation-owner=\"{}\" data-escalation-next-team=\"{}\" data-escalation-fallback-team=\"{}\" data-escalation-ack-minutes=\"{}\" data-escalation-ack-due-at=\"{}\" data-escalation-customer-deadline=\"{}\" data-escalation-coverage=\"unavailable\" data-escalation-state=\"idle\"><p class=\"ticket-escalation-state\" role=\"status\" aria-live=\"polite\">Ready</p></section>",
        get("case"),
        get("obligation"),
        get("revision"),
        get("trigger"),
        get("owner"),
        get("next"),
        get("fallback"),
        get("ack"),
        get("ackDue"),
        get("customer")
    )
}
