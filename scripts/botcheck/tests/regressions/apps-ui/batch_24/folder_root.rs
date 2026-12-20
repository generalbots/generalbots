//! Converted feature test module (was `ui-tests-batch-24` / `src/bin/ui_tests_batch_24/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of the offline UI regression batch 24 (pending lines 185-192):
//! issue_3374, issue_3376, issue_3377, issue_3378, issue_3382, issue_3383,
//! issue_3385 and issue_3420.
//!
//! These tests use only std, regex and serde_json. They read the committed
//! sources and reimplement the small DOM/VM/file behaviours in Rust rather
//! than spawning node or python.

#[cfg(test)]
#[path = "common.rs"]
pub mod common;

#[cfg(test)]
#[path = "issue_3374_sim.rs"]
pub mod issue_3374_sim;

#[cfg(test)]
#[path = "issue_3374.rs"]
pub mod issue_3374;

#[cfg(test)]
#[path = "issue_3376.rs"]
pub mod issue_3376;

#[cfg(test)]
#[path = "issue_3377.rs"]
pub mod issue_3377;

#[cfg(test)]
#[path = "issue_3378.rs"]
pub mod issue_3378;

#[cfg(test)]
#[path = "issue_3382_sim.rs"]
pub mod issue_3382_sim;

#[cfg(test)]
#[path = "issue_3382.rs"]
pub mod issue_3382;

#[cfg(test)]
#[path = "issue_3383b.rs"]
pub mod issue_3383b;

#[cfg(test)]
#[path = "issue_3383.rs"]
pub mod issue_3383;

#[cfg(test)]
#[path = "issue_3385.rs"]
pub mod issue_3385;

#[cfg(test)]
#[path = "issue_3420.rs"]
pub mod issue_3420;

