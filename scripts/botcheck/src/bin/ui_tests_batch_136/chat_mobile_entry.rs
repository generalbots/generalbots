//! Rust port of botui/ui/suite/tests/webtest-ui-chat-mobile.js.
//!
//! The JS entry file only loads the harness plus the four mobile test modules
//! and calls `h.finish()`. This port keeps that wiring contract; the actual
//! assertions live in chat_mobile_virtualize.rs, chat_mobile_scroll.rs and
//! chat_mobile_invariants.rs.

use super::support::{require_text, suite};

#[test]
fn chat_mobile_entry_loads_harness_and_four_test_modules_then_finishes() {
    let entry = suite("tests/webtest-ui-chat-mobile.js");
    for needle in [
        "var h = require(\"./webtest-ui-chat-mobile/00_harness\");",
        "require(\"./webtest-ui-chat-mobile/05_dom\");",
        "require(\"./webtest-ui-chat-mobile/10_virtualize\");",
        "require(\"./webtest-ui-chat-mobile/20_scroll\");",
        "require(\"./webtest-ui-chat-mobile/30_invariants\");",
        "h.finish();",
    ] {
        require_text(&entry, needle, "chat-mobile entry wiring");
    }
    for rel in [
        "tests/webtest-ui-chat-mobile/00_harness.js",
        "tests/webtest-ui-chat-mobile/05_dom.js",
        "tests/webtest-ui-chat-mobile/10_virtualize.js",
        "tests/webtest-ui-chat-mobile/20_scroll.js",
        "tests/webtest-ui-chat-mobile/30_invariants.js",
    ] {
        assert!(!suite(rel).is_empty(), "entry module exists: {rel}");
    }
}
