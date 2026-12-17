use super::support::{
    compact, count_matches, exists, line_count, locale_catalog, read, require_text, span,
    LOCALES_EIGHT,
};
use regex::Regex;

const HELPERS: &str = "botui/ui/suite/js/collab-comments/01_helpers.js";
const PANEL: &str = "botui/ui/suite/js/collab-comments/99_panel.js";
const DATA: &str = "botui/ui/suite/js/collab-comments/02_data.js";
const CONFLICT: &str = "botui/ui/suite/js/collab-conflict.js";
const CHAT_BROWSER: &str = "botui/ui/suite/chat/modules/60_computer_use.js";
const CHAT_TERMINAL: &str = "botui/ui/suite/chat/modules/61_terminal_use.js";
const INTERCEPTOR: &str = "botui/ui/suite/js/security-bootstrap/02_interceptors.js";
const CHAT_AUTOTASKS: &str = "botui/ui/suite/chat/modules/23_autotasks.js";
const TASKS_STATS_A: &str = "botui/ui/suite/tasks/tasks-scoped-filters.js";
const TASKS_STATS_B: &str = "botui/ui/suite/tasks/tasks-toasts_b.js";
const CHAT_HISTORY: &str = "botui/ui/suite/chat/modules/21_tabs_events.js";
const CHAT_MODELS: &str = "botui/ui/suite/chat/chat-model-picker.js";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const GUARD: &str = "botui/ui/suite/tests/webtest-office-fidelity/90_session_gated_pollers.js";
const HINT_KEY: &str = "cloud-settings-signin-first";

#[test]
fn shared_scheduler_gates_every_poll_on_live_session_before_arming_timer() {
    let src = read(HELPERS);
    assert!(
        src.len() > 8000,
        "non-vacuity: 01_helpers.js is the shipped shared module, not a stub"
    );
    require_text(
        &src,
        "function hasSession()",
        "the session predicate must live in the shared module",
    );
    require_text(
        &src,
        "typeof window.getGBAccessToken === \"function\" && window.getGBAccessToken()",
        "getGBAccessToken() is the single session authority",
    );
    require_text(
        &src,
        "window.GBCollabPollScheduler = { hasSession: hasSession, schedule: schedule };",
        "the scheduler must be exported for consumers that load after the helpers",
    );

    let schedule = span(&src, "function schedule(fn, ms) {", "\n  }");
    assert!(
        schedule.len() > 120,
        "non-vacuity: scheduler body must be substantial, got {}",
        schedule.len()
    );
    let flat = compact(&schedule);
    require_text(
        &flat,
        "if(!hasSession()){showPollHintOnce();returnnull;}",
        "the session gate must short-circuit before the immediate poll and setInterval",
    );

    let at_gate = schedule.find("if (!hasSession())");
    let at_hint = schedule.find("showPollHintOnce();");
    let at_return = schedule.find("return null;");
    let at_poll = schedule.find("fn();");
    let at_timer = schedule.find("return setInterval(fn, ms);");
    assert!(
        matches!(
            (at_gate, at_hint, at_return, at_poll, at_timer),
            (Some(g), Some(h), Some(r), Some(p), Some(t)) if g < h && h < r && r < p && p < t
        ),
        "order must be session gate -> hint -> return -> poll -> timer"
    );
    assert_eq!(
        count_matches(&flat, "setInterval(fn,ms)"),
        1,
        "exactly one timer may be armed, and only after the gate"
    );
}

#[test]
fn one_localized_sign_in_hint_covers_the_whole_tab() {
    let src = read(HELPERS);
    assert_eq!(
        count_matches(&src, "if (pollHintShown) return;"),
        1,
        "the hint must be emitted at most once for the tab"
    );
    assert_eq!(
        count_matches(&src, "pollHintShown = true;"),
        1,
        "the latch must be set in exactly one place"
    );
    assert_eq!(
        count_matches(&src, "showPollHintOnce();"),
        1,
        "the single hint call lives only in the scheduler gate"
    );
    require_text(
        &src,
        &format!("var message = T(\"{HINT_KEY}\", \"Please sign in first.\");"),
        "the hint must reuse an existing localized key, never a new string",
    );
    require_text(
        &src,
        "window.GBToasts.show(message, \"\", \"info\")",
        "the hint must be visibly shown as a single toast",
    );
    let english = locale_catalog("en", "cloud-pages.ftl");
    require_text(
        &english,
        &format!("{HINT_KEY} = "),
        "the pinned hint key must exist in the English catalogue",
    );
    for locale in LOCALES_EIGHT {
        let rel = format!("botlib/locales/{locale}/cloud-pages.ftl");
        assert!(
            exists(&rel),
            "{locale} cloud-pages catalogue must ship"
        );
        require_text(
            &locale_catalog(locale, "cloud-pages.ftl"),
            &format!("{HINT_KEY} = "),
            &format!("{locale} must author the reused hint key"),
        );
    }
}

#[test]
fn mentions_feed_and_unread_badge_register_only_through_scheduler() {
    let src = read(PANEL);
    require_text(
        &src,
        "var schedule = N.schedule;",
        "the panel must consume the shared scheduler",
    );
    require_text(
        &src,
        "schedule(pollMentions, 60000);",
        "the @mentions poller must be scheduled through the gate",
    );
    require_text(
        &src,
        "container.__gbcBadgeTimer = schedule(refresh, 30000);",
        "the unread-badge poller must be scheduled through the gate",
    );
    assert_eq!(
        count_matches(&src, "setInterval("),
        0,
        "no raw timer may remain in the panel module"
    );
    require_text(
        &src,
        "req(\"/mentions/me?limit=5\")",
        "the mentions endpoint must stay unchanged",
    );
    require_text(
        &src,
        "\"/comments/unread?resource_type=\"",
        "the unread endpoint must stay unchanged",
    );
}

#[test]
fn presence_heartbeat_and_conflict_watch_register_only_through_scheduler() {
    let data = read(DATA);
    require_text(
        &data,
        "var schedule = N.schedule;",
        "the data module must consume the shared scheduler",
    );
    require_text(
        &data,
        "schedule(function () { sendPresence(S.typingSent); }, HEARTBEAT_MS);",
        "the presence heartbeat must be scheduled through the gate",
    );
    assert_eq!(
        count_matches(&data, "setInterval("),
        0,
        "no raw heartbeat timer may remain in the data module"
    );
    require_text(
        &data,
        "req(\"/presence\", {",
        "the presence endpoint must stay unchanged",
    );

    let conflict = read(CONFLICT);
    require_text(
        &conflict,
        "window.GBCollabPollScheduler.schedule(refresh, state.pollMs);",
        "the conflict watch must be scheduled through the gate",
    );
    assert_eq!(
        count_matches(&conflict, "setInterval("),
        0,
        "no raw conflict timer may remain"
    );
    require_text(
        &conflict,
        "api(\"/api/collab/conflicts?resource_type=\"",
        "the collab conflicts endpoint must stay unchanged",
    );
}

#[test]
fn no_unguarded_periodic_authenticated_registration_remains_in_collab_pollers() {
    let dir = super::support::repo_root().join("botui/ui/suite/js/collab-comments");
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "{}: {error}", dir.display());
            return;
        }
    };
    let mut files: Vec<String> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                assert!(false, "read dir entry: {error}");
                continue;
            }
        };
        let name = match entry.file_name().into_string() {
            Ok(name) => name,
            Err(_) => continue,
        };
        if name.ends_with(".js") && name != "01_helpers.js" {
            files.push(name);
        }
    }
    assert!(
        files.len() >= 2,
        "non-vacuity: expected the shipped collab-comments consumers"
    );
    for name in &files {
        let src = read(&format!("botui/ui/suite/js/collab-comments/{name}"));
        assert_eq!(
            count_matches(&src, "setInterval("),
            0,
            "{name} must not arm an unguarded periodic authenticated request"
        );
    }
    let all = format!("{}\n{}", read(PANEL), read(DATA));
    assert!(
        count_matches(&all, "schedule(") >= 3,
        "non-vacuity: all three pollers must register via the gate"
    );
}

#[test]
fn chat_browser_and_terminal_action_pollers_arm_only_through_shared_gate() {
    let browser = read(CHAT_BROWSER);
    let terminal = read(CHAT_TERMINAL);
    require_text(
        &browser,
        "window.GBCollabPollScheduler.schedule(pollPendingBrowser, POLL_MS);",
        "the browser pending poller must arm via the shared session gate",
    );
    require_text(
        &terminal,
        "window.GBCollabPollScheduler.schedule(pollPendingTerminal, POLL_MS);",
        "the terminal pending poller must arm via the shared session gate",
    );
    assert_eq!(
        count_matches(&browser, "setInterval("),
        0,
        "no raw timer may arm the browser actions/pending poll"
    );
    assert_eq!(
        count_matches(&terminal, "setInterval("),
        0,
        "no raw timer may arm the terminal actions/pending poll"
    );
    for (rel, src) in [(CHAT_BROWSER, &browser), (CHAT_TERMINAL, &terminal)] {
        require_text(
            src,
            "\"/suite/js/collab-comments/01_helpers.js\";",
            &format!("{rel} must bootstrap the shared gate, not a local one"),
        );
    }
    require_text(
        &browser,
        "fetch(\"/api/computer/actions/pending?kind=browser&session_id=\" + encodeURIComponent(sid), {",
        "the browser pending endpoint must stay unchanged",
    );
    require_text(
        &terminal,
        "fetch(\"/api/computer/actions/pending?kind=terminal&session_id=\" + encodeURIComponent(sid), {",
        "the terminal pending endpoint must stay unchanged",
    );
}

