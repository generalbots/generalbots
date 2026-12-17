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
#[path = "ui_tests_batch_127/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_127/chart_entry.rs"]
mod chart_entry;

#[cfg(test)]
#[path = "ui_tests_batch_127/chart_harness.rs"]
mod chart_harness;

#[cfg(test)]
#[path = "ui_tests_batch_127/chart_state.rs"]
mod chart_state;

#[cfg(test)]
#[path = "ui_tests_batch_127/chart_style.rs"]
mod chart_style;

#[cfg(test)]
#[path = "ui_tests_batch_127/chart_link.rs"]
mod chart_link;

#[cfg(test)]
#[path = "ui_tests_batch_127/delivery_entry.rs"]
mod delivery_entry;

#[cfg(test)]
#[path = "ui_tests_batch_127/delivery_harness.rs"]
mod delivery_harness;

#[cfg(test)]
#[path = "ui_tests_batch_127/delivery_core.rs"]
mod delivery_core;

#[cfg(test)]
#[path = "ui_tests_batch_127/delivery_shows_sections.rs"]
mod delivery_shows_sections;

#[cfg(test)]
#[path = "ui_tests_batch_127/delivery_console_rehearsal.rs"]
mod delivery_console_rehearsal;

#[cfg(test)]
#[path = "ui_tests_batch_127/diagram_entry.rs"]
mod diagram_entry;

#[cfg(test)]
#[path = "ui_tests_batch_127/diagram_harness.rs"]
mod diagram_harness;

#[cfg(test)]
#[path = "ui_tests_batch_127/chart_state_model.rs"]
mod chart_state_model;

#[cfg(test)]
#[path = "ui_tests_batch_127/chart_link_model.rs"]
mod chart_link_model;

#[cfg(test)]
#[path = "ui_tests_batch_127/delivery_core_model.rs"]
mod delivery_core_model;

#[cfg(test)]
#[path = "ui_tests_batch_127/delivery_shows_model.rs"]
mod delivery_shows_model;

#[cfg(test)]
#[path = "ui_tests_batch_127/delivery_console_model.rs"]
mod delivery_console_model;

fn main() {
    println!(
        "ui-tests-batch-127 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-127"
    );
}
