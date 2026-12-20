//! Converted feature test module (was `ui-tests-batch-126` / `src/bin/ui_tests_batch_126/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 126).
//!
//! Mapped JavaScript tests (scripts/botcheck/pending.txt lines 969-976):
//!   - botui/ui/suite/tests/webtest-shell-overlays.js
//!   - botui/ui/suite/tests/webtest-slides-analytics.js
//!   - botui/ui/suite/tests/webtest-slides-analytics/00_harness.js
//!   - botui/ui/suite/tests/webtest-slides-analytics/10_analytics.js
//!   - botui/ui/suite/tests/webtest-slides-anim.js
//!   - botui/ui/suite/tests/webtest-slides-anim/00_harness.js
//!   - botui/ui/suite/tests/webtest-slides-anim/10_anim.js
//!   - botui/ui/suite/tests/webtest-slides-anim/11_anim_more.js
//!
//! The JavaScript suites parse CSS/source text and execute the shipped
//! modules inside a Node `vm` sandbox. This port uses std/regex/serde_json
//! only: source/static contracts are asserted against the shipped files and
//! runtime assertions are mirrored by pure-Rust state/engine models. No Node
//! or Python process is spawned.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "analytics_state_model.rs"]
pub mod analytics_state_model;

#[cfg(test)]
#[path = "analytics_compute_model.rs"]
pub mod analytics_compute_model;

#[cfg(test)]
#[path = "analytics_qa_model.rs"]
pub mod analytics_qa_model;

#[cfg(test)]
#[path = "analytics_polls_model.rs"]
pub mod analytics_polls_model;

#[cfg(test)]
#[path = "anim_state_model.rs"]
pub mod anim_state_model;

#[cfg(test)]
#[path = "anim_serde_model.rs"]
pub mod anim_serde_model;

#[cfg(test)]
#[path = "anim_dom_model.rs"]
pub mod anim_dom_model;

#[cfg(test)]
#[path = "anim_engine_primitives.rs"]
pub mod anim_engine_primitives;

#[cfg(test)]
#[path = "anim_engine_model.rs"]
pub mod anim_engine_model;

#[cfg(test)]
#[path = "anim_motion_model.rs"]
pub mod anim_motion_model;

#[cfg(test)]
#[path = "shell_overlays.rs"]
pub mod shell_overlays;

#[cfg(test)]
#[path = "slides_analytics_test_support.rs"]
pub mod slides_analytics_test_support;

#[cfg(test)]
#[path = "slides_analytics_runtime.rs"]
pub mod slides_analytics_runtime;

#[cfg(test)]
#[path = "slides_analytics_runtime_more.rs"]
pub mod slides_analytics_runtime_more;

#[cfg(test)]
#[path = "slides_anim_runtime.rs"]
pub mod slides_anim_runtime;

#[cfg(test)]
#[path = "slides_anim_more.rs"]
pub mod slides_anim_more;

