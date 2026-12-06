//! One named agent due to answer a group message (#3089).
//!
//! The roster lives in `botagent`; the socket layer keeps this plain shape so
//! the chat plumbing never depends on the optional agent crate. The routing
//! hook fills it from the roster plan, the turn runner iterates it, and the run
//! sink stamps every frame of the turn with it.

use uuid::Uuid;

/// One agent due to answer, in delivery order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AgentTurn {
    pub(super) agent_id: Uuid,
    pub(super) agent_name: String,
    pub(super) role: String,
    pub(super) order: usize,
}
