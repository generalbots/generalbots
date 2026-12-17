//! Rust ports for pending BotUI regressions (batch 110).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-office-fidelity/73_drive_cloud_surface_gate.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/74_boot_reflow_scope.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/75_chat_boot_incremental.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/76_boot_idle_chunks.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/77_settings_partials_route.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/78_boot_theme_reflow.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/79_settings_showtoast_boot.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/80_deeplink_auth_gate.js

#[cfg(test)]
#[path = "ui_tests_batch_110/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_110/drive_cloud_surface_gate.rs"]
mod drive_cloud_surface_gate;

#[cfg(test)]
#[path = "ui_tests_batch_110/boot_reflow_scope.rs"]
mod boot_reflow_scope;

#[cfg(test)]
#[path = "ui_tests_batch_110/chat_boot_incremental.rs"]
mod chat_boot_incremental;

#[cfg(test)]
#[path = "ui_tests_batch_110/boot_idle_chunks.rs"]
mod boot_idle_chunks;

#[cfg(test)]
#[path = "ui_tests_batch_110/settings_partials_route.rs"]
mod settings_partials_route;

#[cfg(test)]
#[path = "ui_tests_batch_110/boot_theme_reflow.rs"]
mod boot_theme_reflow;

#[cfg(test)]
#[path = "ui_tests_batch_110/settings_showtoast_boot.rs"]
mod settings_showtoast_boot;

#[cfg(test)]
#[path = "ui_tests_batch_110/deeplink_auth_gate.rs"]
mod deeplink_auth_gate;

fn main() {
    println!(
        "ui-tests-batch-110 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-110"
    );
}
