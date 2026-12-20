//! Port of `botui/ui/suite/tests/webtest-gb7/10_security.js`.

use super::support::{
    forbid_text, harness_read, read, require_text, suite,
};

#[test]
fn sec_01_xss_fix_sanitize_html_exists_in_modals() {
    let src = suite("drive/modules/08_modals.js");
    require_text(&src, "function sanitizeHtml(html)", "sanitizeHtml not found");
    assert!(
        src.contains(r"on\w+") || src.contains(r"on\\w"),
        "on* handler removal not found"
    );
    require_text(&src, "javascript:", "javascript: URL removal not found");
}

#[test]
fn sec_02_marked_parse_output_is_sanitized() {
    let src = suite("drive/modules/08_preview_render.js");
    require_text(
        &src,
        "sanitizeHtml(marked.parse(",
        "marked.parse not wrapped in sanitizeHtml",
    );
    forbid_text(
        &src,
        "previewEl.innerHTML = marked.parse(t.substring",
        "unsanitized innerHTML still present",
    );
}

#[test]
fn sec_03_iframe_sandbox_removes_allow_same_origin() {
    let src = suite("chat/modules/60_computer_use.js");
    forbid_text(&src, "allow-same-origin", "allow-same-origin still present");
    require_text(
        &src,
        "allow-scripts allow-forms",
        "expected sandbox value not found",
    );
}

#[test]
fn sec_04_citation_url_scheme_validation() {
    let src = suite("chat/modules/30_citations.js");
    assert!(
        src.contains(r"https?:\/\/") || src.contains("https?:"),
        "URL scheme check not found"
    );
    // Gap note: citations now delegate tab opening to GBOpen.external instead
    // of carrying their own noreferrer attribute; the opener owns it.
    require_text(&src, "window.GBOpen.external(", "central external opener not used");
    let opener = suite("js/gb-open.js");
    require_text(opener.as_str(), "noopener,noreferrer", "opener noreferrer fallback");
}

#[test]
fn sec_05_backup_import_key_sanitization() {
    let src = suite("js/data-export.js");
    assert!(
        src.contains("indexOf(ALLOWED_PREFIX)") || src.contains("indexOf(\"gb_\")"),
        "key prefix check not found"
    );
}

#[test]
fn sec_06_gb_ws_frame_single_dispatch() {
    let src = harness_read("chat/chat-websocket.js");
    forbid_text(&src, "gb-ws-frame", "gb-ws-frame dispatch still in chat-websocket.js");
    let tabs = suite("chat/modules/20_tabs.js");
    require_text(&tabs, "gb-ws-frame", "gb-ws-frame dispatch missing from 20_tabs.js");
}

#[test]
fn sec_07_drive_path_traversal_rejects_dot_segments() {
    let src = read(
        "botserver/crates/botdrive/src/drive_handlers/cached_quota.rs",
    );
    require_text(&src, "\"..\"", ".. rejection not found in normalize_path");
    require_text(&src, "\".\"", ". rejection not found in normalize_path");
}

#[test]
fn func_01_sandbox_pending_wired_in_computer_use() {
    let src = suite("chat/modules/60_computer_use.js");
    require_text(&src, "GBSandbox.addPending", "addPending not called in computer_use");
    require_text(
        &src,
        "GBSandbox.removePending",
        "removePending not called in computer_use",
    );
}

#[test]
fn func_02_sandbox_pending_wired_in_terminal_use() {
    let src = suite("chat/modules/61_terminal_use.js");
    require_text(&src, "GBSandbox.addPending", "addPending not called in terminal_use");
    require_text(
        &src,
        "GBSandbox.removePending",
        "removePending not called in terminal_use",
    );
}

#[test]
fn func_03_privacy_toggle_controls_drive_context_and_memory() {
    let src = harness_read("chat/chat-send.js");
    require_text(&src, "GBPrivacy", "GBPrivacy not referenced in chat-send");
    require_text(&src, "save_memory", "save_memory check not found");
}

#[test]
fn func_04_anonymous_sessions_skip_memory_and_drive_context() {
    let src = harness_read("chat/chat-send.js");
    require_text(&src, "isAnonymous", "isAnonymous check not found");
    require_text(&src, "!isAnonymous", "isAnonymous gating not applied");
}

#[test]
fn func_05_no_security_wired_to_auth_middleware() {
    let src = read("botserver/src/main_module/routes/security_setup.rs");
    require_text(&src, "no_security", "no_security not referenced in security_setup");
    require_text(
        &src,
        "require_auth = false",
        "require_auth not set to false for no_security",
    );
}
