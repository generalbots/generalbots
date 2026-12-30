//! Converted feature test module (was `ui-tests-batch-31` / `src/bin/ui_tests_batch_31/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of the offline UI tests assigned in `scripts/botcheck/pending.txt`
//! lines 241-248:
//!
//!   * botui/ui/suite/tests/issue_3532_offline.js
//!   * botui/ui/suite/tests/issue_3533_offline.js
//!   * botui/ui/suite/tests/issue_3534_offline.js
//!   * botui/ui/suite/tests/issue_3535_offline.js
//!   * botui/ui/suite/tests/issue_3536_offline.js
//!   * botui/ui/suite/tests/issue_3537_offline.js
//!   * botui/ui/suite/tests/issue_3539_offline.js
//!   * botui/ui/suite/tests/issue_3541_offline.js
//!
//! The shipped JavaScript modules are not executed in a JS engine here: every
//! file/contract assertion is read directly with `std::fs`, and each VM/DOM
//! scenario is reproduced by a small Rust model of the module under test.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;
#[cfg(test)]
#[path = "compare_view_starts_without_stale_pinned_zone_or.rs"]
pub mod compare_view_starts_without_stale_pinned_zone_or;
#[cfg(test)]
#[path = "widgets_host_route_resolves_to_clock.rs"]
pub mod widgets_host_route_resolves_to_clock;
#[cfg(test)]
#[path = "employee_selector_lists_placeholder_and_every.rs"]
pub mod employee_selector_lists_placeholder_and_every;
#[cfg(test)]
#[path = "services_are_reported_honestly.rs"]
pub mod services_are_reported_honestly;
#[cfg(test)]
#[path = "learn_enrollment.rs"]
pub mod learn_enrollment;
#[cfg(test)]
#[path = "meeting_fragment_and_hosts_keep_inline_contract.rs"]
pub mod meeting_fragment_and_hosts_keep_inline_contract;
#[cfg(test)]
#[path = "history_keeps_raw_value_and_round_trips_local.rs"]
pub mod history_keeps_raw_value_and_round_trips_local;
#[cfg(test)]
#[path = "registry_declares_launch_contract_and_blocker_order.rs"]
pub mod registry_declares_launch_contract_and_blocker_order;

