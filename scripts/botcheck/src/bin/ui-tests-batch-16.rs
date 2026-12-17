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
#[path = "ui_tests_batch_16/common.rs"]
mod common;
#[cfg(test)]
#[path = "ui_tests_batch_16/calendar.rs"]
mod calendar;
#[cfg(test)]
#[path = "ui_tests_batch_16/mini_dom.rs"]
mod mini_dom;
#[cfg(test)]
#[path = "ui_tests_batch_16/goal_picker_model.rs"]
mod goal_picker_model;
#[cfg(test)]
#[path = "ui_tests_batch_16/goal_picker_component.rs"]
mod goal_picker_component;
#[cfg(test)]
#[path = "ui_tests_batch_16/goal_picker_tests.rs"]
mod goal_picker_tests;
#[cfg(test)]
#[path = "ui_tests_batch_16/autopilot_state.rs"]
mod autopilot_state;
#[cfg(test)]
#[path = "ui_tests_batch_16/autopilot_app.rs"]
mod autopilot_app;
#[cfg(test)]
#[path = "ui_tests_batch_16/autopilot_render.rs"]
mod autopilot_render;
#[cfg(test)]
#[path = "ui_tests_batch_16/autopilot_runtime.rs"]
mod autopilot_runtime;
#[cfg(test)]
#[path = "ui_tests_batch_16/autopilot_tests.rs"]
mod autopilot_tests;
#[cfg(test)]
#[path = "ui_tests_batch_16/autopilot_legend_tests.rs"]
mod autopilot_legend_tests;
#[cfg(test)]
#[path = "ui_tests_batch_16/deep_link.rs"]
mod deep_link;
#[cfg(test)]
#[path = "ui_tests_batch_16/issue_4269.rs"]
mod issue_4269;
#[cfg(test)]
#[path = "ui_tests_batch_16/automation_states.rs"]
mod automation_states;
#[cfg(test)]
#[path = "ui_tests_batch_16/hierarchy.rs"]
mod hierarchy;
#[cfg(test)]
#[path = "ui_tests_batch_16/hierarchy_model.rs"]
mod hierarchy_model;
#[cfg(test)]
#[path = "ui_tests_batch_16/hierarchy_tests.rs"]
mod hierarchy_tests;

fn main() {}
