//! Deterministic offline model fixture for #4456 agent-loop regressions.
//!
//! A tiny loopback HTTP server speaks the OpenAI wire shape used by
//! `AgentLoop`: planner calls get an empty plan, main loop turns replay a
//! scripted list of canonical tool-call/prose responses, and workspace-review
//! calls answer `VERIFIED`. No live provider or browser is involved.

use super::*;
use crate::api::test_support::TestState;
use crate::types::VibeRunConfig;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};
use uuid::Uuid;

pub(super) fn tool_call_response(tool_name: &str, arguments: Value) -> String {
    json!({
        "tool_calls": [{ "tool_name": tool_name, "arguments": arguments }]
    })
    .to_string()
}

pub(super) type MainHook = Box<dyn FnMut(usize) + Send>;

#[derive(Debug, Clone, Copy)]
pub(super) struct FakeModelCounts {
    pub(super) main_calls: usize,
    pub(super) planner_calls: usize,
    pub(super) verify_calls: usize,
    pub(super) pending_main_responses: usize,
}

pub(super) struct FixtureOutcome {
    pub(super) run: VibeRun,
    pub(super) state: std::sync::Arc<TestState>,
    pub(super) telemetry: std::sync::Arc<VibeTelemetry>,
    pub(super) counts: FakeModelCounts,
    pub(super) elapsed_ms: u64,
}

struct FakeModelInner {
    main_responses: VecDeque<String>,
    planner_response: String,
    verify_response: Option<String>,
    on_main: Option<MainHook>,
    main_calls: usize,
    planner_calls: usize,
    verify_calls: usize,
}

impl FakeModelInner {
    fn completion(content: &str) -> String {
        json!({
            "choices": [{ "message": { "role": "assistant", "content": content } }],
            "usage": { "prompt_tokens": 10, "completion_tokens": 5 }
        })
        .to_string()
    }

    fn respond(&mut self, body: &Value) -> Option<String> {
        let has_tools = body
            .get("tools")
            .and_then(Value::as_array)
            .is_some_and(|tools| !tools.is_empty());
        let content = if has_tools {
            let call_index = self.main_calls;
            self.main_calls += 1;
            if let Some(hook) = self.on_main.as_mut() {
                hook(call_index);
            }
            self.main_responses
                .pop_front()
                .unwrap_or_else(|| "The requested work is complete.".to_string())
        } else if body.to_string().contains("You decompose an intent") {
            self.planner_calls += 1;
            self.planner_response.clone()
        } else {
            self.verify_calls += 1;
            self.verify_response.clone()?
        };
        Some(Self::completion(&content))
    }
}

struct FakeModelServer {
    addr: SocketAddr,
    state: std::sync::Arc<Mutex<FakeModelInner>>,
    stop: std::sync::Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl FakeModelServer {
    fn start(main_responses: Vec<String>, on_main: Option<MainHook>, review: Option<&str>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind fake model listener");
        if let Err(error) = listener.set_nonblocking(true) {
            panic!("fake model listener nonblocking: {error}");
        }
        let addr = listener.local_addr().expect("fake model local address");
        let state = std::sync::Arc::new(Mutex::new(FakeModelInner {
            main_responses: VecDeque::from(main_responses),
            planner_response: "[]".to_string(),
            verify_response: review.map(str::to_owned),
            on_main,
            main_calls: 0,
            planner_calls: 0,
            verify_calls: 0,
        }));
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let state_for_thread = std::sync::Arc::clone(&state);
        let stop_for_thread = std::sync::Arc::clone(&stop);
        let handle = thread::spawn(move || {
            while !stop_for_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let body = match read_request_body(&mut stream) {
                            Ok(body) => body,
                            Err(_) => continue,
                        };
                        let request: Value =
                            serde_json::from_slice(&body).unwrap_or(Value::Null);
                        let response = match state_for_thread.lock() {
                            Ok(mut inner) => inner.respond(&request),
                            Err(_) => None,
                        };
                        let (status, response) = match response {
                            Some(body) => ("200 OK", body),
                            None => ("503 Service Unavailable", "{}".to_string()),
                        };
                        let header = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            response.len()
                        );
                        let _ = stream.write_all(header.as_bytes());
                        let _ = stream.write_all(response.as_bytes());
                        let _ = stream.flush();
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            addr,
            state,
            stop,
            handle: Some(handle),
        }
    }

    fn url(&self) -> String {
        format!("http://{}/v1/chat/completions", self.addr)
    }

    fn counts(&self) -> FakeModelCounts {
        match self.state.lock() {
            Ok(inner) => FakeModelCounts {
                main_calls: inner.main_calls,
                planner_calls: inner.planner_calls,
                verify_calls: inner.verify_calls,
                pending_main_responses: inner.main_responses.len(),
            },
            Err(_) => FakeModelCounts {
                main_calls: 0,
                planner_calls: 0,
                verify_calls: 0,
                pending_main_responses: 0,
            },
        }
    }
}

impl Drop for FakeModelServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn read_request_body(stream: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut header_end = None;
    let mut content_length = 0usize;
    loop {
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if header_end.is_none() {
            if let Some(position) = find_bytes(&buffer, b"\r\n\r\n") {
                let end = position + 4;
                header_end = Some(end);
                let headers = String::from_utf8_lossy(&buffer[..end]);
                content_length = headers
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
            }
        }
        if let Some(end) = header_end {
            if buffer.len() >= end + content_length {
                return Ok(buffer[end..end + content_length].to_vec());
            }
        }
    }
    let start = header_end.unwrap_or(buffer.len());
    Ok(buffer
        .get(start..)
        .map(|slice| slice.to_vec())
        .unwrap_or_default())
}

/// Minimal offline document outline: title text and first `h1` text after
/// stripping nested tags/entities and collapsing whitespace, matching what a
/// simple browser preview exposes as `document.title` and visible heading.
pub(super) struct RenderedDocument {
    pub(super) title_count: usize,
    pub(super) title: Option<String>,
    pub(super) h1_count: usize,
    pub(super) h1: Option<String>,
}

fn decode_entities(text: &str) -> String {
    let mut decoded = text.to_string();
    for (entity, replacement) in [
        ("&nbsp;", " "),
        ("&#39;", "'"),
        ("&apos;", "'"),
        ("&quot;", "\""),
        ("&lt;", "<"),
        ("&gt;", ">"),
    ] {
        decoded = decoded.replace(entity, replacement);
    }
    decoded.replace("&amp;", "&")
}

fn element_texts(html: &str, tag: &str) -> Vec<String> {
    let pattern = format!(r"(?is)<{tag}(?:\s[^>]*)?>(.*?)</{tag}>");
    let Ok(element) = regex::Regex::new(&pattern) else {
        return Vec::new();
    };
    let Ok(tags) = regex::Regex::new(r"(?s)<[^>]*>") else {
        return Vec::new();
    };
    element
        .captures_iter(html)
        .map(|captures| {
            let raw = captures.get(1).map(|value| value.as_str()).unwrap_or("");
            let stripped = tags.replace_all(raw, "");
            decode_entities(&stripped)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

pub(super) fn render_document(html: &str) -> RenderedDocument {
    let titles = element_texts(html, "title");
    let headings = element_texts(html, "h1");
    RenderedDocument {
        title_count: titles.len(),
        title: titles.into_iter().next(),
        h1_count: headings.len(),
        h1: headings.into_iter().next(),
    }
}

pub(super) async fn run_fixture(
    project: &str,
    intent: &str,
    main_responses: Vec<String>,
    on_main: Option<MainHook>,
) -> FixtureOutcome {
    run_fixture_with_state(
        project, intent, main_responses, on_main, std::sync::Arc::new(TestState::new()),
    ).await
}

pub(super) async fn run_fixture_with_state(
    project: &str,
    intent: &str,
    main_responses: Vec<String>,
    on_main: Option<MainHook>,
    state: std::sync::Arc<TestState>,
) -> FixtureOutcome {
    run_fixture_with_review(project, intent, main_responses, on_main, state, Some("VERIFIED")).await
}

pub(super) async fn run_fixture_with_review(
    project: &str,
    intent: &str,
    main_responses: Vec<String>,
    on_main: Option<MainHook>,
    state: std::sync::Arc<TestState>,
    review: Option<&str>,
) -> FixtureOutcome {
    let server = FakeModelServer::start(main_responses, on_main, review);
    let config = VibeRunConfig {
        llm_url: Some(server.url()),
        llm_key: Some("fixture-key".to_string()),
        model: Some("fixture-model".to_string()),
        project_name: Some(project.to_string()),
        project_id: None,
        max_tool_calls: 12,
        timeout_seconds: 300,
        auto_approve: true,
        ..VibeRunConfig::default()
    };
    let registry = std::sync::Arc::new(crate::tool_executor::ToolRegistry::new());
    let executor = std::sync::Arc::new(crate::tool_executor::VibeToolExecutor::new(registry));
    let telemetry = std::sync::Arc::new(VibeTelemetry::new());
    let state_dyn: std::sync::Arc<dyn VibeState> = state.clone();
    let agent = AgentLoop::new(
        std::sync::Arc::new(VibePromptManager::new()),
        executor,
        std::sync::Arc::clone(&telemetry),
        state_dyn,
    );
    let mut run = VibeRun::new(
        Uuid::nil(),
        Uuid::nil(),
        Uuid::nil(),
        intent.to_string(),
        config,
    );
    let started = Instant::now();
    agent.execute_run(&mut run).await;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let counts = server.counts();
    FixtureOutcome {
        run,
        state,
        telemetry,
        counts,
        elapsed_ms,
    }
}
