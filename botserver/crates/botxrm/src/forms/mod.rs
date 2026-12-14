//! #3330 / #3331 — the XRM autopilot primitives.
//!
//! Deterministic pieces only: a browser-free form scan, required-fact gates,
//! vendor/page classification, a label→canonical map, learned form tricks, a
//! human handoff into the visible Browser app, the task queue, versioned
//! prompts and a dry-run hunt. No auto-submit and no Python sidecar.

pub mod api;
mod api_autopilot;
mod api_fill;
mod api_forms;
mod api_harvest;
mod api_hunt;
mod api_profile;
mod api_tasks;
mod api_tricks;
pub mod classify;
pub mod gates;
pub mod handoff;
pub mod harvest;
pub mod harvest_runs;
pub mod hunt;
pub mod map;
pub mod policy;
pub mod profile;
pub mod prompts;
pub mod scan;
pub mod tasks;
pub mod tricks;

#[cfg(test)]
mod tests;

pub use api::routes;
pub use handoff::{browser_link, HandoffInput, HandoffResult, XrmFormFillRun};
pub use harvest::{Harvest, HarvestedEmail};
pub use harvest_runs::XrmHarvestRun;
pub use map::{FieldMap, MappedField, TrickHint};
pub use policy::{SubmitDecision, SubmitMode, AUTO_SUBMIT};
pub use scan::{Field, FieldOption};
pub use tasks::XrmTask;
pub use tricks::{next_confidence, TrickInput, TrickRow};

/// Status values accepted by `xrm_form_fill_runs.status`.
pub const RUN_STATUSES: &[&str] = &["blocked", "ready", "handoff", "submitted", "failed"];

/// True when a run status is part of the documented set.
pub fn is_valid_run_status(value: &str) -> bool {
    RUN_STATUSES.contains(&value)
}
