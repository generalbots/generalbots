//! Rust port of the Tickets SLA escalation reducer (#4112).

use crate::common::{iso_utc, parse_iso_ms};
use std::collections::BTreeMap;

pub const MINUTE: i64 = 60_000;

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub case_id: String,
    pub obligation: String,
    pub policy_revision: String,
    pub trigger: String,
    pub owner: String,
    pub next_team: String,
    pub fallback_team: String,
    pub ack_minutes: f64,
    pub ack_due_at: Option<i64>,
    pub customer_deadline: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HistoryItem {
    pub event: String,
    pub at: i64,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Episode {
    pub case_id: String,
    pub obligation: String,
    pub policy_revision: String,
    pub trigger: String,
    pub owner: String,
    pub next_team: String,
    pub fallback_team: String,
    pub ack_minutes: f64,
    pub customer_deadline: Option<i64>,
    pub state: String,
    pub requested_at: Option<i64>,
    pub ack_due_at: Option<i64>,
    pub accepted_at: Option<i64>,
    pub accepted_by: String,
    pub expired_at: Option<i64>,
    pub resolved_at: Option<i64>,
    pub reopened_at: Option<i64>,
    pub reason: String,
    pub previous_owner: String,
    pub history: Vec<HistoryItem>,
}

#[derive(Clone, Debug, Default)]
pub struct Actor {
    pub owner: String,
    pub team: String,
}

#[derive(Clone, Debug)]
pub enum Action {
    Request,
    Acknowledge,
    Expire,
    Refresh,
    Respond { internal: bool },
    Note,
    Resolve,
    Reopen,
    Reassign,
    Supersede { reason: String },
}

pub fn episode_key(case_id: &str, obligation: &str, revision: &str) -> String {
    let obligation = if obligation.is_empty() {
        "first_response"
    } else {
        obligation
    };
    let revision = if revision.is_empty() {
        "default"
    } else {
        revision
    };
    format!("{case_id}|{obligation}|{revision}")
}

pub fn default_plan() -> Plan {
    Plan {
        case_id: "case-1".to_string(),
        obligation: "first_response".to_string(),
        policy_revision: "p1".to_string(),
        trigger: "first_response_at_risk".to_string(),
        owner: "agent@example.com".to_string(),
        next_team: "tier-1".to_string(),
        fallback_team: "tier-2".to_string(),
        ack_minutes: 5.0,
        ack_due_at: None,
        customer_deadline: Some(crate::common::utc_ms(2026, 12, 15, 16)),
    }
}

fn push(mut episode: Episode, event: &str, at: i64, detail: &str) -> Episode {
    episode.history.push(HistoryItem {
        event: event.to_string(),
        at,
        detail: detail.to_string(),
    });
    episode
}

pub fn create_episode(plan: &Plan) -> Episode {
    let mut ack_minutes = plan.ack_minutes;
    if !ack_minutes.is_finite() || ack_minutes <= 0.0 {
        ack_minutes = 5.0;
    }
    let ack_due_at = match plan.ack_due_at {
        Some(value) => Some(value),
        None => None,
    };
    Episode {
        case_id: plan.case_id.clone(),
        obligation: if plan.obligation == "resolution" {
            "resolution".to_string()
        } else {
            "first_response".to_string()
        },
        policy_revision: if plan.policy_revision.is_empty() {
            "default".to_string()
        } else {
            plan.policy_revision.clone()
        },
        trigger: if plan.trigger.is_empty() {
            "first_response_at_risk".to_string()
        } else {
            plan.trigger.clone()
        },
        owner: plan.owner.clone(),
        next_team: if plan.next_team.is_empty() {
            "tier-1".to_string()
        } else {
            plan.next_team.clone()
        },
        fallback_team: if plan.fallback_team.is_empty() {
            "tier-2".to_string()
        } else {
            plan.fallback_team.clone()
        },
        ack_minutes,
        customer_deadline: plan.customer_deadline,
        state: "idle".to_string(),
        requested_at: None,
        ack_due_at,
        accepted_at: None,
        accepted_by: String::new(),
        expired_at: None,
        resolved_at: None,
        reopened_at: None,
        reason: String::new(),
        previous_owner: String::new(),
        history: Vec::new(),
    }
}

fn request(episode: &Episode, at: i64, owner: &str) -> Episode {
    if episode.state == "accepted" {
        return episode.clone();
    }
    if episode.state == "requested" && (owner.is_empty() || owner == episode.owner) {
        return episode.clone();
    }
    let mut next = episode.clone();
    if !owner.is_empty() {
        next.owner = owner.to_string();
    }
    next.state = "requested".to_string();
    next.requested_at = Some(at);
    next.ack_due_at = Some(at + (episode.ack_minutes * MINUTE as f64) as i64);
    next.accepted_at = None;
    next.accepted_by.clear();
    next.expired_at = None;
    next.reason.clear();
    let detail = next.owner.clone();
    push(next, "requested", at, &detail)
}

fn expire(episode: &Episode, at: i64) -> Episode {
    if episode.state != "requested" || episode.ack_due_at.is_none() {
        return episode.clone();
    }
    if at < episode.ack_due_at.unwrap_or(0) {
        return episode.clone();
    }
    let mut next = episode.clone();
    next.previous_owner = episode.owner.clone();
    next.state = "expired".to_string();
    next.expired_at = Some(at);
    next.owner = episode.fallback_team.clone();
    next.reason = "ack_timeout".to_string();
    let detail = episode.fallback_team.clone();
    push(next, "expired", at, &detail)
}

fn acknowledge(episode: &Episode, at: i64, actor: Option<&Actor>) -> Episode {
    if episode.state != "requested" {
        return episode.clone();
    }
    if let Some(due) = episode.ack_due_at {
        if at >= due {
            return expire(episode, at);
        }
    }
    let owner = actor.map(|item| item.owner.clone()).unwrap_or_default();
    if !owner.is_empty()
        && !episode.owner.is_empty()
        && owner != episode.owner
        && owner != episode.next_team
    {
        return episode.clone();
    }
    let accepted_by = if !owner.is_empty() {
        owner
    } else if !episode.owner.is_empty() {
        episode.owner.clone()
    } else {
        episode.next_team.clone()
    };
    let mut next = episode.clone();
    next.state = "accepted".to_string();
    next.accepted_at = Some(at);
    next.accepted_by = accepted_by.clone();
    next.owner = accepted_by.clone();
    push(next, "accepted", at, &accepted_by)
}

fn respond(episode: &Episode, at: i64, internal: bool) -> Episode {
    if internal {
        return episode.clone();
    }
    if episode.obligation != "first_response" {
        return episode.clone();
    }
    if matches!(episode.state.as_str(), "superseded" | "resolved" | "expired") {
        return episode.clone();
    }
    let mut next = episode.clone();
    next.state = "superseded".to_string();
    next.reason = "public_response".to_string();
    push(next, "superseded", at, "public_response")
}

fn resolve_episode(episode: &Episode, at: i64) -> Episode {
    let mut next = episode.clone();
    next.obligation = "resolution".to_string();
    next.state = "resolved".to_string();
    next.resolved_at = Some(at);
    next.reason = "resolved".to_string();
    push(next, "resolved", at, "resolution")
}

fn reopen_episode(episode: &Episode, at: i64) -> Episode {
    let mut next = episode.clone();
    next.obligation = "first_response".to_string();
    next.state = "idle".to_string();
    next.reopened_at = Some(at);
    next.requested_at = None;
    next.ack_due_at = None;
    next.accepted_at = None;
    next.accepted_by.clear();
    next.expired_at = None;
    next.reason = "reopened".to_string();
    push(next, "reopened", at, "first_response")
}

fn reassign(episode: &Episode, at: i64, actor: Option<&Actor>) -> Episode {
    let owner = actor.map(|item| item.owner.clone()).unwrap_or_default();
    if owner.is_empty() || owner == episode.owner {
        return episode.clone();
    }
    if episode.state == "accepted" {
        return episode.clone();
    }
    let mut next = episode.clone();
    next.previous_owner = episode.owner.clone();
    next.owner = owner.clone();
    next.state = "superseded".to_string();
    next.reason = "reassignment".to_string();
    let pushed = push(next, "superseded", at, "reassignment");
    request(&pushed, at, &owner)
}

fn supersede(episode: &Episode, at: i64, reason: &str) -> Episode {
    let mut next = episode.clone();
    next.state = "superseded".to_string();
    next.reason = if reason.is_empty() {
        "superseded".to_string()
    } else {
        reason.to_string()
    };
    let detail = next.reason.clone();
    push(next, "superseded", at, &detail)
}

pub fn transition(
    episode: &Episode,
    action: Action,
    at: i64,
    actor: Option<&Actor>,
) -> Episode {
    match action {
        Action::Request => {
            let owner = if episode.owner.is_empty() {
                actor.map(|item| item.owner.clone()).unwrap_or_default()
            } else {
                String::new()
            };
            request(episode, at, &owner)
        }
        Action::Acknowledge => acknowledge(episode, at, actor),
        Action::Expire | Action::Refresh => expire(episode, at),
        Action::Respond { internal } => respond(episode, at, internal),
        Action::Note => episode.clone(),
        Action::Resolve => resolve_episode(episode, at),
        Action::Reopen => reopen_episode(episode, at),
        Action::Reassign => reassign(episode, at, actor),
        Action::Supersede { reason } => supersede(episode, at, &reason),
    }
}

#[derive(Clone, Debug, Default)]
pub struct PreviewView {
    pub case_id: String,
    pub obligation: String,
    pub policy_revision: String,
    pub trigger: String,
    pub state: String,
    pub pending: bool,
    pub overdue: bool,
    pub accepted: bool,
    pub owner_until_acceptance: String,
    pub next_owner: String,
    pub next_team: String,
    pub fallback_team: String,
    pub ack_due_at: Option<i64>,
    pub customer_deadline: Option<i64>,
    pub history: Vec<HistoryItem>,
    pub message_key: String,
}

pub fn preview(episode: &Episode, at: i64) -> PreviewView {
    let pending = episode.state == "requested";
    let overdue = pending && episode.ack_due_at.map(|due| at >= due).unwrap_or(false);
    let accepted = episode.state == "accepted";
    let owner_until = if accepted {
        episode.accepted_by.clone()
    } else {
        episode.owner.clone()
    };
    let next_owner = if accepted {
        episode.accepted_by.clone()
    } else if overdue {
        episode.fallback_team.clone()
    } else {
        episode.owner.clone()
    };
    let message_key = if overdue {
        "tickets-escalation-overdue"
    } else {
        match episode.state.as_str() {
            "requested" => "tickets-escalation-pending",
            "accepted" => "tickets-escalation-accepted",
            "expired" => "tickets-escalation-expired",
            "superseded" => "tickets-escalation-superseded",
            "resolved" => "tickets-escalation-resolved",
            _ => "tickets-escalation-state-idle",
        }
    };
    PreviewView {
        case_id: episode.case_id.clone(),
        obligation: episode.obligation.clone(),
        policy_revision: episode.policy_revision.clone(),
        trigger: episode.trigger.clone(),
        state: episode.state.clone(),
        pending,
        overdue,
        accepted,
        owner_until_acceptance: owner_until,
        next_owner,
        next_team: episode.next_team.clone(),
        fallback_team: episode.fallback_team.clone(),
        ack_due_at: episode.ack_due_at,
        customer_deadline: episode.customer_deadline,
        history: episode.history.clone(),
        message_key: message_key.to_string(),
    }
}

pub fn message_fallback(episode: &Episode, overdue: bool) -> &'static str {
    if overdue {
        return "Acknowledgment overdue";
    }
    match episode.state.as_str() {
        "requested" => "Waiting for acknowledgment",
        "accepted" => "Escalation accepted",
        "expired" => "Acknowledgment expired",
        "superseded" => "Escalation superseded",
        "resolved" => "Obligation resolved",
        _ => "Ready to request",
    }
}

pub fn attr_value(fragment: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = fragment.find(&needle)? + needle.len();
    let rest = fragment.get(start..)?;
    let end = rest.find('"')?;
    rest.get(..end).map(str::to_string)
}

pub fn read_plan(fragment: &str) -> Plan {
    let text = |name: &str| attr_value(fragment, name).unwrap_or_default();
    let ack_text = attr_value(fragment, "data-escalation-ack-minutes").unwrap_or_default();
    let ack_minutes = match ack_text.parse::<f64>() {
        Ok(number) if number > 0.0 => number,
        _ => 5.0,
    };
    let ack_due = attr_value(fragment, "data-escalation-ack-due-at")
        .and_then(|value| parse_iso_ms(&value));
    let customer = attr_value(fragment, "data-escalation-customer-deadline")
        .and_then(|value| parse_iso_ms(&value));
    let obligation = text("data-escalation-obligation");
    let revision = text("data-escalation-policy-revision");
    let trigger = text("data-escalation-trigger");
    let next_team = text("data-escalation-next-team");
    let fallback = text("data-escalation-fallback-team");
    Plan {
        case_id: text("data-escalation-case"),
        obligation: if obligation.is_empty() {
            "first_response".to_string()
        } else {
            obligation
        },
        policy_revision: if revision.is_empty() {
            "default".to_string()
        } else {
            revision
        },
        trigger: if trigger.is_empty() {
            "first_response_at_risk".to_string()
        } else {
            trigger
        },
        owner: text("data-escalation-owner"),
        next_team: if next_team.is_empty() {
            "tier-1".to_string()
        } else {
            next_team
        },
        fallback_team: if fallback.is_empty() {
            "tier-2".to_string()
        } else {
            fallback
        },
        ack_minutes,
        ack_due_at: ack_due,
        customer_deadline: customer,
    }
}

pub fn iso_from_ms(value: i64) -> String {
    iso_utc(value)
}

#[derive(Clone, Debug, Default)]
pub struct EscalationStore {
    pub episodes: BTreeMap<String, Episode>,
}
