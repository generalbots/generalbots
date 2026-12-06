//! Group-chat routing for named agents (#3089).
//!
//! One chat message can address several agents (`@ana @bob`). `plan` turns the
//! addressed handles into a delivery plan with **one deterministic turn
//! order**: the roster's own order (creation time, then handle), never the
//! order the handles happened to appear in the sentence. Two messages that
//! address the same set of agents therefore always run the agents in the same
//! order, so a replay, a retry and a parallel client all see the same
//! conversation.
//!
//! A message that addresses nobody is delivered to every enabled agent (a
//! broadcast). A handle that names no agent of this roster is a
//! [`RosterError::UnknownAgent`] refusal, and a handle that names a disabled
//! agent is [`RosterError::AgentDisabled`]: neither is silently dropped, so a
//! typo can never reach the wrong agent or stall the chat.
//!
//! Every reply is attributed: [`AgentReply`] carries the agent id, the handle,
//! the role and the turn number, which is what the chat frame shows next to the
//! answer and what the transcript keeps when the reply is stored.

use serde::Serialize;
use uuid::Uuid;

use super::agent::USER_HANDLE;
use super::error::RosterError;
use super::store::Roster;

/// One agent due to answer, in delivery order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupTurn {
    /// 1-based position in the plan.
    pub order: usize,
    pub agent_id: Uuid,
    pub agent_name: String,
    pub role: String,
}

impl GroupTurn {
    /// The attribution of the reply this turn produces.
    #[must_use]
    pub fn attribution(&self) -> Attribution {
        Attribution {
            order: self.order,
            agent_id: self.agent_id,
            agent_name: self.agent_name.clone(),
            role: self.role.clone(),
        }
    }

    /// Attributes one answer to this agent.
    #[must_use]
    pub fn attribute(&self, content: &str) -> AgentReply {
        AgentReply {
            attribution: self.attribution(),
            content: content.to_string(),
        }
    }
}

/// Who a reply belongs to. Serializable so the chat frame carries it as is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Attribution {
    pub order: usize,
    pub agent_id: Uuid,
    pub agent_name: String,
    pub role: String,
}

/// One attributed answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentReply {
    pub attribution: Attribution,
    pub content: String,
}

/// The delivery plan of one group message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupRoute {
    /// Handles named by the message, in reading order and deduplicated.
    pub addressees: Vec<String>,
    /// Agents that answer, in delivery order.
    pub turns: Vec<GroupTurn>,
    /// True when the message named nobody and the whole room answers.
    pub broadcast: bool,
}

impl GroupRoute {
    /// True when at least one agent is due to answer.
    #[must_use]
    pub fn is_addressed(&self) -> bool {
        !self.turns.is_empty()
    }

    /// True when several agents answer the same message.
    #[must_use]
    pub fn is_group(&self) -> bool {
        self.turns.len() > 1
    }
}

fn is_handle_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.'
}

/// Every `@handle` of the message, normalized and deduplicated in reading
/// order. An `@` that follows a letter or a digit belongs to an address
/// (`ana@example.com`), not to an agent. The reserved `@user` handle names the
/// human participant, so it is not an agent address and is skipped.
#[must_use]
pub fn parse_handles(text: &str) -> Vec<String> {
    let mut handles: Vec<String> = Vec::new();
    let mut after_alphanumeric = false;
    for (index, ch) in text.char_indices() {
        if ch == '@' && !after_alphanumeric {
            let rest = &text[index + ch.len_utf8()..];
            let handle: String = rest.chars().take_while(|ch| is_handle_char(*ch)).collect();
            let normalized = handle.trim().to_lowercase();
            if !normalized.is_empty() && normalized != USER_HANDLE && !handles.contains(&normalized)
            {
                handles.push(normalized);
            }
        }
        after_alphanumeric = ch.is_alphanumeric();
    }
    handles
}

/// Plans the delivery of one group message to the roster of its owner.
pub fn plan(roster: &Roster, text: &str) -> Result<GroupRoute, RosterError> {
    let addressees = parse_handles(text);
    if addressees.is_empty() {
        let turns = roster
            .enabled()
            .iter()
            .enumerate()
            .map(|(index, agent)| GroupTurn {
                order: index + 1,
                agent_id: agent.id,
                agent_name: agent.name.clone(),
                role: agent.role.clone(),
            })
            .collect();
        return Ok(GroupRoute {
            addressees,
            turns,
            broadcast: true,
        });
    }

    // Resolve first: an unknown or disabled handle refuses the whole message
    // instead of delivering it to part of the room.
    let mut selected: Vec<Uuid> = Vec::with_capacity(addressees.len());
    for handle in &addressees {
        let agent = roster
            .find(handle)
            .ok_or_else(|| RosterError::UnknownAgent {
                handle: handle.clone(),
            })?;
        if !agent.enabled {
            return Err(RosterError::AgentDisabled {
                handle: handle.clone(),
            });
        }
        selected.push(agent.id);
    }

    // Deterministic turn order: the roster order, not the mention order.
    let turns = roster
        .enabled()
        .iter()
        .filter(|agent| selected.contains(&agent.id))
        .enumerate()
        .map(|(index, agent)| GroupTurn {
            order: index + 1,
            agent_id: agent.id,
            agent_name: agent.name.clone(),
            role: agent.role.clone(),
        })
        .collect();
    Ok(GroupRoute {
        addressees,
        turns,
        broadcast: false,
    })
}

/// The replies of one group message, in the planned order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupTranscript {
    /// The message the room answered.
    pub text: String,
    /// The plan the replies must follow.
    pub turns: Vec<GroupTurn>,
    replies: Vec<AgentReply>,
}

impl GroupTranscript {
    #[must_use]
    pub fn new(text: &str, route: &GroupRoute) -> Self {
        Self {
            text: text.to_string(),
            turns: route.turns.clone(),
            replies: Vec::new(),
        }
    }

    /// The turns recorded so far, in order.
    #[must_use]
    pub fn replies(&self) -> &[AgentReply] {
        &self.replies
    }

    /// The turn due next, `None` when every agent has answered.
    #[must_use]
    pub fn next(&self) -> Option<&GroupTurn> {
        self.turns.get(self.replies.len())
    }

    /// Records the answer of the turn due next. A reply that arrives out of
    /// order is refused so the transcript can never attribute an answer to the
    /// wrong agent.
    pub fn push(&mut self, reply: AgentReply) -> Result<(), RosterError> {
        let expected = self.replies.len() + 1;
        if reply.attribution.order != expected {
            return Err(RosterError::OutOfOrder {
                expected,
                got: reply.attribution.order,
            });
        }
        if self.next().is_none() {
            return Err(RosterError::OutOfOrder {
                expected: expected + 1,
                got: reply.attribution.order,
            });
        }
        self.replies.push(reply);
        Ok(())
    }
}
