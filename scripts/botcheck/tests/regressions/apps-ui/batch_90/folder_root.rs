//! Converted feature test module (was `ui-tests-batch-90` / `src/bin/ui_tests_batch_90/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "store.rs"]
pub mod store;

#[cfg(test)]
#[path = "timeclock.rs"]
pub mod timeclock;

#[cfg(test)]
#[path = "timer.rs"]
pub mod timer;

#[cfg(test)]
#[path = "translation.rs"]
pub mod translation;

#[cfg(test)]
#[path = "weather.rs"]
pub mod weather;

#[cfg(test)]
#[path = "assistant_drive_attach.rs"]
pub mod assistant_drive_attach;

#[cfg(test)]
#[path = "chat_connect_flow.rs"]
pub mod chat_connect_flow;

#[cfg(test)]
#[path = "chat_conv_paging.rs"]
pub mod chat_conv_paging;

