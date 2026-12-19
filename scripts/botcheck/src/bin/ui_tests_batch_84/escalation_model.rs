pub const MINUTE: i64 = 60_000;
pub const ACK_FALLBACK_MINUTES: i64 = 5;

#[derive(Clone, Debug, PartialEq)]
pub struct HistoryEntry {
    pub event: &'static str,
    pub at: i64,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Episode {
    pub case_id: String,
    pub obligation: &'static str,
    pub policy_revision: String,
    pub trigger: String,
    pub owner: String,
    pub next_team: String,
    pub fallback_team: String,
    pub ack_minutes: i64,
    pub customer_deadline: Option<i64>,
    pub state: &'static str,
    pub requested_at: Option<i64>,
    pub ack_due_at: Option<i64>,
    pub accepted_at: Option<i64>,
    pub accepted_by: String,
    pub expired_at: Option<i64>,
    pub resolved_at: Option<i64>,
    pub reopened_at: Option<i64>,
    pub reason: String,
    pub previous_owner: String,
    pub history: Vec<HistoryEntry>,
}

fn push(episode: &mut Episode, event: &'static str, at: i64, detail: &str) -> Episode {
    episode.history.push(HistoryEntry {
        event,
        at,
        detail: detail.to_string(),
    });
    episode.clone()
}

pub fn create_episode(case_id: &str) -> Episode {
    Episode {
        case_id: case_id.to_string(),
        obligation: "first_response",
        policy_revision: "p1".to_string(),
        trigger: "first_response_at_risk".to_string(),
        owner: "agent@example.com".to_string(),
        next_team: "tier-1".to_string(),
        fallback_team: "tier-2".to_string(),
        ack_minutes: ACK_FALLBACK_MINUTES,
        customer_deadline: Some(1_797_350_400_000),
        state: "idle",
        requested_at: None,
        ack_due_at: None,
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

pub fn episode_key(case_id: &str, obligation: &str, revision: &str) -> String {
    format!("{case_id}|{obligation}|{revision}")
}

fn request(mut episode: Episode, at: i64, owner: &str) -> Episode {
    if episode.state == "accepted" {
        return episode;
    }
    if episode.state == "requested" && (owner.is_empty() || owner == episode.owner) {
        return episode;
    }
    if !owner.is_empty() {
        episode.owner = owner.to_string();
    }
    episode.state = "requested";
    episode.requested_at = Some(at);
    episode.ack_due_at = Some(at + episode.ack_minutes * MINUTE);
    episode.accepted_at = None;
    episode.accepted_by.clear();
    episode.expired_at = None;
    episode.reason.clear();
    let detail = episode.owner.clone();
    push(&mut episode, "requested", at, &detail)
}

fn expire(mut episode: Episode, at: i64) -> Episode {
    if episode.state != "requested" || episode.ack_due_at.is_none() {
        return episode;
    }
    if at < episode.ack_due_at.unwrap_or(0) {
        return episode;
    }
    episode.previous_owner = episode.owner.clone();
    episode.state = "expired";
    episode.expired_at = Some(at);
    episode.owner = episode.fallback_team.clone();
    episode.reason = "ack_timeout".to_string();
    let detail = episode.fallback_team.clone();
    push(&mut episode, "expired", at, &detail)
}

fn acknowledge(mut episode: Episode, at: i64, actor_owner: &str) -> Episode {
    if episode.state != "requested" {
        return episode;
    }
    if let Some(due) = episode.ack_due_at {
        if at >= due {
            return expire(episode, at);
        }
    }
    let owner = actor_owner;
    if !owner.is_empty() && !episode.owner.is_empty() && owner != episode.owner && owner != episode.next_team {
        return episode;
    }
    let accepted_by = if !owner.is_empty() {
        owner.to_string()
    } else if !episode.owner.is_empty() {
        episode.owner.clone()
    } else {
        episode.next_team.clone()
    };
    episode.state = "accepted";
    episode.accepted_at = Some(at);
    episode.accepted_by = accepted_by.clone();
    episode.owner = accepted_by.clone();
    push(&mut episode, "accepted", at, &accepted_by)
}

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
    Supersede(&'static str),
}

pub fn transition(episode: &Episode, action: Action, at: i64, actor_owner: &str) -> Episode {
    match action {
        Action::Request => {
            let owner = if episode.owner.is_empty() { actor_owner } else { "" };
            request(episode.clone(), at, owner)
        }
        Action::Acknowledge => acknowledge(episode.clone(), at, actor_owner),
        Action::Expire | Action::Refresh => expire(episode.clone(), at),
        Action::Note => episode.clone(),
        Action::Respond { internal } => {
            if internal || episode.obligation != "first_response" {
                return episode.clone();
            }
            if matches!(episode.state, "superseded" | "resolved" | "expired") {
                return episode.clone();
            }
            let mut next = episode.clone();
            next.state = "superseded";
            next.reason = "public_response".to_string();
            push(&mut next, "superseded", at, "public_response")
        }
        Action::Resolve => {
            let mut next = episode.clone();
            next.obligation = "resolution";
            next.state = "resolved";
            next.resolved_at = Some(at);
            next.reason = "resolved".to_string();
            push(&mut next, "resolved", at, "resolution")
        }
        Action::Reopen => {
            let mut next = episode.clone();
            next.obligation = "first_response";
            next.state = "idle";
            next.reopened_at = Some(at);
            next.requested_at = None;
            next.ack_due_at = None;
            next.accepted_at = None;
            next.accepted_by.clear();
            next.expired_at = None;
            next.reason = "reopened".to_string();
            push(&mut next, "reopened", at, "first_response")
        }
        Action::Reassign => {
            if actor_owner.is_empty() || actor_owner == episode.owner || episode.state == "accepted" {
                return episode.clone();
            }
            let mut next = episode.clone();
            next.previous_owner = episode.owner.clone();
            next.owner = actor_owner.to_string();
            next.state = "superseded";
            next.reason = "reassignment".to_string();
            push(&mut next, "superseded", at, "reassignment");
            request(next, at, actor_owner)
        }
        Action::Supersede(reason) => {
            let mut next = episode.clone();
            next.state = "superseded";
            next.reason = reason.to_string();
            push(&mut next, "superseded", at, reason)
        }
    }
}

pub struct Preview {
    pub obligation: &'static str,
    pub trigger: String,
    pub state: &'static str,
    pub owner_until_acceptance: String,
    pub next_owner: String,
    pub next_team: String,
    pub fallback_team: String,
    pub ack_due_at: Option<i64>,
    pub customer_deadline: Option<i64>,
    pub message_key: &'static str,
}

pub fn message_key(episode: &Episode, overdue: bool) -> &'static str {
    if overdue {
        return "tickets-escalation-overdue";
    }
    match episode.state {
        "requested" => "tickets-escalation-pending",
        "accepted" => "tickets-escalation-accepted",
        "expired" => "tickets-escalation-expired",
        "superseded" => "tickets-escalation-superseded",
        "resolved" => "tickets-escalation-resolved",
        _ => "tickets-escalation-state-idle",
    }
}

pub fn preview(episode: &Episode, at: i64) -> Preview {
    let pending = episode.state == "requested";
    let overdue = pending && episode.ack_due_at.map(|due| at >= due).unwrap_or(false);
    let accepted = episode.state == "accepted";
    Preview {
        obligation: episode.obligation,
        trigger: episode.trigger.clone(),
        state: episode.state,
        owner_until_acceptance: if accepted {
            episode.accepted_by.clone()
        } else {
            episode.owner.clone()
        },
        next_owner: if accepted {
            episode.accepted_by.clone()
        } else if overdue {
            episode.fallback_team.clone()
        } else {
            episode.owner.clone()
        },
        next_team: episode.next_team.clone(),
        fallback_team: episode.fallback_team.clone(),
        ack_due_at: episode.ack_due_at,
        customer_deadline: episode.customer_deadline,
        message_key: message_key(episode, overdue),
    }
}
