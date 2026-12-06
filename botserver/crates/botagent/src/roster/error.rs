//! Typed refusals of the named-agent roster (#3089).
//!
//! Every rule that can say "no" produces one of these instead of a string or a
//! panic, so the HTTP API and the chat hook answer with the same machine
//! readable shape (`{ "code": "...", ... }`). A request that names another
//! person's agent is refused as [`RosterError::UnknownAgentId`]: the roster is
//! owner scoped by construction, so a foreign id is simply not found and its
//! existence is never leaked.

use serde::Serialize;
use std::fmt;

/// One typed refusal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum RosterError {
    /// A message or a group chat addressed a handle no agent of this roster has.
    UnknownAgent { handle: String },
    /// The addressed agent exists but is disabled, so it cannot answer.
    AgentDisabled { handle: String },
    /// An id lookup found no agent owned by the caller.
    UnknownAgentId { id: String },
    /// Another agent of the same roster already uses the handle.
    DuplicateName { handle: String },
    /// The handle shape is not typable after `@`.
    InvalidName { reason: &'static str },
    /// A text field is longer than its bound.
    FieldTooLong { field: &'static str, max: usize },
    /// The roster already holds [`super::agent::MAX_AGENTS`] agents.
    RosterFull { max: usize },
    /// A durable frame carried another person's agent.
    OwnerMismatch,
    /// Replies were recorded out of the planned turn order.
    OutOfOrder { expected: usize, got: usize },
    /// The storage layer failed. The detail is logged, never returned.
    Storage { detail: String },
}

impl RosterError {
    /// Stable machine code, also the `code` field of the JSON body.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownAgent { .. } => "unknown_agent",
            Self::AgentDisabled { .. } => "agent_disabled",
            Self::UnknownAgentId { .. } => "unknown_agent_id",
            Self::DuplicateName { .. } => "duplicate_name",
            Self::InvalidName { .. } => "invalid_name",
            Self::FieldTooLong { .. } => "field_too_long",
            Self::RosterFull { .. } => "roster_full",
            Self::OwnerMismatch => "owner_mismatch",
            Self::OutOfOrder { .. } => "out_of_order",
            Self::Storage { .. } => "storage",
        }
    }

    /// HTTP status the API handler answers with.
    #[must_use]
    pub fn http_status(&self) -> u16 {
        match self {
            Self::UnknownAgent { .. } | Self::UnknownAgentId { .. } => 404,
            Self::DuplicateName { .. } | Self::OutOfOrder { .. } => 409,
            Self::OwnerMismatch => 403,
            Self::AgentDisabled { .. }
            | Self::InvalidName { .. }
            | Self::FieldTooLong { .. }
            | Self::RosterFull { .. } => 400,
            Self::Storage { .. } => 500,
        }
    }

    /// The handle the caller tried to reach, when the refusal is about one.
    #[must_use]
    pub fn handle(&self) -> Option<&str> {
        match self {
            Self::UnknownAgent { handle } | Self::AgentDisabled { handle } => Some(handle),
            _ => None,
        }
    }
}

impl fmt::Display for RosterError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownAgent { handle } => write!(formatter, "no agent named @{handle}"),
            Self::AgentDisabled { handle } => write!(formatter, "agent @{handle} is disabled"),
            Self::UnknownAgentId { id } => write!(formatter, "no agent with id {id}"),
            Self::DuplicateName { handle } => write!(formatter, "the handle @{handle} is taken"),
            Self::InvalidName { reason } => write!(formatter, "invalid agent name: {reason}"),
            Self::FieldTooLong { field, max } => {
                write!(formatter, "{field} is longer than {max} characters")
            }
            Self::RosterFull { max } => write!(formatter, "the roster holds at most {max} agents"),
            Self::OwnerMismatch => formatter.write_str("the agent belongs to another person"),
            Self::OutOfOrder { expected, got } => {
                write!(
                    formatter,
                    "reply {got} arrived while turn {expected} was due"
                )
            }
            Self::Storage { detail } => write!(formatter, "roster storage failed: {detail}"),
        }
    }
}

impl std::error::Error for RosterError {}
