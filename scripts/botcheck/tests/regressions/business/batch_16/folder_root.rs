//! Converted feature test module (was `ui-tests-batch-16` / `src/bin/ui_tests_batch_16/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust port of pending UI test batch 16 (lines 121-128 of
//! scripts/botcheck/pending.txt):
//!
//! * botui/ui/suite/calendar/tests/month_navigation_test.js
//! * botui/ui/suite/goals/tests/3218_goal_picker_test.js
//! * botui/ui/suite/goals/tests/3227_autopilot_harness.js
//! * botui/ui/suite/goals/tests/3227_autopilot_legend_test.js
//! * botui/ui/suite/goals/tests/3227_autopilot_test.js
//! * botui/ui/suite/goals/tests/3228_automation_fallback_test.js
//! * botui/ui/suite/goals/tests/3228_automation_states_test.js
//! * botui/ui/suite/goals/tests/3251_hierarchy_harness.js

#[cfg(test)]
#[path = "common.rs"]
pub mod common;
#[cfg(test)]
#[path = "calendar.rs"]
pub mod calendar;
#[cfg(test)]
#[path = "mini_dom.rs"]
pub mod mini_dom;
#[cfg(test)]
#[path = "goal_picker_model.rs"]
pub mod goal_picker_model;
#[cfg(test)]
#[path = "goal_picker_component.rs"]
pub mod goal_picker_component;
#[cfg(test)]
#[path = "goal_picker_tests.rs"]
pub mod goal_picker_tests;
#[cfg(test)]
#[path = "autopilot_state.rs"]
pub mod autopilot_state;
#[cfg(test)]
#[path = "autopilot_app.rs"]
pub mod autopilot_app;
#[cfg(test)]
#[path = "autopilot_render.rs"]
pub mod autopilot_render;
#[cfg(test)]
#[path = "autopilot_runtime.rs"]
pub mod autopilot_runtime;
#[cfg(test)]
#[path = "autopilot_tests.rs"]
pub mod autopilot_tests;
#[cfg(test)]
#[path = "autopilot_legend_tests.rs"]
pub mod autopilot_legend_tests;
#[cfg(test)]
#[path = "deep_link.rs"]
pub mod deep_link;
#[cfg(test)]
#[path = "project_link_is_consumed_once_and_late_a_cannot.rs"]
pub mod project_link_is_consumed_once_and_late_a_cannot;
#[cfg(test)]
#[path = "automation_states.rs"]
pub mod automation_states;
#[cfg(test)]
#[path = "hierarchy.rs"]
pub mod hierarchy;
#[cfg(test)]
#[path = "hierarchy_model.rs"]
pub mod hierarchy_model;
#[cfg(test)]
#[path = "hierarchy_tests.rs"]
pub mod hierarchy_tests;

