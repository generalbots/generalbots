//! Named-agent roster and group-chat routing (#3089).
//!
//! The roster is **per person**: `create`/`list`/`update`/`delete` always take
//! the owner from the authenticated caller and the folded state only ever holds
//! that owner's agents, so one person cannot read or edit another person's
//! agent. Duplicate ids or a foreign id simply are not found.
//!
//! - [`agent`] — the `NamedAgent` shape, its bounds and the create/update
//!   patches.
//! - [`error`] — the typed refusals shared by the API and the chat hook.
//! - [`frames`] / [`store`] — the append-only log, its fold and the
//!   owner-scoped CRUD service; [`repo`] is the Postgres implementation.
//! - [`routing`] — the group-chat plan: which agents answer one message, in
//!   which order, and how each reply is attributed.

pub mod agent;
pub mod error;
pub mod frames;
pub mod repo;
pub mod routing;
pub mod store;

#[cfg(test)]
mod agent_tests;
#[cfg(test)]
mod error_tests;
#[cfg(test)]
mod frames_tests;
#[cfg(test)]
mod routing_tests;
#[cfg(test)]
mod store_tests;

pub use agent::{
    AgentDraft, AgentPatch, NamedAgent, MAX_AGENTS, MAX_INSTRUCTIONS_LEN, MAX_NAME_LEN,
    MAX_ROLE_LEN, USER_HANDLE,
};
pub use error::RosterError;
pub use frames::{RosterFrame, RosterLog, RosterOp, ROSTER_FRAME};
pub use repo::PgRosterRepo;
pub use routing::{AgentReply, Attribution, GroupRoute, GroupTranscript, GroupTurn};
pub use store::{MemoryRosterRepo, Roster, RosterRepo, RosterService};
