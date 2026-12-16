//! Rust ports for pending BotUI regressions (batch 90).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-apps/store.js
//!   - botui/ui/suite/tests/webtest-apps/timeclock.js
//!   - botui/ui/suite/tests/webtest-apps/timer.js
//!   - botui/ui/suite/tests/webtest-apps/translation.js
//!   - botui/ui/suite/tests/webtest-apps/weather.js
//!   - botui/ui/suite/tests/webtest-assistant-drive-attach.js
//!   - botui/ui/suite/tests/webtest-chat-connect-flow.js
//!   - botui/ui/suite/tests/webtest-chat-conv-paging.js

#[cfg(test)]
#[path = "ui_tests_batch_90/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_90/store.rs"]
mod store;

#[cfg(test)]
#[path = "ui_tests_batch_90/timeclock.rs"]
mod timeclock;

#[cfg(test)]
#[path = "ui_tests_batch_90/timer.rs"]
mod timer;

#[cfg(test)]
#[path = "ui_tests_batch_90/translation.rs"]
mod translation;

#[cfg(test)]
#[path = "ui_tests_batch_90/weather.rs"]
mod weather;

#[cfg(test)]
#[path = "ui_tests_batch_90/assistant_drive_attach.rs"]
mod assistant_drive_attach;

#[cfg(test)]
#[path = "ui_tests_batch_90/chat_connect_flow.rs"]
mod chat_connect_flow;

#[cfg(test)]
#[path = "ui_tests_batch_90/chat_conv_paging.rs"]
mod chat_conv_paging;

fn main() {
    println!(
        "ui-tests-batch-90 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-90"
    );
}
