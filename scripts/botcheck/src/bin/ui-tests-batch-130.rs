//! Rust ports for pending BotUI regressions (batch 130).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-slides-masters/00_harness.js
//!   - botui/ui/suite/tests/webtest-slides-masters/10_masters.js
//!   - botui/ui/suite/tests/webtest-slides-om.js
//!   - botui/ui/suite/tests/webtest-slides-om/00_harness.js
//!   - botui/ui/suite/tests/webtest-slides-om/10_om.js
//!   - botui/ui/suite/tests/webtest-slides-om/11_om_ui.js
//!   - botui/ui/suite/tests/webtest-slides-outline.js
//!   - botui/ui/suite/tests/webtest-slides-outline/00_dom.js

#[cfg(test)]
#[path = "ui_tests_batch_130/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_130/masters_harness.rs"]
mod masters_harness;

#[cfg(test)]
#[path = "ui_tests_batch_130/masters_model.rs"]
mod masters_model;

#[cfg(test)]
#[path = "ui_tests_batch_130/masters_model_ops.rs"]
mod masters_model_ops;

#[cfg(test)]
#[path = "ui_tests_batch_130/masters.rs"]
mod masters;

#[cfg(test)]
#[path = "ui_tests_batch_130/masters_extra.rs"]
mod masters_extra;

#[cfg(test)]
#[path = "ui_tests_batch_130/om_entry.rs"]
mod om_entry;

#[cfg(test)]
#[path = "ui_tests_batch_130/om_harness.rs"]
mod om_harness;

#[cfg(test)]
#[path = "ui_tests_batch_130/om_model.rs"]
mod om_model;

#[cfg(test)]
#[path = "ui_tests_batch_130/om_state.rs"]
mod om_state;

#[cfg(test)]
#[path = "ui_tests_batch_130/om_ops_model.rs"]
mod om_ops_model;

#[cfg(test)]
#[path = "ui_tests_batch_130/om_ops_arrange.rs"]
mod om_ops_arrange;

#[cfg(test)]
#[path = "ui_tests_batch_130/om_media_model.rs"]
mod om_media_model;

#[cfg(test)]
#[path = "ui_tests_batch_130/om_core.rs"]
mod om_core;

#[cfg(test)]
#[path = "ui_tests_batch_130/om_core_extra.rs"]
mod om_core_extra;

#[cfg(test)]
#[path = "ui_tests_batch_130/om_ui.rs"]
mod om_ui;

#[cfg(test)]
#[path = "ui_tests_batch_130/outline_entry.rs"]
mod outline_entry;

#[cfg(test)]
#[path = "ui_tests_batch_130/outline_dom.rs"]
mod outline_dom;

fn main() {
    println!(
        "ui-tests-batch-130 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-130"
    );
}
