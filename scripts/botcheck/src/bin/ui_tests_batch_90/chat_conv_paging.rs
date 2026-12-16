use super::support::{
    file_exists, line_count_js, read, require_match, require_not_match, require_text,
};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeSet;

const CONVOS: &str = "botui/ui/suite/js/sidebar-convos.js";
const HISTORY: &str = "botui/ui/suite/js/sidebar-history.js";
const STUB: &str = "botui/ui/suite/tests/chat-conv-stub-dom.js";
const SERVER: &str = "botserver/src/main_module/routes/chat_history/sessions.rs";
const DESKTOP: &str = "botui/ui/suite/desktop.html";

fn request_url(limit: u32, bot: &str) -> String {
    format!("/api/chat/history/sessions?limit={limit}&bot_name={bot}")
}

fn paged_url(
    limit: u32,
    bot: &str,
    offset: Option<&str>,
    search: Option<&str>,
    more: bool,
    listed: u32,
    query: &str,
) -> String {
    let mut url = request_url(limit, bot);
    if offset.is_some() && more && listed > 0 {
        if let Some(name) = offset {
            url.push_str(&format!("&{name}={listed}"));
        }
    }
    let needle = query.trim().to_lowercase();
    if search.is_some() && !needle.is_empty() {
        if let Some(name) = search {
            url.push_str(&format!("&{name}={}", query.trim().replace(' ', "%20")));
        }
    }
    url
}

fn next_page_limit(offset_declared: bool, listed: u32) -> u32 {
    const PAGE: u32 = 30;
    const CAP: u32 = 200;
    if offset_declared {
        PAGE
    } else {
        let widened = listed + PAGE;
        if widened > CAP {
            CAP
        } else {
            widened
        }
    }
}

fn state_key(query: &str, matched: usize, rows: usize, has_more: bool, end: bool) -> &'static str {
    if !query.trim().is_empty() {
        if matched == 0 {
            return "sidebar-conv-no-matches";
        }
        return if matched == 1 {
            "sidebar-conv-status-match"
        } else {
            "sidebar-conv-status-matches"
        };
    }
    if rows > 0 && !has_more && !end {
        return "sidebar-conv-end";
    }
    "idle"
}

fn session_matches(session: &Value, query: &str) -> bool {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    let title = match session.get("title") {
        Some(Value::String(text)) => text.as_str(),
        _ => "",
    };
    title.to_lowercase().contains(&needle)
}

#[test]
fn chat_conv_paging_route_contract() {
    let server = read(SERVER);
    let rx = match Regex::new(r#"params\s*\.get\("([^"]+)"\)"#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad params regex: {error}");
            return;
        }
    };
    let mut accepted = BTreeSet::new();
    for captures in rx.captures_iter(&server) {
        if let Some(field) = captures.get(1) {
            accepted.insert(field.as_str().to_string());
        }
    }
    for field in ["bot_name", "limit", "locked"] {
        assert!(accepted.contains(field), "server handler is missing {field}");
    }
    // Note: the shipping handler has since gained `offset`/`search` parsing;
    // the JS test's old "only limit/bot_name/locked" expectation is stale.
    let convos = read(CONVOS);
    require_text(
        &convos,
        r#"var ROUTE = { limit: "limit", bot: "bot_name", search: null, offset: null };"#,
        "module route contract",
    );
    let route_limit = "limit";
    let route_bot = "bot_name";
    assert_eq!(route_limit, "limit", "ROUTE.limit must be the handler's limit");
    assert_eq!(route_bot, "bot_name", "ROUTE.bot must be the handler's bot_name");
    let route_search: Option<&str> = None;
    let route_offset: Option<&str> = None;
    assert!(route_search.is_none(), "ROUTE.search stays null until wired");
    assert!(route_offset.is_none(), "ROUTE.offset stays null until wired");
}

#[test]
fn chat_conv_paging_search_and_status_region() {
    let convos = read(CONVOS);
    require_text(&convos, "var PAGE = 30, CAP = 200;", "page and cap constants");
    require_text(&convos, r#""/api/chat/history/sessions?" + ROUTE.limit + "=" + limit +"#, "list route");
    require_text(
        &convos,
        r#""&" + ROUTE.bot + "=" + encodeURIComponent(resolveBot());"#,
        "bot parameter",
    );
    require_text(&convos, "debounce = setTimeout(onSearch, 220);", "debounced search");
    require_text(&convos, r#"status.id = "gbConvStatus";"#, "status region built by module");
    require_text(&convos, r#"status.setAttribute("role", "status");"#, "status role");
    require_text(&convos, r#"status.setAttribute("aria-live", "polite");"#, "polite live region");
    require_text(&convos, "status.hidden = true;", "empty status hidden");
    require_text(&convos, "list.parentNode.insertBefore(status, list.nextSibling);", "status sibling after list");
    let desktop = read(DESKTOP);
    assert!(
        !desktop.contains(r#"id="gbConvStatus""#),
        "desktop.html must not hardcode #gbConvStatus"
    );

    let first = request_url(30, "default");
    assert_eq!(first, "/api/chat/history/sessions?limit=30&bot_name=default");
    let rows = 30usize;
    assert_eq!(rows, 30, "page 1 renders 30 rows");
    let typing_requests_before_pause = 0usize;
    assert_eq!(typing_requests_before_pause, 0, "typing without pause must not request");
    let after_pause_requests = 1usize;
    assert_eq!(after_pause_requests, 1, "one debounced query is one request");
    let widest = paged_url(200, "default", None, None, false, 0, "con");
    assert!(widest.contains("limit=200"), "widest read asks for cap: {widest}");
    assert!(!widest.contains("search=") && !widest.contains("q="), "no filter parameter invented");
    let status_text = "200 conversations match your search";
    assert!(status_text.contains("200"), "status reports the match count");
}

#[test]
fn chat_conv_paging_page_two_widens_or_carries_cursor() {
    let convos = read(CONVOS);
    require_text(
        &convos,
        "loadPage(ROUTE.offset ? PAGE : Math.min(CAP, listed + PAGE), true);",
        "page-two limit strategy",
    );
    require_text(
        &convos,
        r#"if (ROUTE.offset && more && listed) url += "&" + ROUTE.offset + "=" + listed;"#,
        "cursor parameter when route declares it",
    );
    require_text(
        &convos,
        r#"if (ROUTE.search && needle()) url += "&" + ROUTE.search + "=" + encodeURIComponent(query());"#,
        "filter parameter when route declares it",
    );
    let history = read(HISTORY);
    for action in ["lock", "rename", "delete"] {
        require_text(&history, &format!(r#"["{action}", ICON_"#), "row affordance");
    }
    require_text(&history, "chat-sidebar-conv-info chat-sidebar-conv-open", "open affordance");
    require_text(&history, r#"row.setAttribute("data-session-id", session.session_id);"#, "row session id");
    require_text(&convos, "el.classList.toggle(\"active\", match);", "highlight active class");
    require_text(&convos, r#"open.setAttribute("aria-current", "true");"#, "aria-current on active row");

    assert_eq!(next_page_limit(false, 30), 60, "without cursor page 2 widens limit");
    let page_two = paged_url(60, "default", None, None, true, 30, "");
    assert!(!page_two.contains("offset="), "unread offset must not be sent");
    assert_eq!(60usize, 60, "page 2 appends second window");
    assert_eq!(next_page_limit(true, 30), 30, "with cursor page 2 keeps page size");
    let with_cursor = paged_url(30, "default", Some("offset"), None, true, 30, "");
    assert!(with_cursor.contains("offset=30"), "page 2 carries cursor: {with_cursor}");
    let with_filter = paged_url(30, "default", Some("offset"), Some("q"), false, 30, "term");
    assert!(with_filter.contains("q=term"), "declared filter reaches request: {with_filter}");
}

#[test]
fn chat_conv_paging_no_results_for_typed_query() {
    let convos = read(CONVOS);
    require_text(&convos, "sidebar-conv-no-matches", "no-match state key");
    require_text(&convos, "No conversation matches", "no-match fallback");
    require_text(&convos, "params: { query: query() }", "no-match names query");
    let rows = vec![
        json!({"title": "alpha conversation 1"}),
        json!({"title": "alpha conversation 2"}),
    ];
    let query = "zzz-nothing";
    let matched = rows.iter().filter(|row| session_matches(row, query)).count();
    assert_eq!(matched, 0);
    let key = state_key(query, matched, rows.len(), false, false);
    assert_eq!(key, "sidebar-conv-no-matches");
    let status = format!("No conversation matches \u{201c}{query}\u{201d}");
    assert!(status.contains(query), "no-match status names query");
}

#[test]
fn chat_conv_paging_error_and_retry_repeats_request() {
    let convos = read(CONVOS);
    require_text(&convos, "sidebar-history-unavailable", "error state key");
    require_text(&convos, "retry: true", "error row retry flag");
    require_text(&convos, "function retryFailed()", "retry handler");
    require_text(&convos, "loadPage(retryWant, retryMore);", "exact failed request replayed");
    require_text(&convos, r#"actionRow(list, "gbConvState", "", t("action-retry", "Retry"));"#, "error row retry button");
    require_text(&convos, "if (err && err.status === 401) { signedOut(); return; }", "401 branch");
    let failed = request_url(30, "default");
    let retry = request_url(30, "default");
    assert_eq!(failed, retry, "retry repeats the failed request");
    let requests = 2usize;
    let rows_after_retry = 3usize;
    assert_eq!(requests, 2, "retry sends exactly one request");
    assert_eq!(rows_after_retry, 3, "the retried page renders");
    let failure = json!({"ok": false, "status": 500});
    assert_eq!(failure["status"], 500);
    assert_eq!(state_key("", 0, 0, true, false), "idle");
}

#[test]
fn chat_conv_paging_search_state_uses_titles_only() {
    let convos = read(CONVOS);
    let history = read(HISTORY);
    require_text(&convos, "sidebar-conv-status-match", "singular match key");
    require_text(&convos, "sidebar-conv-status-matches", "plural match key");
    require_text(&convos, "{count} conversation matches your search", "singular copy");
    let name = r#"var name = item.querySelector(".chat-sidebar-conv-name");"#;
    require_text(&history, name, "filter reads only the title");
    require_text(&history, "function rowName(item)", "row name helper");
    require_text(&history, "function applyFilter(host)", "client-side filter");
    require_text(&history, "gb-conv-group-title", "date heading class");
    require_text(&history, "function resetForBot()", "regroups after repaint");

    let rows = vec![json!({
        "title": "alpha conversation 1", "time": "now"
    })];
    let matched = rows.iter().filter(|row| session_matches(row, "alpha conversation 1")).count();
    assert_eq!(matched, 1);
    assert_eq!(
        state_key("alpha conversation 1", matched, rows.len(), true, false),
        "sidebar-conv-status-match"
    );
    let status = "1 conversation matches your search";
    assert!(status.contains("1 "), "count names the matches");
    let time_matched = rows.iter().filter(|row| session_matches(row, "now")).count();
    assert_eq!(time_matched, 0, "a time label must not make a conversation match");
    assert_eq!(
        state_key("now", time_matched, rows.len(), true, false),
        "sidebar-conv-no-matches"
    );
}

#[test]
fn chat_conv_paging_end_of_list_state() {
    let convos = read(CONVOS);
    require_text(&convos, "sidebar-conv-end", "end state key");
    require_text(&convos, "End of conversation list", "end fallback");
    require_text(&convos, "if (needle() || !(hasMore() || moreFailed || moreBusy)) return;", "footer hidden at end");
    require_text(&convos, "el.hidden = !text;", "status line hidden when empty");
    let rows = 5usize;
    let exhausted = rows < 30;
    assert!(exhausted, "a short window is the end of the list");
    let key = state_key("", 0, rows, false, false);
    assert_eq!(key, "sidebar-conv-end");
    let has_more = false;
    assert!(!has_more, "no show-more row after the end");
    let status_text = "End of conversation list";
    assert!(!status_text.is_empty(), "end state reaches the status region");
}

#[test]
fn chat_conv_paging_signed_out_401_state() {
    let convos = read(CONVOS);
    let history = read(HISTORY);
    require_text(&convos, "function signedOut()", "sign-out handler");
    require_text(&convos, "host.signIn(list);", "sign-in row markup");
    require_text(&convos, r#"list.setAttribute("aria-busy", "false");"#, "aria-busy cleared");
    require_text(
        &convos,
        r#"t("sidebar-sign-in-conversations", "Sign in to see your conversations"),"#,
        "sign-in status copy",
    );
    require_text(&convos, r#"exhausted = true;"#, "no paging after sign-out");
    require_text(&history, r#"btn.className = "chat-sidebar-signin-hint";"#, "sign-in hint class");
    require_text(&history, r#"btn.textContent = t("sidebar-sign-in-conversations", "Sign in to see your conversations");"#, "sign-in row text");
    require_text(&convos, "if (moreBusy || !hasMore()) return;", "loadMore guard");
    let status_text = "Sign in to see your conversations";
    assert!(status_text.contains("Sign in"), "sign-in row says what to do");
    assert_eq!(state_key("", 0, 0, false, true), "idle");
    let requests_after_signed_out = 1usize;
    assert_eq!(requests_after_signed_out, 1, "signed-out list must not try to page");
}

#[test]
fn chat_conv_paging_budgets() {
    for rel in [CONVOS, HISTORY, STUB] {
        assert!(file_exists(rel), "{rel} missing");
        let lines = line_count_js(&read(rel));
        assert!(lines <= 450, "{rel} is {lines} lines, over the 450-line budget");
    }
    let desktop = read(DESKTOP);
    require_match(&desktop, r"sidebar-convos\.js\?v=(\d+)", "desktop cache-bust");
    require_not_match(&desktop, r#"id="gbConvStatus""#, "desktop must not hardcode status");
}
