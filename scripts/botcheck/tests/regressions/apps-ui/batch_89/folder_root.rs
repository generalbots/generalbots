//! Converted feature test module (was `ui-tests-batch-89` / `src/bin/ui_tests_batch_89/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 89).
//!
//! Mapped JavaScript tests (scripts/botcheck/pending.txt lines 673-680):
//!   - botui/ui/suite/tests/webtest-apps/00_harness.js
//!   - botui/ui/suite/tests/webtest-apps/calculator.js
//!   - botui/ui/suite/tests/webtest-apps/lists.js
//!   - botui/ui/suite/tests/webtest-apps/notepad.js
//!   - botui/ui/suite/tests/webtest-apps/notes.js
//!   - botui/ui/suite/tests/webtest-apps/photos.js
//!   - botui/ui/suite/tests/webtest-apps/recycle.js
//!   - botui/ui/suite/tests/webtest-apps/snapshot.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "calculator.rs"]
pub mod calculator;

#[cfg(test)]
#[path = "lists.rs"]
pub mod lists;

#[cfg(test)]
#[path = "notepad.rs"]
pub mod notepad;

#[cfg(test)]
#[path = "notepad_find.rs"]
pub mod notepad_find;

#[cfg(test)]
#[path = "notepad_rewrite.rs"]
pub mod notepad_rewrite;

#[cfg(test)]
#[path = "notes.rs"]
pub mod notes;

#[cfg(test)]
#[path = "photos.rs"]
pub mod photos;

#[cfg(test)]
#[path = "recycle.rs"]
pub mod recycle;

#[cfg(test)]
#[path = "snapshot.rs"]
pub mod snapshot;

