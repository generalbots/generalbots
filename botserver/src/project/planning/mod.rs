//! #4287–#4293 — Project planning flow: plain-language intake, typed editable
//! WBS, feasible schedule/cost/critical path, roster allocation, leveling,
//! earlier-delivery simulation and revision-bound exactly-once publication.

pub mod brief;
pub mod calendar;
pub mod handlers;
pub mod leveling;
pub mod ops;
pub mod publish;
pub mod review;
pub mod roster;
pub mod scheduler;
pub mod simulation;
pub mod store;
pub mod types;
pub mod wbs;

pub use handlers::configure_planning_routes;
pub use types::*;

#[cfg(test)]
mod tests;
