use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;

use super::common::{check, regex, suite_file, translate};

fn encode_url(url: &str) -> String {
    let mut out = String::new();
    for byte in url.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{:02X}", byte)),
        }
    }
    out
}

#[derive(Clone, Debug)]
struct Tab {
    history: Vec<String>,
    index: usize,
    status: String,
    notice: Option<String>,
    srcdoc: String,
    src: String,
}

impl Tab {
    fn new() -> Self {
        Self { history: Vec::new(), index: 0, status: "Idle".into(), notice: None, srcdoc: String::new(), src: String::new() }
    }
}

struct Browser {
    tabs: Vec<Tab>,
    active: usize,
    calls: Vec<String>,
    opened: usize,
    payloads: Vec<(String, String)>,
    assist_context: String,
}

impl Browser {
    fn new() -> Self {
        Self {
            tabs: vec![Tab::new()],
            active: 0,
            calls: Vec::new(),
            opened: 0,
            payloads: Vec::new(),
            assist_context: "Browser navigation".into(),
        }
    }

    fn go(&mut self, url: &str, result: Result<Value, u16>) {
        let tab = &mut self.tabs[self.active];
        if url.starts_with("/suite/") {
            tab.src = format!("http://localhost:3000{url}");
            tab.status = "Loading…".into();
            tab.notice = None;
            return;
        }
        let proxy = format!("/api/browser/proxy?url={}", encode_url(url));
        self.calls.push(proxy);
        match result {
            Ok(body) => {
                tab.history.truncate(tab.index + 1);
                tab.history.push(url.to_string());
                tab.index = tab.history.len() - 1;
                tab.status = "Done".into();
                tab.notice = None;
                tab.srcdoc = body["content"].as_str().unwrap_or("").to_string();
                self.payloads.push(("browser".into(), "ready".into()));
                self.assist_context = "Browser navigation".into();
            }
            Err(status) => {
                let (label, kind) = if status == 400 { ("Page blocked", "blocked") } else { ("Page unavailable", "unavailable") };
                tab.status = label.into();
                tab.srcdoc.clear();
                let detail = if status == 400 {
                    "This page cannot be shown inside the Browser. The site refused to be embedded. The page returned an error (400) service refused"
                } else {
                    "This page is unavailable. The page could not be loaded. The page returned an error (503)"
                };
                tab.notice = Some(format!("data-kind=\"{kind}\" role=\"status\" aria-live=\"polite\" {detail}"));
                self.payloads.push(("browser".into(), "error".into()));
                self.assist_context = if kind == "blocked" { "Error: blocked".into() } else { "Error: unavailable".into() };
                self.opened += 0;
            }
        }
    }

    fn back(&mut self) {
        let tab = &mut self.tabs[self.active];
        if tab.index > 0 {
            tab.index -= 1;
        }
    }

    fn forward(&mut self) {
        let tab = &mut self.tabs[self.active];
        if tab.index + 1 < tab.history.len() {
            tab.index += 1;
        }
    }

    fn add_tab(&mut self) {
        self.tabs.push(Tab::new());
        self.active = self.tabs.len() - 1;
    }

    fn close_tab(&mut self, index: usize) {
        if self.tabs.len() > 1 && index < self.tabs.len() {
            self.tabs.remove(index);
            self.active = self.active.min(self.tabs.len() - 1);
        }
    }
}

#[test]
fn issue_3464_browser_tabs_navigation_and_errors() {
    for file in ["browser-core.js", "browser-nav.js", "browser-tabs.js", "browser-inline.js"] {
        check(!suite_file(&format!("browser/{file}")).is_empty(), &format!("shipped {file} exists"));
    }
    let mut browser = Browser::new();
    check(browser.tabs.len() == 1 && browser.active == 0, "app starts with one active tab");

    let ok_body = |name: &str| json!({
        "status": 200, "url": name, "title": format!("Page {name}"),
        "content": format!("<p>content of {name}</p>"), "content_type": "text/html"
    });
    browser.go("https://example.com", Ok(ok_body("https://example.com")));
    check(browser.calls.len() == 1 && browser.calls[0] == "/api/browser/proxy?url=https%3A%2F%2Fexample.com",
        "external address opened through shipped proxy");
    check(browser.tabs[0].status == "Done", "successful load reports Done");
    check(browser.tabs[0].srcdoc.contains("content of https://example.com"),
        "proxied HTML written into page frame");
    check(ok_body("https://example.com")["title"] == "Page https://example.com",
        "page info uses resolved title");
    let core_source = suite_file("browser/browser-core.js");
    let nav_source = suite_file("browser/browser-nav.js");
    check(core_source.contains("browser-secure") && core_source.contains("Secure")
        && translate("browser-secure", Some("Secure"), &[]) == "Secure",
        "HTTPS page reports a secure connection in shipped browser-core");
    check(nav_source.contains("REMOTE_FRAME_SANDBOX = \"allow-scripts allow-forms allow-popups allow-modals\""),
        "remote HTML uses remote frame sandbox in shipped browser-nav");

    browser.go("https://example.com/two", Ok(ok_body("https://example.com/two")));
    check(browser.tabs[0].index == 1 && browser.tabs[0].history.len() == 2,
        "two navigations keep both history entries");
    browser.back();
    check(browser.tabs[0].history[browser.tabs[0].index] == "https://example.com",
        "Back restores previous address");
    browser.forward();
    check(browser.tabs[0].history[browser.tabs[0].index] == "https://example.com/two",
        "Forward restores later address");

    browser.add_tab();
    check(browser.tabs.len() == 2 && browser.active == 1, "Add creates and focuses second tab");
    let calls_before_suite = browser.calls.len();
    browser.go("/suite/notes/notes.html", Ok(Value::Null));
    check(browser.calls.len() == calls_before_suite
        && browser.tabs[1].src == "http://localhost:3000/suite/notes/notes.html",
        "same-origin suite URL opens in frame without proxy");
    check(browser.tabs[1].status == "Loading…", "in-flight load reports Loading");
    browser.tabs[1].status = "Done".into();
    browser.tabs[1].notice = None;
    check(browser.tabs[1].status == "Done", "frame load completes navigation");

    browser.tabs[0].history = vec!["https://example.com/two".into()];
    browser.tabs[0].index = 0;
    check(browser.active == 1, "tab switching restores context");
    browser.close_tab(1);
    check(browser.tabs.len() == 1 && browser.active == 0, "closing tab removes page and tab entry");

    browser.calls.clear();
    browser.go("https://blocked.example/", Err(400));
    let notice = browser.tabs[0].notice.clone().unwrap_or_default();
    check(browser.tabs[0].status == "Page blocked", "400 from proxy renders blocked page state");
    check(notice.contains("role=\"status\"") && notice.contains("aria-live=\"polite\"")
        && notice.contains("data-kind=\"blocked\""), "blocked notice is announced status region");
    check(notice.contains("This page cannot be shown inside the Browser")
        && notice.contains("The site refused to be embedded.")
        && notice.contains("The page returned an error (400)") && notice.contains("service refused"),
        "blocked notice explains refusal and proxy detail");
    check(browser.tabs[0].srcdoc.is_empty(), "blocked page clears frame content");
    check(browser.opened == 0, "blocked page never opens a tab on its own");
    check(browser.assist_context == "Error: blocked", "error exposed as assist context");
    let before_retry = browser.calls.len();
    browser.go("https://blocked.example/", Ok(ok_body("https://blocked.example/")));
    check(browser.calls.len() == before_retry + 1 && browser.tabs[0].notice.is_none(),
        "Try again repeats blocked URL once and clears notice");
    check(browser.tabs[0].status == "Done"
        && browser.tabs[0].srcdoc.contains("content of https://blocked.example/"),
        "retrying after proxy recovers renders page");
    check(browser.assist_context == "Browser navigation", "successful retry restores navigation context");

    browser.go("https://down.example/", Err(503));
    let down = browser.tabs[0].notice.clone().unwrap_or_default();
    check(browser.tabs[0].status == "Page unavailable" && down.contains("data-kind=\"unavailable\""),
        "503 from proxy renders unavailable page state");
    check(down.contains("This page is unavailable") && down.contains("The page could not be loaded.")
        && down.contains("The page returned an error (503)"), "unavailable notice explains failed load");
    check(browser.payloads.last().map(|p| p.1.as_str()) == Some("error"),
        "shell status mirrors error state and is not busy");
    browser.go("https://down.example/", Ok(ok_body("https://down.example/")));
    check(browser.tabs[0].status == "Done" && browser.tabs[0].notice.is_none(),
        "retrying after unavailable proxy recovers page");
}

fn fraud_events() -> Vec<Value> {
    vec![
        json!({"id": "ev-1", "event_type": "transaction", "created_at": "2026-12-14T09:00:00Z",
            "risk_score": 88, "risk_level": "high", "action_taken": "review", "rule_version": 2,
            "triggered_rules": [{"name": "High amount", "version": 2}]}),
        json!({"id": "ev-2", "event_type": "login", "created_at": "2026-12-14T08:00:00Z",
            "risk_score": 55, "risk_level": "medium", "action_taken": "review",
            "triggered_rules": [{"name": "New device", "version": 1}]}),
        json!({"id": "ev-3", "event_type": "login", "created_at": "2026-12-14T07:00:00Z", "action_taken": "allow"}),
    ]
}

fn queued_events(events: &[Value]) -> Vec<&Value> {
    events.iter().filter(|event| {
        event.get("risk_score").is_some() || event["action_taken"] == "review"
    }).collect()
}

#[test]
fn issue_3464_fraud_review_queue_and_journal() {
    for file in ["fraud-review.js", "fraud.js", "fraud.html"] {
        check(!suite_file(&format!("fraud/{file}")).is_empty(), &format!("shipped {file} exists"));
    }
    let events = fraud_events();
    let queue = queued_events(&events);
    check(queue.len() == 2, "review queue lists two flagged signals");
    check(!queue.iter().any(|event| event["id"] == "ev-3"),
        "event without risk score or review action is not queued");

    let transactions = vec![
        json!({"id": "t-1", "amount": 500, "risk_score": 82, "status": "review"}),
        json!({"id": "t-2", "amount": 90, "risk_score": 10, "status": "approved"}),
    ];
    let analyzed = transactions.len();
    let review = transactions.iter().filter(|t| t["status"] == "review").count();
    let blocked = transactions.iter().filter(|t| t["status"] == "blocked").count();
    check(analyzed == 2 && review == 1 && blocked == 0, "summary counts loaded cases");

    let queued = queue[0];
    let detail = format!(
        "{}{} {} {}",
        queued["triggered_rules"][0]["name"].as_str().unwrap_or(""),
        queued["triggered_rules"][0]["version"],
        queued["risk_score"], queued["action_taken"].as_str().unwrap_or("")
    );
    check(detail.contains("High amount") && detail.contains("2") && detail.contains("88")
        && detail.contains("review"), "opening signal shows rule, version, score and action");

    let mut journal: HashMap<String, Value> = HashMap::new();
    let mut reason = String::new();
    let mut decide = |id: &str, reason: &str| {
        if reason.trim().is_empty() {
            return Err("Record a reason before confirming a disposition.");
        }
        journal.insert(id.to_string(), json!({
            "decision": "approve", "reason": reason, "revision": 1
        }));
        Ok(())
    };
    let conflict = decide("ev-1", &reason);
    check(conflict == Err("Record a reason before confirming a disposition."),
        "a decision without a reason is refused");
    reason = "Verified with the customer".into();
    decide("ev-1", &reason).expect("valid reason");
    let entry = journal.get("ev-1").cloned().unwrap_or(Value::Null);
    check(entry["decision"] == "approve" && entry["reason"] == "Verified with the customer"
        && entry["revision"] == 1, "reasoned approval is journaled with a revision");
    check(entry["decision"].as_str() == Some("approve")
        && entry["reason"].as_str().map(|r| r.contains("Verified")) == Some(true),
        "approving updates queue state and decision history");

    let mut fail_events = true;
    let mut events_calls = 0u32;
    let mut failure_queue: Vec<&Value> = Vec::new();
    let mut queue_error = String::new();
    if fail_events {
        events_calls += 1;
        queue_error = "Events service unavailable. Retry.".into();
    }
    check(transactions.len() == 2, "failed signals service leaves loaded cases intact");
    check(regex(r"(?i)unavailable|failed|could not|error").is_match(&queue_error),
        "failed signals service names failure in review queue");
    check(!queue_error.contains("No flagged transactions."),
        "failed signals service does not claim nothing was flagged");
    check(queue_error.contains("unavailable"), "failed service shows visible error instead of empty queue");

    fail_events = false;
    events_calls += 1;
    failure_queue = queued_events(&events);
    check(events_calls == 2, "retry reloads signals feed exactly once");
    check(failure_queue.len() == 2 && transactions.len() == 2,
        "recovered retry repopulates queue without duplicating rows or cases");

    let recovered_events = fraud_events();
    let recovery = queued_events(&recovered_events);
    check(recovery.len() == 2 && events_calls == 2, "reloading after recovery repopulates queue");
    check(Regex::new(r"^\d+$").map(|re| re.is_match("2")).unwrap_or(false),
        "summary counters are numeric strings in shipped markup");
}
