//! Rust offline regression for #4461 (terminal structured state / reconnect).
//!
//! The JavaScript client and botserver terminal route are pinned by source
//! contracts, and a small protocol model exercises the captured failure
//! sequence (transport open, immediate exit before/after subscription, error
//! frame, bounded reconnect, stale generation and locale coverage) without a
//! browser, server, Node or Python process.

#[cfg(test)]
mod issue_4461 {
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botui/ui/suite").is_dir() {
            return root;
        }
    }
    let mut current = match std::env::current_dir() {
        Ok(path) => path,
        Err(_) => PathBuf::from("."),
    };
    loop {
        if current.join("botui/ui/suite").is_dir() {
            return current;
        }
        let parent = current.parent().map(|p| p.to_path_buf());
        match parent {
            Some(path) => current = path,
            None => return PathBuf::from("."),
        }
    }
}

fn read(rel: &str) -> String {
    match fs::read_to_string(repo_root().join(rel)) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{rel}: {error}");
            String::new()
        }
    }
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let from = match text.find(start) {
        Some(index) => index + start.len(),
        None => {
            assert!(false, "missing marker {start}");
            return "";
        }
    };
    match text[from..].find(end) {
        Some(length) => &text[from..from + length],
        None => {
            assert!(false, "missing end marker {end}");
            ""
        }
    }
}

const LOCALES: &[&str] = &["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

#[test]
fn issue_4461_client_waits_for_structured_ready_and_handles_errors() {
    let source = read("botui/ui/suite/js/terminal-session.js");
    let open = between(&source, "ws.onopen = function", "ws.onmessage = function");
    assert!(
        !open.contains("tab.state = \"connected\"") && !open.contains("disableStdin = false"),
        "transport open must not announce success or enable input"
    );
    for needle in [
        "message.type === \"state\"",
        "stateName === \"ready\"",
        "stateName === \"exited\"",
        "message.type === \"error\"",
        "message.code || message.reason || message.error",
        "disableStdin = true",
        "tab.preReady = []",
        "releaseTabSession(tab)",
    ] {
        assert!(source.contains(needle), "terminal-session.js must contain {needle}");
    }
    let onmessage = between(&source, "ws.onmessage = function", "ws.onerror = function");
    assert!(
        onmessage.contains("failTab(tab, app")
            && onmessage.contains("stateName === \"error\"")
            && onmessage.contains("message.type === \"error\""),
        "structured error frames must move the tab out of connected"
    );
    assert!(
        !source.contains("Instance not found") && !source.contains("instance not found"),
        "the client must not parse localized terminal output text"
    );
    let failure = between(&source, "function failureMessage", "function authHeaders");
    assert!(
        failure.contains("terminal-shell-attach-failed")
            && failure.contains("terminal-shell-exited")
            && failure.contains("terminal-vm-unavailable"),
        "structured exit/attach/vm states map to localized messages"
    );
    let fail_tab = between(&source, "function failTab", "function queueOutput");
    assert!(
        fail_tab.contains("if (tab.failureShown) return;"),
        "a failed attempt renders a single actionable error"
    );
}

#[test]
fn issue_4461_reconnect_checks_vm_bounds_retries_and_releases_session() {
    let session = read("botui/ui/suite/js/terminal-session.js");
    let terminal = read("botui/ui/suite/js/terminal.js");
    let standalone = between(&session, "async function resolveStandaloneContainer", "async function createSession");
    assert!(
        !standalone.contains("app.container"),
        "reconnect must resolve the current VM instead of reusing a cached container"
    );
    let create = between(&session, "async function createSession", "async function connect");
    assert!(
        !create.contains("attempts = 0") && session.contains("tab.attempts < 5"),
        "short-lived socket opens must not reset the retry budget"
    );
    assert!(
        session.contains("/api/terminal/kill") && terminal.contains("GBTerminalSession.release"),
        "old sessions are released on disconnect, reconnect and tab disposal"
    );
    assert!(
        session.contains("function isLive") && session.contains("if (!isLive(generation, tab, app)) return;"),
        "expired sockets cannot repaint a newer tab generation"
    );
    let reconnect = between(&terminal, "reconnect: function", "clear: function");
    assert!(
        reconnect.contains("disableStdin = true") && !reconnect.contains("disableStdin = false"),
        "reconnect keeps input disabled until the shell is ready"
    );
    let onclose = between(&session, "ws.onclose = function", "async function connect");
    assert!(
        onclose.contains("tab.intentional") && onclose.contains("tab.failureShown"),
        "intentional disconnect and terminal failure stop auto retry"
    );
}

#[test]
fn issue_4461_server_propagates_real_exit_and_structured_state() {
    let session = read("botserver/src/api/terminal/session.rs");
    let handlers = read("botserver/src/api/terminal/routes/handlers.rs");
    let manager = read("botserver/src/api/terminal/manager.rs");
    assert!(
        session.contains("child.wait()") && !session.contains("*exit = Some(0)"),
        "reader must wait for the real child exit instead of defaulting to zero"
    );
    for needle in ["TerminalExit", "TerminalEvent::Exited", "exit_code", "attach_failed", "process_exited"] {
        assert!(session.contains(needle), "session.rs must contain {needle}");
    }
    let subscribe = handlers.find("session.events.subscribe()").unwrap_or(usize::MAX);
    let outcome = handlers.find("session.exit_outcome()").unwrap_or(0);
    let ready = handlers.find("\"state\": \"ready\"").unwrap_or(0);
    assert!(
        subscribe < outcome && outcome < ready,
        "socket loop must subscribe before checking an exit that precedes attachment"
    );
    assert!(
        handlers.contains("\"state\": \"exited\"")
            && handlers.contains("\"exit_code\": exit.code")
            && handlers.contains("\"state\": \"unavailable\"")
            && handlers.contains("\"code\": \"vm_unavailable\""),
        "process exit, failed attach and unavailable VM travel as structured state frames"
    );
    assert!(
        !handlers.contains("\"type\": \"output\", \"data\": error"),
        "unavailable VM error must not be sent as terminal output"
    );
    assert!(
        manager.contains("record_exit(TerminalExit") && manager.contains("remove(id)"),
        "killing an old session records its exit and releases the registry entry"
    );
}

#[test]
fn issue_4461_locales_cover_terminal_state_strings() {
    let keys = [
        "terminal-shell-attach-failed",
        "terminal-shell-exited",
        "terminal-vm-unavailable",
        "terminal-context-no-vm",
        "terminal-context-vm-failed",
        "terminal-context-vm-stopped",
        "terminal-context-vm-not-running",
        "terminal-context-forbidden",
        "terminal-context-lookup-failed",
    ];
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-system.ftl"));
        for key in keys {
            assert!(
                catalog.lines().any(|line| line.starts_with(&format!("{key} ="))),
                "{locale} catalog is missing {key}"
            );
        }
    }
}

#[derive(Clone)]
struct ModelTab {
    state: String,
    disable_stdin: bool,
    attempts: usize,
    intentional: bool,
    failure_shown: bool,
    connected_shown: bool,
    pre_ready: Vec<String>,
    lines: Vec<String>,
    session_id: Option<String>,
    generation: u64,
}

impl ModelTab {
    fn new(generation: u64) -> Self {
        Self {
            state: "connecting".to_string(),
            disable_stdin: true,
            attempts: 0,
            intentional: false,
            failure_shown: false,
            connected_shown: false,
            pre_ready: Vec::new(),
            lines: Vec::new(),
            session_id: Some("old-session".to_string()),
            generation,
        }
    }

    fn fail(&mut self, state: &str, line: &str) {
        if self.failure_shown {
            return;
        }
        self.failure_shown = true;
        self.state = state.to_string();
        self.intentional = true;
        self.disable_stdin = true;
        self.pre_ready.clear();
        self.session_id = None;
        self.lines.push(line.to_string());
    }

    fn deliver(&mut self, generation: u64, raw: &str) {
        if generation != self.generation {
            return;
        }
        let message: Value = match serde_json::from_str(raw) {
            Ok(value) => value,
            Err(_) => {
                if self.state == "connected" {
                    self.lines.push(raw.to_string());
                } else {
                    self.pre_ready.push(raw.to_string());
                }
                return;
            }
        };
        match message["type"].as_str().unwrap_or("") {
            "state" => match message["state"].as_str().unwrap_or("") {
                "ready" => {
                    if self.failure_shown {
                        return;
                    }
                    self.state = "connected".to_string();
                    self.disable_stdin = false;
                    if !self.connected_shown {
                        self.connected_shown = true;
                        self.lines.push("Connected to VM terminal".to_string());
                    }
                    self.lines.append(&mut self.pre_ready);
                }
                "exited" => {
                    let ok = message["ok"].as_bool() == Some(true)
                        || message["exit_code"].as_i64() == Some(0);
                    if ok {
                        self.failure_shown = true;
                        self.state = "disconnected".to_string();
                        self.intentional = true;
                        self.disable_stdin = true;
                        self.lines.push("Disconnected.".to_string());
                    } else {
                        self.fail("error", "Could not attach to the VM shell (exit code 1). Use Run to start the VM, then choose Reconnect.");
                    }
                }
                "error" | "unavailable" => {
                    let code = message["code"].as_str().unwrap_or("");
                    let line = if code == "vm_unavailable" {
                        "The workspace VM is unavailable. Use Run to start it, then choose Reconnect."
                    } else {
                        "Could not attach to the VM shell (exit code 1). Use Run to start the VM, then choose Reconnect."
                    };
                    self.fail(if code == "vm_unavailable" { "unavailable" } else { "error" }, line);
                }
                _ => {}
            },
            "error" => {
                let line = match message["message"].as_str() {
                    Some(detail) => format!("Error: {detail}"),
                    None => "Connection error.".to_string(),
                };
                self.fail("error", &line);
            }
            _ => {
                let output = message["data"].as_str().unwrap_or("").to_string();
                if self.state == "connected" {
                    self.lines.push(output);
                } else {
                    self.pre_ready.push(output);
                }
            }
        }
    }

    fn socket_open(&mut self) {
        // Transport open alone changes neither state nor stdin nor attempts.
    }

    fn socket_closed(&mut self) -> Option<u64> {
        if self.intentional || self.failure_shown {
            return None;
        }
        self.disable_stdin = true;
        if self.attempts < 5 {
            self.attempts += 1;
            self.state = "connecting".to_string();
            let generation = self.generation + 1;
            self.generation = generation;
            Some(generation)
        } else {
            self.failure_shown = true;
            self.state = "disconnected".to_string();
            self.lines.push("Disconnected.".to_string());
            None
        }
    }
}

#[test]
fn issue_4461_fixture_exit_before_ready_is_single_error_and_stops_retry() {
    // Transport opens, the process exits immediately before subscription: raw
    // output is buffered then discarded; one actionable error remains.
    let mut tab = ModelTab::new(1);
    tab.socket_open();
    tab.deliver(1, r#"{"type":"output","data":"Error: Instance not found\r\n"}"#);
    tab.deliver(1, r#"{"type":"state","state":"exited","exit_code":1,"ok":false,"reason":"attach_failed"}"#);
    assert_eq!(tab.state, "error", "tab colour/status becomes Error");
    assert!(tab.disable_stdin, "input stays disabled");
    assert_eq!(tab.lines.len(), 1, "exactly one actionable error is printed");
    assert!(tab.lines[0].contains("Could not attach to the VM shell"));
    assert!(tab.lines.iter().all(|line| !line.contains("Connected")));
    assert_eq!(tab.session_id, None, "failed session is released");
    assert_eq!(tab.socket_closed(), None, "failed shell does not auto-retry");

    // Isolated control: a structured error frame after a forced connected
    // state still transitions away from green Connected and disables input.
    let mut control = ModelTab::new(2);
    control.state = "connected".to_string();
    control.disable_stdin = false;
    control.deliver(2, r#"{"type":"error","message":"Instance not found"}"#);
    assert_eq!(control.state, "error");
    assert!(control.disable_stdin);

    // Exit after a ready shell also leaves the connected state.
    let mut live = ModelTab::new(3);
    live.deliver(3, r#"{"type":"state","state":"ready","container":"app-dev"}"#);
    assert_eq!(live.state, "connected");
    live.deliver(3, r#"{"type":"state","state":"exited","exit_code":1,"ok":false,"reason":"attach_failed"}"#);
    assert_eq!(live.state, "error");
    assert!(live.disable_stdin);
}

#[test]
fn issue_4461_retries_are_bounded_stale_frames_ignored_and_disconnect_stops() {
    let mut tab = ModelTab::new(1);
    tab.session_id = None;
    for _ in 0..5 {
        tab.socket_open();
        let next = tab.socket_closed();
        assert!(next.is_some(), "short-lived socket keeps counting attempts");
    }
    assert_eq!(tab.attempts, 5);
    let _ = tab.socket_closed();
    assert_eq!(tab.state, "disconnected", "retry budget ends disconnected");
    assert_eq!(tab.attempts, 5, "attempts never reset on socket open");

    let mut stale = ModelTab::new(1);
    stale.generation = 2;
    stale.state = "connecting".to_string();
    stale.deliver(1, r#"{"type":"state","state":"ready"}"#);
    assert_eq!(stale.state, "connecting", "expired connection cannot repaint new tab");

    let mut intentional = ModelTab::new(1);
    intentional.intentional = true;
    assert_eq!(intentional.socket_closed(), None);
}

}

fn main() {
    println!("ui-tests-issue-4461 contains #[cfg(test)] regressions");
}
