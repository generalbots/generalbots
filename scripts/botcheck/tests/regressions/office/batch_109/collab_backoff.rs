use super::support::{
    count_matches, forbid_text, line_count, ordered_all, read, require_text, span,
};

const COLLAB: &str = "botui/ui/suite/js/collab.js";
const SCHEDULE_START: &str = "GBCollab.prototype._scheduleReconnect = function (ev) {";
const SCHEDULE_END: &str = "GBCollab.prototype._startHeartbeat = function () {";

#[test]
fn bounded_exponential_backoff_with_finite_cap_and_terminal_stop() {
    let src = read(COLLAB);
    assert!(src.len() > 12000, "collab.js must be a non-trivial shipped module");
    require_text(&src, "const RECONNECT_DELAY_MS = 2000;", "initial delay");
    require_text(&src, "const BACKOFF_MAX_MS = 30000;", "maximum delay");
    require_text(&src, "const MAX_RECONNECT_ATTEMPTS = 5;", "finite attempts");

    let schedule = span(&src, SCHEDULE_START, SCHEDULE_END, "reconnect schedule");
    let guard = "if (this.disposed || this.reconnectTimer || this.terminal) return;";
    require_text(schedule, guard, "disposed/timer/terminal guard");
    require_text(
        schedule,
        "this.reconnectAttempts >= MAX_RECONNECT_ATTEMPTS",
        "exhaustion check",
    );
    require_text(schedule, "this.terminal = true;", "terminal flag");
    require_text(schedule, "this._showUnavailable();", "unavailable notice");
    require_text(
        schedule,
        "const wait = Math.min(RECONNECT_DELAY_MS * Math.pow(2, this.reconnectAttempts), BACKOFF_MAX_MS);",
        "capped exponential delay",
    );
    require_text(
        schedule,
        "this.reconnectAttempts += 1;",
        "attempt counter increment",
    );
    require_text(
        schedule,
        "this.reconnectTimer = setTimeout(function () {",
        "delayed retry timer",
    );
    assert_eq!(
        count_matches(schedule, "this._open();"),
        1,
        "only one reconnect open inside the timer"
    );
    forbid_text(schedule, "while (", "no unbounded retry loop");
    forbid_text(schedule, "setInterval", "no retry interval");
    ordered_all(
        schedule,
        &[
            guard,
            "this.reconnectAttempts >= MAX_RECONNECT_ATTEMPTS",
            "Math.pow(2, this.reconnectAttempts)",
            "this.reconnectAttempts += 1;",
            "setTimeout(function () {",
            "this._open();",
        ],
        "guard, cap, backoff, increment, delayed open",
    );

    forbid_text(
        &src,
        "}.bind(this), RECONNECT_DELAY_MS);",
        "old fixed infinite retry removed",
    );
    assert_eq!(
        count_matches(&src, "MAX_RECONNECT_ATTEMPTS"),
        2,
        "cap constant declared once and enforced once"
    );
}

#[test]
fn terminal_policy_closes_skip_backoff() {
    let src = read(COLLAB);
    let close = span(
        &src,
        "GBCollab.prototype._isTerminalClose = function (ev) {",
        "GBCollab.prototype._showUnavailable = function () {",
        "terminal close classifier",
    );
    require_text(close, "if (!ev) return false;", "no close info");
    require_text(close, "const code = ev.code;", "close code");
    require_text(close, "const reason = ev.reason || \"\";", "close reason");
    require_text(close, "code === 1008", "1008 terminal");
    require_text(
        close,
        "code === 1006 && TERMINAL_REASON.test(reason)",
        "1006 denial reason terminal",
    );
    ordered_all(
        close,
        &[
            "const code = ev.code;",
            "const reason = ev.reason || \"\";",
            "code === 1008",
            "code === 1006 && TERMINAL_REASON.test(reason)",
        ],
        "close classification order",
    );

    let pattern = span(
        &src,
        "const TERMINAL_REASON =",
        "const HEARTBEAT_MS",
        "terminal reason pattern",
    );
    for token in [
        "policy",
        "forbidden",
        "unauthori",
        "not found",
        "denied",
        "reject",
        "401|403|404",
    ] {
        require_text(pattern, token, "terminal reason token");
    }

    let schedule = span(&src, SCHEDULE_START, SCHEDULE_END, "reconnect schedule");
    require_text(
        schedule,
        "this._isTerminalClose(ev) || this.reconnectAttempts >= MAX_RECONNECT_ATTEMPTS",
        "shared stop branch",
    );
    require_text(schedule, "return;", "stop branch returns");
    assert_eq!(
        count_matches(schedule, "setTimeout("),
        1,
        "only transient branch schedules"
    );
    assert_eq!(
        count_matches(schedule, "this._isTerminalClose(ev)"),
        1,
        "classification applied once"
    );
}

#[test]
fn one_localized_aria_live_status_with_manual_retry() {
    let src = read(COLLAB);
    let status = span(
        &src,
        "GBCollab.prototype._showUnavailable = function () {",
        "GBCollab.prototype._clearUnavailable = function () {",
        "unavailable status",
    );
    require_text(status, "if (this.disposed) return;", "disposed guard");
    require_text(
        status,
        "var host = typeof this.host === \"function\" ? this.host() : this.host; if (!host && !this.host) host = document.body;",
        "host fallback to body",
    );
    require_text(
        status,
        "let node = this.statusNode || document.getElementById(STATUS_ID);",
        "existing region reused",
    );
    require_text(status, "if (!node) node = el(", "creation guarded");
    require_text(
        status,
        "id: STATUS_ID, class: \"gb-collab-status\"",
        "stable region id",
    );
    require_text(
        status,
        "role: \"status\", \"aria-live\": \"polite\"",
        "polite announce",
    );
    require_text(
        status,
        "if (node.parentNode !== host) host.appendChild(node);",
        "append to owning host",
    );
    require_text(status, "node.innerHTML = \"\";", "status rebuilt");
    require_text(
        status,
        "T(\"collab-unavailable\", \"Collaboration unavailable\")",
        "localized status text",
    );
    require_text(
        status,
        "T(\"collab-retry\", \"Retry\")",
        "localized retry label",
    );
    require_text(status, "this.retry();", "retry hook wired");
    ordered_all(
        status,
        &[
            "if (this.disposed) return;",
            "let node = this.statusNode || document.getElementById(STATUS_ID);",
            "if (!node) node = el(",
            "role: \"status\", \"aria-live\": \"polite\"",
            "if (node.parentNode !== host) host.appendChild(node);",
            "node.innerHTML = \"\";",
            "T(\"collab-unavailable\"",
            "T(\"collab-retry\"",
        ],
        "disposed guard, lookup, create, announce, append, rebuild, localize",
    );

    let clear = span(
        &src,
        "GBCollab.prototype._clearUnavailable = function () {",
        "GBCollab.prototype.retry = function () {",
        "clear status",
    );
    require_text(
        clear,
        "document.getElementById(STATUS_ID)",
        "clear targets same region",
    );
    assert_eq!(
        count_matches(&src, "document.getElementById(STATUS_ID)"),
        2,
        "two lookups: show and clear"
    );
    assert_eq!(
        count_matches(&src, "host.appendChild(node)"),
        1,
        "status appended once"
    );
    require_text(
        &src,
        "function T(key, fallback) { return window.gbT ? window.gbT(key, fallback) : fallback; }",
        "localized text helper",
    );
    forbid_text(&src, "auto-", "no generated i18n key");
    forbid_text(&src, "setAttribute(\"data-i18n\"", "no invented catalog binding");
}

#[test]
fn manual_retry_and_connection_state_reset() {
    let src = read(COLLAB);
    let retry = span(
        &src,
        "GBCollab.prototype.retry = function () {",
        SCHEDULE_START,
        "manual retry",
    );
    require_text(
        retry,
        "clearTimeout(this.reconnectTimer)",
        "pending retry cancelled",
    );
    require_text(retry, "this.reconnectAttempts = 0;", "attempts reset");
    require_text(retry, "this.terminal = false;", "terminal reset");
    require_text(retry, "this._clearUnavailable();", "status cleared");
    require_text(retry, "this._open();", "socket reopened");
    ordered_all(
        retry,
        &[
            "clearTimeout(this.reconnectTimer)",
            "this.reconnectAttempts = 0;",
            "this.terminal = false;",
            "this._clearUnavailable();",
            "this._open();",
        ],
        "manual retry order",
    );

    let close = span(
        &src,
        "ws.addEventListener(\"close\", function (ev) {",
        "ws.addEventListener(\"error\", function () {",
        "close listener",
    );
    require_text(
        close,
        "if (!this._manualClose) this._scheduleReconnect(ev);",
        "close event forwards code/reason",
    );
    let opened = span(
        &src,
        "ws.addEventListener(\"open\", function () {",
        "ws.addEventListener(\"message\", function (ev) {",
        "open listener",
    );
    require_text(opened, "this.reconnectAttempts = 0;", "open resets attempts");
    require_text(opened, "this.terminal = false;", "open clears terminal");
    require_text(opened, "this._clearUnavailable();", "open hides status");
    let connect = span(
        &src,
        "GBCollab.prototype.connect = function (opts) {",
        "GBCollab.prototype._open = function () {",
        "connect method",
    );
    require_text(connect, "this.reconnectAttempts = 0;", "connect resets attempts");
    require_text(connect, "this.terminal = false;", "connect clears terminal");
    let disconnect = span(
        &src,
        "GBCollab.prototype.disconnect = function () {",
        "GBCollab.prototype.getUser = function () {",
        "disconnect method",
    );
    require_text(
        disconnect,
        "this._manualClose = true; this.terminal = false;",
        "manual teardown suppresses retry",
    );
    let open_start = span(
        &src,
        "GBCollab.prototype._open = function () {",
        "ws.addEventListener(\"open\", function () {",
        "open start",
    );
    require_text(
        open_start,
        "this._manualClose = false;",
        "opening re-enables close handling",
    );
}

#[test]
fn non_vacuity_public_api_and_line_budget() {
    let src = read(COLLAB);
    let lines = line_count(&src);
    assert!(lines <= 449, "collab.js must stay under 450 lines, got {lines}");
    for needle in [
        "GBCollab.prototype.connect =",
        "GBCollab.prototype.disconnect =",
        "GBCollab.prototype.send =",
        "GBCollab.prototype.retry =",
        "GBCollab.prototype._scheduleReconnect =",
        "GBCollab.helpers =",
        "window.GBCollab = new GBCollab();",
    ] {
        require_text(&src, needle, "preserved public API");
    }
    forbid_text(
        &src,
        "}.bind(this), RECONNECT_DELAY_MS);",
        "old fixed retry removed",
    );
    forbid_text(&src, "while (", "no tab-lifetime retry loop");
}
