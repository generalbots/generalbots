//! Converted feature test module (was `ui-tests-batch-99` / `src/bin/ui_tests_batch_99/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 99).
//!
//! Mapped JavaScript tests from `scripts/botcheck/pending.txt` lines 753-760:
//!   - botui/ui/suite/tests/webtest-docs-virtualize/30_remount_selection.js
//!   - botui/ui/suite/tests/webtest-docs-virtualize/31_edge_typing.js
//!   - botui/ui/suite/tests/webtest-drive-assistant-parity.js
//!   - botui/ui/suite/tests/webtest-gb7/00_harness.js
//!   - botui/ui/suite/tests/webtest-gb7/10_security.js
//!   - botui/ui/suite/tests/webtest-gb7/20_features.js
//!   - botui/ui/suite/tests/webtest-gb7/30_syntax.js
//!   - botui/ui/suite/tests/webtest-gb7/40_behaviour.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "docs_virtual_support.rs"]
pub mod docs_virtual_support;

#[cfg(test)]
#[path = "docs_virtualize_remount.rs"]
pub mod docs_virtualize_remount;

#[cfg(test)]
#[path = "docs_virtualize_edge_typing.rs"]
pub mod docs_virtualize_edge_typing;

#[cfg(test)]
#[path = "drive_assistant_parity.rs"]
pub mod drive_assistant_parity;

#[cfg(test)]
#[path = "gb7_harness.rs"]
pub mod gb7_harness;

#[cfg(test)]
#[path = "gb7_security.rs"]
pub mod gb7_security;

#[cfg(test)]
#[path = "gb7_features.rs"]
pub mod gb7_features;

#[cfg(test)]
#[path = "gb7_syntax.rs"]
pub mod gb7_syntax;

#[cfg(test)]
#[path = "gb7_behaviour.rs"]
pub mod gb7_behaviour;

#[cfg(test)]
#[path = "gb7_deeplink.rs"]
pub mod gb7_deeplink;

