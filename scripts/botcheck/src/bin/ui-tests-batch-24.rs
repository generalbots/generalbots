//! Rust port of the offline UI regression batch 24 (pending lines 185-192):
//! issue_3374, issue_3376, issue_3377, issue_3378, issue_3382, issue_3383,
//! issue_3385 and issue_3420.
//!
//! These tests use only std, regex and serde_json. They read the committed
//! sources and reimplement the small DOM/VM/file behaviours in Rust rather
//! than spawning node or python.

#[cfg(test)]
#[path = "ui_tests_batch_24/common.rs"]
mod common;

#[cfg(test)]
#[path = "ui_tests_batch_24/issue_3374_sim.rs"]
mod issue_3374_sim;

#[cfg(test)]
#[path = "ui_tests_batch_24/issue_3374.rs"]
mod issue_3374;

#[cfg(test)]
#[path = "ui_tests_batch_24/issue_3376.rs"]
mod issue_3376;

#[cfg(test)]
#[path = "ui_tests_batch_24/issue_3377.rs"]
mod issue_3377;

#[cfg(test)]
#[path = "ui_tests_batch_24/issue_3378.rs"]
mod issue_3378;

#[cfg(test)]
#[path = "ui_tests_batch_24/issue_3382_sim.rs"]
mod issue_3382_sim;

#[cfg(test)]
#[path = "ui_tests_batch_24/issue_3382.rs"]
mod issue_3382;

#[cfg(test)]
#[path = "ui_tests_batch_24/issue_3383b.rs"]
mod issue_3383b;

#[cfg(test)]
#[path = "ui_tests_batch_24/issue_3383.rs"]
mod issue_3383;

#[cfg(test)]
#[path = "ui_tests_batch_24/issue_3385.rs"]
mod issue_3385;

#[cfg(test)]
#[path = "ui_tests_batch_24/issue_3420.rs"]
mod issue_3420;

fn main() {}
