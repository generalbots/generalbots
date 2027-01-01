//! Offline Rust botcheck regression for issue #4468.
//!
//! Runs the shipped Vibe run modules in QuickJS with a minimal DOM and checks
//! project-scoped overlay/status/run reconciliation plus static overlay/toolbar
//! guarantees. No JavaScript test file or Node runtime is used.

#[cfg(test)]
#[path = "products_services_4468/dom_harness.rs"]
mod dom_harness;

#[cfg(test)]
#[path = "products_services_4468/scenarios.rs"]
mod scenarios;

#[cfg(test)]
#[path = "products_services_4468/vibe_run_overlay_status_and_project_switches.rs"]
mod vibe_run_overlay_status_and_project_switches;

