//! Converted feature test module (was `ui-tests-batch-127` / `src/bin/ui_tests_batch_127/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 127).
//!
//! Mapped JavaScript tests (scripts/botcheck/pending.txt lines 977-984):
//!   - botui/ui/suite/tests/webtest-slides-chart.js
//!   - botui/ui/suite/tests/webtest-slides-chart/00_harness.js
//!   - botui/ui/suite/tests/webtest-slides-chart/10_chart.js
//!   - botui/ui/suite/tests/webtest-slides-delivery.js
//!   - botui/ui/suite/tests/webtest-slides-delivery/00_harness.js
//!   - botui/ui/suite/tests/webtest-slides-delivery/10_delivery.js
//!   - botui/ui/suite/tests/webtest-slides-diagram.js
//!   - botui/ui/suite/tests/webtest-slides-diagram/00_harness.js
//!
//! These ports use std/regex/serde_json only. The original files execute the
//! shipped JS modules inside a Node `vm` sandbox and spawn no servers; this
//! port must not spawn Node/Python or execute a JS VM, so runtime assertions
//! are pinned to shipped source contracts and mirrored by pure-Rust fixture
//! models where practical. Runtime VM execution remains a reported gap.
//! `webtest-slides-diagram/10_diagram.js` is pending.txt line 985 (next batch).

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "chart_harness.rs"]
pub mod chart_harness;

#[cfg(test)]
#[path = "chart_state.rs"]
pub mod chart_state;

#[cfg(test)]
#[path = "chart_style.rs"]
pub mod chart_style;

#[cfg(test)]
#[path = "chart_link.rs"]
pub mod chart_link;

#[cfg(test)]
#[path = "delivery_harness.rs"]
pub mod delivery_harness;

#[cfg(test)]
#[path = "delivery_core.rs"]
pub mod delivery_core;

#[cfg(test)]
#[path = "delivery_shows_sections.rs"]
pub mod delivery_shows_sections;

#[cfg(test)]
#[path = "delivery_console_rehearsal.rs"]
pub mod delivery_console_rehearsal;

#[cfg(test)]
#[path = "diagram_entry.rs"]
pub mod diagram_entry;

#[cfg(test)]
#[path = "diagram_harness.rs"]
pub mod diagram_harness;

#[cfg(test)]
#[path = "chart_state_model.rs"]
pub mod chart_state_model;

#[cfg(test)]
#[path = "chart_link_model.rs"]
pub mod chart_link_model;

#[cfg(test)]
#[path = "delivery_core_model.rs"]
pub mod delivery_core_model;

#[cfg(test)]
#[path = "delivery_shows_model.rs"]
pub mod delivery_shows_model;

#[cfg(test)]
#[path = "delivery_console_model.rs"]
pub mod delivery_console_model;

