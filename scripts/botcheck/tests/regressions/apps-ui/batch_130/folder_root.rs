//! Converted feature test module (was `ui-tests-batch-130` / `src/bin/ui_tests_batch_130/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "masters_harness.rs"]
pub mod masters_harness;

#[cfg(test)]
#[path = "masters_model.rs"]
pub mod masters_model;

#[cfg(test)]
#[path = "masters_model_ops.rs"]
pub mod masters_model_ops;

#[cfg(test)]
#[path = "masters.rs"]
pub mod masters;

#[cfg(test)]
#[path = "masters_extra.rs"]
pub mod masters_extra;

#[cfg(test)]
#[path = "om_entry.rs"]
pub mod om_entry;

#[cfg(test)]
#[path = "om_harness.rs"]
pub mod om_harness;

#[cfg(test)]
#[path = "om_model.rs"]
pub mod om_model;

#[cfg(test)]
#[path = "om_state.rs"]
pub mod om_state;

#[cfg(test)]
#[path = "om_ops_model.rs"]
pub mod om_ops_model;

#[cfg(test)]
#[path = "om_ops_arrange.rs"]
pub mod om_ops_arrange;

#[cfg(test)]
#[path = "om_media_model.rs"]
pub mod om_media_model;

#[cfg(test)]
#[path = "om_core.rs"]
pub mod om_core;

#[cfg(test)]
#[path = "om_core_extra.rs"]
pub mod om_core_extra;

#[cfg(test)]
#[path = "om_ui.rs"]
pub mod om_ui;

#[cfg(test)]
#[path = "outline_entry.rs"]
pub mod outline_entry;

#[cfg(test)]
#[path = "outline_dom.rs"]
pub mod outline_dom;

