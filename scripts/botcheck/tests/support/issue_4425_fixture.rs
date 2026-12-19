//! Deterministic in-memory fixture for #4425 acceptance checks.

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Agent(u8),
    Queue(u8),
    Unrouted,
}

#[derive(Clone, PartialEq, Eq)]
pub struct History {
    pub to_agent: Option<u8>,
    pub to_queue: Option<u8>,
    pub audit_only: bool,
    pub notes: String,
}

#[derive(Clone)]
pub struct Session {
    pub agent: Option<u8>,
    pub queue: Option<u8>,
    pub status: &'static str,
    pub transfer_count: i32,
    pub history: Vec<History>,
}

pub struct ResultOutcome {
    pub status: &'static str,
    pub owner: String,
    pub saved: Option<Session>,
}

fn owner_label(agent: Option<u8>, queue: Option<u8>) -> String {
    match (agent, queue) {
        (Some(agent), _) => format!("agent {agent}"),
        (None, Some(queue)) => format!("queue {queue}"),
        (None, None) => "unassigned".to_string(),
    }
}

pub fn transfer(
    session: &Session,
    target: Target,
    notes: &str,
    audit_only: bool,
    from_agent: Option<u8>,
    expected_count: Option<i32>,
    write_fails: bool,
    closed_while_submitting: bool,
) -> ResultOutcome {
    let owner = owner_label(session.agent, session.queue);
    if audit_only && !matches!(target, Target::Unrouted) {
        return ResultOutcome {
            status: "400",
            owner,
            saved: None,
        };
    }
    if matches!(target, Target::Unrouted) && !audit_only {
        return ResultOutcome {
            status: "400",
            owner,
            saved: None,
        };
    }
    let mut working = session.clone();
    if closed_while_submitting {
        working.status = "ended";
    }
    let already_destined = match target {
        Target::Agent(agent) => working.agent == Some(agent),
        Target::Queue(queue) => {
            working.queue == Some(queue)
                && working.agent.is_none()
                && working.status == "waiting"
        }
        Target::Unrouted => false,
    };
    if already_destined && !audit_only {
        return ResultOutcome {
            status: "200",
            owner,
            saved: Some(working),
        };
    }
    if !audit_only && working.status == "ended" {
        return ResultOutcome {
            status: "409",
            owner,
            saved: None,
        };
    }
    if !audit_only {
        if let Some(expected) = from_agent {
            if working.agent != Some(expected) {
                return ResultOutcome {
                    status: "409",
                    owner,
                    saved: None,
                };
            }
        }
        if let Some(expected) = expected_count {
            if working.transfer_count != expected {
                return ResultOutcome {
                    status: "409",
                    owner,
                    saved: None,
                };
            }
        }
    }
    if write_fails {
        return ResultOutcome {
            status: "500",
            owner,
            saved: None,
        };
    }
    if !audit_only {
        working.transfer_count += 1;
        match target {
            Target::Agent(agent) => {
                working.agent = Some(agent);
                working.status = "active";
            }
            Target::Queue(queue) => {
                working.agent = None;
                working.queue = Some(queue);
                working.status = "waiting";
            }
            Target::Unrouted => {}
        }
    }
    working.history.push(History {
        to_agent: match target {
            Target::Agent(agent) if !audit_only => Some(agent),
            _ => None,
        },
        to_queue: match target {
            Target::Queue(queue) if !audit_only => Some(queue),
            _ => None,
        },
        audit_only,
        notes: notes.to_string(),
    });
    ResultOutcome {
        status: "200",
        owner,
        saved: Some(working),
    }
}
