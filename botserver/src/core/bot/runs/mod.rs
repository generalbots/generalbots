//! Chat runs: durable event log and resume helpers (#1665, #1666).
//!
//! The summary row lives in `agent_runs`; this module owns only the ordered
//! `run_events` log around it.
//!
//! #3089 adds named persistent agents on the same bus: `roster` +
//! `roster_registry` (the agents), `mention` (who a message names), `rooms` +
//! `room_turns` (group rooms and their turn lifecycle), `agent_progress`
//! (per-agent progress) and `agent_log` (their durable frames).

pub mod agent_log;
pub mod agent_progress;
pub mod bus;
pub mod caps;
pub mod caps_resolve;
pub mod code_exec;
pub mod goal_agent;
#[cfg(feature = "goals")]
pub mod goal_runner;
pub mod group_budget;
pub mod mention;
pub mod observability;
pub mod quality;
pub mod room_turns;
pub mod rooms;
pub mod roster;
pub mod roster_registry;
pub mod steering;
pub mod store;
pub mod subagents;
pub mod tools;
pub mod ttft;
pub mod ttft_stats;
