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
#[path = "ui_tests_batch_126/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_126/analytics_state_model.rs"]
mod analytics_state_model;

#[cfg(test)]
#[path = "ui_tests_batch_126/analytics_compute_model.rs"]
mod analytics_compute_model;

#[cfg(test)]
#[path = "ui_tests_batch_126/analytics_qa_model.rs"]
mod analytics_qa_model;

#[cfg(test)]
#[path = "ui_tests_batch_126/analytics_polls_model.rs"]
mod analytics_polls_model;

#[cfg(test)]
#[path = "ui_tests_batch_126/anim_state_model.rs"]
mod anim_state_model;

#[cfg(test)]
#[path = "ui_tests_batch_126/anim_serde_model.rs"]
mod anim_serde_model;

#[cfg(test)]
#[path = "ui_tests_batch_126/anim_dom_model.rs"]
mod anim_dom_model;

#[cfg(test)]
#[path = "ui_tests_batch_126/anim_engine_primitives.rs"]
mod anim_engine_primitives;

#[cfg(test)]
#[path = "ui_tests_batch_126/anim_engine_model.rs"]
mod anim_engine_model;

#[cfg(test)]
#[path = "ui_tests_batch_126/anim_motion_model.rs"]
mod anim_motion_model;

#[cfg(test)]
#[path = "ui_tests_batch_126/shell_overlays.rs"]
mod shell_overlays;

#[cfg(test)]
#[path = "ui_tests_batch_126/slides_analytics_entry.rs"]
mod slides_analytics_entry;

#[cfg(test)]
#[path = "ui_tests_batch_126/slides_analytics_harness.rs"]
mod slides_analytics_harness;

#[cfg(test)]
#[path = "ui_tests_batch_126/slides_analytics_test_support.rs"]
mod slides_analytics_test_support;

#[cfg(test)]
#[path = "ui_tests_batch_126/slides_analytics_runtime.rs"]
mod slides_analytics_runtime;

#[cfg(test)]
#[path = "ui_tests_batch_126/slides_analytics_runtime_more.rs"]
mod slides_analytics_runtime_more;

#[cfg(test)]
#[path = "ui_tests_batch_126/slides_anim_entry.rs"]
mod slides_anim_entry;

#[cfg(test)]
#[path = "ui_tests_batch_126/slides_anim_harness.rs"]
mod slides_anim_harness;

#[cfg(test)]
#[path = "ui_tests_batch_126/slides_anim_runtime.rs"]
mod slides_anim_runtime;

#[cfg(test)]
#[path = "ui_tests_batch_126/slides_anim_more.rs"]
mod slides_anim_more;

fn main() {
    println!(
        "ui-tests-batch-126 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-126"
    );
}
