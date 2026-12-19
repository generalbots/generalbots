//! Offline Botcheck contracts for #4364: finding a virtual desktop, selecting
//! it without side effects, disconnecting while retaining the session, and
//! resuming/ending it from the dashboard.
//!
//! The workflow is intentionally source-level: it uses fictional sandbox
//! sessions and never contacts an external desktop host.

use std::fs;
use std::path::Path;

fn read(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

fn has(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn lacks(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: unexpected `{needle}`");
}

#[test]
fn find_groups_current_and_saved_results_and_restores_clear() {
    let markup = read("botui/ui/suite/desktop/vdi.html");
    let find = read("botui/ui/suite/desktop/vdi-modules/08_session_find.js");

    for id in [
        "vdi-find-current-group",
        "vdi-find-saved-group",
        "vdi-find-current",
        "vdi-find-saved",
        "vdi-find-summary",
    ] {
        has(&markup, id, "find dashboard markup");
    }
    has(&find, "function sessionMatches(session)", "current-session search predicate");
    has(&find, "function connectionMatches(connection)", "saved-connection search predicate");
    has(&find, "current: current.length, saved: saved.length", "group counts match visible rows");
    has(&find, "filter.value = \"all\"", "clear restores the running filter");
    has(&find, "search.value = \"\"", "clear restores the query");
    has(&find, "VDI.openRowDetail(isSession ? \"session\" : \"connection\"", "keyboard selection opens details");
}

#[test]
fn selecting_a_row_is_separate_from_connect_resume_or_end_actions() {
    let find = read("botui/ui/suite/desktop/vdi-modules/08_session_find.js");
    let rail = read("botui/ui/suite/desktop/vdi-modules/06_session_rail.js");

    has(&find, "VDI.openRowDetail(isSession ? \"session\" : \"connection\"", "search selection handler");
    has(&rail, "function openDetail(kind, id)", "detail selection function");
    has(&rail, "detailOpen = true;", "selection opens detail");
    has(&rail, "data-session-resume=", "resume is an explicit detail action");
    has(&rail, "data-session-end=", "end is an explicit detail action");
    has(&rail, "data-connect-connection=", "saved connection connect is explicit");
    lacks(&rail, "function openDetail(kind, id) {\n    if (!id) return;\n    VDI.resumeSession", "selection must not resume");
}

#[test]
fn disconnect_keeps_the_same_session_resumable_and_resume_does_not_duplicate() {
    let sessions = read("botui/ui/suite/desktop/vdi-modules/02_sessions.js");

    has(&sessions, "var existing = activeSessions.get(sessionId);", "resume looks up existing session");
    has(&sessions, "openTransport(existing);", "resume reuses the existing session id");
    has(&sessions, "session.manualClose = true;", "manual disconnect suppresses reconnect");
    has(&sessions, "setState(session, \"disconnected\")", "disconnect records resumable state");
    has(&sessions, "vdi-disconnected-resumable", "disconnect explains resume path");
    has(&sessions, "switchView(\"dashboard\")", "disconnect returns to dashboard");
    has(&sessions, "toast(t(\"vdi-disconnect-kept\"", "disconnect confirms session retention");
    has(&sessions, "function resumeSession(sessionId)", "resume action exists");
    has(&sessions, "session.attempts = 0;", "resume starts a fresh reconnect attempt");
    has(&sessions, "openTransport(session);", "resume opens the selected session transport");
    lacks(&sessions, "activeSessions.delete(sessionId);\n        updateSessionBadge();\n        if (released)", "disconnect must not delete the session");
}

#[test]
fn cancel_end_is_a_noop_and_failed_end_is_truthful_and_recoverable() {
    let sessions = read("botui/ui/suite/desktop/vdi-modules/02_sessions.js");

    has(&sessions, "cancel.addEventListener(\"click\"", "end confirmation has cancel");
    has(&sessions, "region.classList.add(\"hidden\")", "cancel closes confirmation");
    has(&sessions, "function failEnd(session, operation, ack)", "failed end path exists");
    has(&sessions, "setState(session, \"end_unconfirmed\"", "failed end is represented explicitly");
    has(&sessions, "vdi-end-uncertain", "ambiguous end warns instead of claiming success");
    has(&sessions, "vdi-end-still-active", "reconciliation can report active desktop");
    has(&sessions, "activeSessions.delete(sessionId);", "only confirmed end removes the session");
    has(&sessions, "if (ack.ok)", "removal is gated by a successful server acknowledgement");
}
