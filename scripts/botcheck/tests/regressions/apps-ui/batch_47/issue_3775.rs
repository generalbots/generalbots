//! Port of `botui/ui/suite/tests/issue_3775_pilot_gate_offline.js` (#3775).
//!
//! The JavaScript test shells out to `python3 scripts/pilot_cohort.py`. This
//! port parses the same flat decision record and reimplements the pure
//! validation, admission/gate decision and rollback-plan checks in Rust.

#[cfg(test)]
#[path = "issue_3775/tests.rs"]
mod tests;
