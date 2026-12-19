//! Converted feature test module (was `ui-tests-batch-110` / `src/bin/ui_tests_batch_110/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "drive_cloud_surface_gate.rs"]
pub mod drive_cloud_surface_gate;

#[cfg(test)]
#[path = "boot_reflow_scope.rs"]
pub mod boot_reflow_scope;

#[cfg(test)]
#[path = "chat_boot_incremental.rs"]
pub mod chat_boot_incremental;

#[cfg(test)]
#[path = "boot_idle_chunks.rs"]
pub mod boot_idle_chunks;

#[cfg(test)]
#[path = "settings_partials_route.rs"]
pub mod settings_partials_route;

#[cfg(test)]
#[path = "boot_theme_reflow.rs"]
pub mod boot_theme_reflow;

#[cfg(test)]
#[path = "settings_showtoast_boot.rs"]
pub mod settings_showtoast_boot;

#[cfg(test)]
#[path = "deeplink_auth_gate.rs"]
pub mod deeplink_auth_gate;

