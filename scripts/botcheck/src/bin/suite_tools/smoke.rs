//! CDP event bucketing and 503/403 exemptions, port of smoke_events.py.

use serde_json::{json, Value};

pub(crate) fn url_path(url: &str) -> String {
    let without_scheme = match url.split_once("://") {
        Some((_, rest)) => match rest.find('/') {
            Some(index) => &rest[index..],
            None => "",
        },
        None => url,
    };
    let without_query = without_scheme
        .split(['?', '#'])
        .next()
        .unwrap_or(without_scheme);
    without_query.to_string()
}

pub(crate) fn normalize(url: &str) -> String {
    let path = url_path(url);
    if path.is_empty() {
        "/".to_string()
    } else {
        path
    }
}

pub(crate) fn allowed_path(url: &str, prefixes: &[String]) -> bool {
    let path = url_path(url);
    prefixes.iter().any(|prefix| path.starts_with(prefix))
}

pub(crate) fn allowed_cross_owner_403(url: &str, prefixes: &[String]) -> bool {
    let path = url_path(url);
    prefixes.iter().any(|prefix| {
        path.starts_with(prefix)
            && if prefix.starts_with("/api/vibe/") {
                path.contains("/files")
            } else {
                true
            }
    })
}

fn python_str(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn or_empty_str(value: Option<&Value>) -> String {
    match value {
        Some(value) if crate::cdp::truthy(value) => python_str(value),
        _ => String::new(),
    }
}

pub(crate) fn console_text(params: &Value) -> String {
    let mut parts = Vec::new();
    if let Some(args) = params.get("args").and_then(Value::as_array) {
        for argument in args {
            match argument.get("value") {
                Some(value) if !value.is_null() => parts.push(python_str(value)),
                _ => {
                    parts.push(or_empty_str(argument.get("description")));
                }
            }
        }
    }
    let joined = parts.join(" ");
    joined.chars().take(500).collect()
}

pub(crate) fn stack_url(params: &Value) -> String {
    params
        .get("stackTrace")
        .and_then(|trace| trace.get("callFrames"))
        .and_then(Value::as_array)
        .and_then(|frames| frames.first())
        .and_then(|frame| frame.get("url"))
        .map(|value| or_empty_str(Some(value)))
        .unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ResponseEvent {
    pub url: String,
    pub status: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ConsoleEntry {
    pub source: String,
    pub text: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RequestNote {
    pub url: String,
    pub auth: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Note {
    pub source: String,
    pub text: String,
}

#[derive(Default)]
pub(crate) struct Buckets {
    pub responses: Vec<ResponseEvent>,
    pub console: Vec<ConsoleEntry>,
    pub recent: Vec<RequestNote>,
    pub allowed: Vec<Note>,
}

impl Buckets {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn reset(&mut self) {
        self.responses.clear();
        self.console.clear();
        self.recent.clear();
    }

    pub(crate) fn absorb(&mut self, events: &[Value]) {
        for event in events {
            let method = event.get("method").and_then(Value::as_str).unwrap_or("");
            let params = event
                .get("params")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match method {
                "Network.responseReceived" => {
                    let response = params.get("response").cloned().unwrap_or_else(|| json!({}));
                    self.responses.push(ResponseEvent {
                        url: or_empty_str(response.get("url")),
                        status: response.get("status").and_then(Value::as_i64),
                    });
                }
                "Network.requestWillBeSent" => {
                    let request = params.get("request").cloned().unwrap_or_else(|| json!({}));
                    let has_auth = request
                        .get("headers")
                        .and_then(Value::as_object)
                        .map(|headers| {
                            headers
                                .keys()
                                .any(|key| key.to_ascii_lowercase() == "authorization")
                        })
                        .unwrap_or(false);
                    self.recent.push(RequestNote {
                        url: or_empty_str(request.get("url")),
                        auth: if has_auth { "yes" } else { "no" }.to_string(),
                    });
                    if self.recent.len() > 5 {
                        let excess = self.recent.len() - 5;
                        self.recent.drain(..excess);
                    }
                }
                "Runtime.consoleAPICalled" => {
                    let kind = params.get("type").and_then(Value::as_str).unwrap_or("");
                    if kind == "error" || kind == "warning" {
                        self.console.push(ConsoleEntry {
                            source: format!("console.{kind}"),
                            text: console_text(&params),
                            url: stack_url(&params),
                        });
                    }
                }
                "Runtime.exceptionThrown" => {
                    let details = params
                        .get("exceptionDetails")
                        .cloned()
                        .unwrap_or_else(|| json!({}));
                    let exception = details.get("exception");
                    let text = exception
                        .and_then(|value| value.get("description"))
                        .and_then(Value::as_str)
                        .or_else(|| details.get("text").and_then(Value::as_str))
                        .unwrap_or("exception");
                    self.console.push(ConsoleEntry {
                        source: "pageerror".to_string(),
                        text: text.chars().take(500).collect(),
                        url: or_empty_str(details.get("url")),
                    });
                }
                "Log.entryAdded" => {
                    let entry = params.get("entry").cloned().unwrap_or_else(|| json!({}));
                    let level = entry.get("level").and_then(Value::as_str).unwrap_or("");
                    if level == "error" || level == "warning" {
                        self.console.push(ConsoleEntry {
                            source: format!("console.{level}"),
                            text: entry
                                .get("text")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .chars()
                                .take(500)
                                .collect(),
                            url: or_empty_str(entry.get("url")),
                        });
                    }
                }
                _ => {}
            }
        }
    }

    pub(crate) fn not_found(&self, classify: fn(&[String]) -> Vec<String>) -> Vec<String> {
        let urls: Vec<String> = self
            .responses
            .iter()
            .filter(|item| item.status == Some(404))
            .map(|item| item.url.clone())
            .collect();
        classify(&urls)
    }

    pub(crate) fn forbidden(&self) -> Vec<String> {
        self.responses
            .iter()
            .filter(|item| item.status == Some(403))
            .map(|item| item.url.clone())
            .collect()
    }

    pub(crate) fn take_console(&mut self) -> Vec<ConsoleEntry> {
        std::mem::take(&mut self.console)
    }

    pub(crate) fn split_503(&mut self, prefixes: &[String]) {
        if prefixes.is_empty() {
            return;
        }
        let urls: Vec<String> = self
            .responses
            .iter()
            .filter(|item| item.status == Some(503))
            .map(|item| item.url.clone())
            .collect();
        if urls.is_empty() || !urls.iter().all(|url| allowed_path(url, prefixes)) {
            return;
        }
        self.responses.retain(|item| item.status != Some(503));
        let mut kept = Vec::new();
        for item in self.console.drain(..) {
            if !item.text.contains("503") {
                kept.push(item);
                continue;
            }
            let location = item.url.clone();
            if !location.is_empty() && !allowed_path(&location, prefixes) {
                kept.push(item);
                continue;
            }
            self.allowed.push(Note {
                source: "console.503 (allowed by GB_SMOKE_ALLOW_503)".to_string(),
                text: if location.is_empty() {
                    "console.503 (browser did not expose a URL)".to_string()
                } else {
                    location
                },
            });
        }
        self.console = kept;
        for url in urls {
            self.allowed.push(Note {
                source: "http.503 (allowed by GB_SMOKE_ALLOW_503)".to_string(),
                text: url,
            });
        }
    }

    pub(crate) fn split_403(&mut self, prefixes: &[String]) {
        let urls = self.forbidden();
        if urls.is_empty()
            || !urls
                .iter()
                .all(|url| allowed_cross_owner_403(url, prefixes))
        {
            return;
        }
        self.responses.retain(|item| item.status != Some(403));
        for url in urls {
            self.allowed.push(Note {
                source: "http.403 (allowed cross-owner scoped read)".to_string(),
                text: url,
            });
        }
        self.console.retain(|item| !item.text.contains("403"));
    }
}

pub(crate) fn run(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") || args.is_empty() {
        println!("smoke_events: CDP event bucketing library used by app-404-smoke");
        println!("usage: suite-tools smoke_events [--self-test]");
        return 0;
    }
    if args.iter().any(|arg| arg == "--self-test") {
        let prefixes = vec!["/api/drive/".to_string()];
        if !allowed_path("https://host/api/drive/x?y=1", &prefixes)
            || allowed_path("https://host/api/drivex", &prefixes)
        {
            eprintln!("SELFTEST FAIL: allowed_path");
            return 1;
        }
        let vibe = vec!["/api/vibe/projects/".to_string()];
        if !allowed_cross_owner_403("https://host/api/vibe/projects/1/files/a", &vibe)
            || allowed_cross_owner_403("https://host/api/vibe/projects/1", &vibe)
        {
            eprintln!("SELFTEST FAIL: allowed_cross_owner_403");
            return 1;
        }
        let mut buckets = Buckets::new();
        buckets.absorb(&[
            json!({"method":"Network.responseReceived","params":{"response":{"url":"https://host/api/drive/x","status":503}}}),
            json!({"method":"Runtime.consoleAPICalled","params":{"type":"error","args":[{"value":"503"}]}}),
        ]);
        let allow = vec!["/api/drive/".to_string()];
        buckets.split_503(&allow);
        if !buckets.responses.is_empty() || buckets.allowed.len() != 2 {
            eprintln!("SELFTEST FAIL: 503 split");
            return 1;
        }
        println!("SELFTEST PASS: smoke_events bucketing/exemptions OK");
        return 0;
    }
    eprintln!("smoke_events: unrecognized arguments");
    2
}
