//! Converted feature test module (was `ui-tests-batch-116` / `src/bin/ui_tests_batch_116/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 116).
//!
//! Mapped JavaScript tests from `scripts/botcheck/pending.txt` lines 889-896:
//!   - botui/ui/suite/tests/webtest-os-app-requires.js
//!   - botui/ui/suite/tests/webtest-os-data-protection-ui.js
//!   - botui/ui/suite/tests/webtest-route-contract.js
//!   - botui/ui/suite/tests/webtest-route-contract/00_harness.js
//!   - botui/ui/suite/tests/webtest-route-contract/10_observe_surface.js
//!   - botui/ui/suite/tests/webtest-route-contract/11_observe_stubs.js
//!   - botui/ui/suite/tests/webtest-route-contract/12_observe_contract.js
//!   - botui/ui/suite/tests/webtest-route-contract/20_criteria.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "os_app_requires.rs"]
pub mod os_app_requires;

#[cfg(test)]
#[path = "os_data_protection_ui.rs"]
pub mod os_data_protection_ui;

#[cfg(test)]
#[path = "route_contract.rs"]
pub mod route_contract;

#[cfg(test)]
#[path = "route_harness.rs"]
pub mod route_harness;

#[cfg(test)]
#[path = "route_parser.rs"]
pub mod route_parser;

#[cfg(test)]
#[path = "observe_surface.rs"]
pub mod observe_surface;

#[cfg(test)]
#[path = "observe_stubs.rs"]
pub mod observe_stubs;

#[cfg(test)]
#[path = "observe_contract.rs"]
pub mod observe_contract;

#[cfg(test)]
#[path = "criteria.rs"]
pub mod criteria;

