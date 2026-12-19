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
#[path = "ui_tests_batch_116/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_116/os_app_requires.rs"]
mod os_app_requires;

#[cfg(test)]
#[path = "ui_tests_batch_116/os_data_protection_ui.rs"]
mod os_data_protection_ui;

#[cfg(test)]
#[path = "ui_tests_batch_116/route_contract.rs"]
mod route_contract;

#[cfg(test)]
#[path = "ui_tests_batch_116/route_harness.rs"]
mod route_harness;

#[cfg(test)]
#[path = "ui_tests_batch_116/route_parser.rs"]
mod route_parser;

#[cfg(test)]
#[path = "ui_tests_batch_116/observe_surface.rs"]
mod observe_surface;

#[cfg(test)]
#[path = "ui_tests_batch_116/observe_stubs.rs"]
mod observe_stubs;

#[cfg(test)]
#[path = "ui_tests_batch_116/observe_contract.rs"]
mod observe_contract;

#[cfg(test)]
#[path = "ui_tests_batch_116/criteria.rs"]
mod criteria;

fn main() {
    println!(
        "ui-tests-batch-116 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-116"
    );
}
