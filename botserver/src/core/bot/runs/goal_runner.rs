//! Goal-run arithmetic (#1705) and demo-only checkpoint selection.
//!
//! The arithmetic now lives with the goals domain in
//! `botanalytics::goals::run_policy` (#3223) so the checkpoint policy, its
//! bounds and the demo flag are covered by one set of executed tests. This
//! module is the compatibility re-export used by the goal-run handlers.
//!
//! Only demo mode calls the step arithmetic: a real run moves a key result
//! through work (a program or a metric source), never by adding a fixed step.

pub use botanalytics::goals::{
    clamp_interval, demo_enabled, demo_flag, next_value, progress_percent, reached, RunMode,
    MAX_CHECKPOINTS, MAX_INTERVAL_SECS, MIN_INTERVAL_SECS,
};
