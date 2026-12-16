use super::util::{env_or, json_truthy, make_temp_dir, now_secs, py_str, run_capture};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::net::TcpListener;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::thread;

#[path = "mock_llm_server.rs"]
mod server;

const ATTACH_REPLY: &str = "Here is the generated file: [sample.docx](vmfile:output/sample.docx)";
const STEERING_REPLY: &str = "DONE - steering applied.";

#[derive(Clone)]
struct Config {
    host: String,
    port: u16,
    model: String,
    mode: String,
    tool: String,
    pdf_command: String,
    pdf_report: String,
    default_reply: String,
    log_path: String,
}

impl Config {
    fn from_env() -> Result<Self, String> {
        let port_text = env_or("MOCK_PORT", "8090");
        let port = port_text
            .parse::<u16>()
            .map_err(|error| format!("invalid MOCK_PORT {port_text}: {error}"))?;
        let pdf_command = env_or(
            "MOCK_PDF_COMMAND",
            "printf '%s\\n' '%PDF-1.4' '1 0 obj' '<</Type/Catalog/Pages 2 0 R>>' 'endobj' \
             '2 0 obj' '<</Type/Pages/Kids[3 0 R]/Count 1>>' 'endobj' \
             '3 0 obj' '<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 144]/Contents 4 0 R>>' 'endobj' \
             '4 0 obj' '<</Length 44>>' 'stream' 'BT /F1 12 Tf 20 100 Td (Brazil) Tj ET' 'endstream' 'endobj' \
             'trailer' '<</Root 1 0 R>>' '%%EOF' > brazil.pdf && test -s brazil.pdf",
        );
        Ok(Self {
            host: env_or("MOCK_HOST", "127.0.0.1"),
            port,
            model: env_or("MOCK_MODEL", "mock-gpt"),
            mode: env_or("MOCK_MODE", "answer"),
            tool: env_or("MOCK_TOOL", "drive_fetch"),
            pdf_command,
            pdf_report: env_or(
                "MOCK_PDF_REPORT",
                "Created `brazil.pdf` in your workspace: [brazil.pdf](vmfile:brazil.pdf)",
            ),
            default_reply: env_or("MOCK_REPLY", "Hello from mock LLM."),
            log_path: env_or("MOCK_LOG", "").trim().to_string(),
        })
    }
}

struct State {
    inner: Mutex<Map<String, Value>>,
}

impl State {
    fn new() -> Self {
        let mut inner = Map::new();
        for key in [
            "requests",
            "chat_requests",
            "embedding_requests",
            "stream_requests",
            "non_stream_requests",
            "errors",
        ] {
            inner.insert(key.to_string(), Value::from(0));
        }
        inner.insert("started_at".to_string(), Value::from(now_secs()));
        Self {
            inner: Mutex::new(inner),
        }
    }

    fn inc(&self, key: &str, amount: i64) {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let current = guard
            .get(key)
            .and_then(Value::as_i64)
            .unwrap_or(0);
        guard.insert(key.to_string(), Value::from(current + amount));
    }

    fn snapshot(&self) -> Map<String, Value> {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.clone()
    }
}

fn write_log(config: &Config, line: &str) {
    let message = line.trim_end();
    eprintln!("{message}");
    if !config.log_path.is_empty() {
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&config.log_path)
        {
            let _ = writeln!(file, "{message}");
        }
    }
}

fn normalize_path(target: &str) -> String {
    let mut path = target.split('?').next().unwrap_or("");
    if path.is_empty() {
        path = "/";
    }
    let mut normalized = path.to_string();
    if normalized.len() > 1 && normalized.ends_with('/') {
        normalized.pop();
    }
    normalized
}

fn user_text(messages: &Value) -> String {
    let Some(items) = messages.as_array() else {
        return String::new();
    };
    for item in items.iter().rev() {
        let Some(object) = item.as_object() else {
            continue;
        };
        if object.get("role").and_then(Value::as_str) != Some("user") {
            continue;
        }
        let content = object.get("content");
        if let Some(Value::String(text)) = content {
            return text.clone();
        }
        if let Some(Value::Array(parts)) = content {
            let mut out = String::new();
            for part in parts {
                if let Some(part_object) = part.as_object() {
                    if part_object.get("type").and_then(Value::as_str) == Some("text") {
                        if let Some(text) = part_object.get("text").and_then(Value::as_str) {
                            out.push_str(text);
                        }
                    } else if let Some(text) =
                        part_object.get("text").and_then(Value::as_str)
                    {
                        out.push_str(text);
                    }
                } else if let Some(text) = part.as_str() {
                    out.push_str(text);
                }
            }
            return out;
        }
        return match content {
            Some(value) if json_truthy(value) => py_str(value),
            _ => String::new(),
        };
    }
    String::new()
}

fn vm_pdf_decision(body: &Value, config: &Config) -> (String, String) {
    let tools_empty = match body.get("tools") {
        Some(value) if json_truthy(value) => false,
        _ => true,
    };
    if tools_empty {
        return ("text".to_string(), "ok".to_string());
    }
    let messages = body
        .get("messages")
        .cloned()
        .unwrap_or_else(|| Value::Array(Vec::new()));
    let serialized = serde_json::to_string(&messages).unwrap_or_default();
    if serialized.contains("__tool_call__") {
        return ("text".to_string(), config.pdf_report.clone());
    }
    let arguments = serde_json::to_string(&json!({"command": config.pdf_command}))
        .unwrap_or_else(|_| "{}".to_string());
    let escaped_arguments =
        serde_json::to_string(&arguments).unwrap_or_else(|_| "\"{}\"".to_string());
    let call = format!(
        "{{\"__tool_call__\":true,\"name\":\"terminal_run\",\"arguments\":{escaped_arguments}}}"
    );
    ("text".to_string(), call)
}

fn reply_for(user_text: &str, digest: &str, config: &Config) -> String {
    if user_text.contains("ATTACH-TEST") {
        return ATTACH_REPLY.to_string();
    }
    if user_text.contains("[Steering]") {
        return STEERING_REPLY.to_string();
    }
    if !config.default_reply.is_empty() {
        return config.default_reply.clone();
    }
    format!("MOCK-OK {digest}")
}

fn self_test(config: &Config) -> i32 {
    let steps: Vec<(Value, &str, &str)> = vec![
        (
            json!({"messages": [{"role": "user", "content": "make me a pdf of brazil"}]}),
            "text",
            "ok",
        ),
        (
            json!({
                "tools": [{"type": "function", "function": {"name": "terminal_run"}}],
                "messages": [{"role": "user", "content": "make me a pdf of brazil"}],
            }),
            "text",
            "__tool_call__",
        ),
        (
            json!({
                "tools": [{"type": "function", "function": {"name": "terminal_run"}}],
                "messages": [
                    {"role": "user", "content": "make me a pdf of brazil"},
                    {"role": "assistant", "content": "{\"__tool_call__\": true, \"name\": \"terminal_run\"}"},
                    {"role": "user", "content": "exit code: 0"},
                ],
            }),
            "text",
            config.pdf_report.as_str(),
        ),
    ];
    for (body, want_kind, want_value) in steps {
        let (kind, value) = vm_pdf_decision(&body, config);
        let mut expected = want_value.to_string();
        if want_kind == "text" && want_value == "__tool_call__" {
            let parsed = match serde_json::from_str::<Value>(&value) {
                Ok(parsed) => parsed,
                Err(_) => {
                    let preview: String = value.chars().take(80).collect();
                    println!("SELFTEST FAIL: the tool turn is not JSON: {preview}");
                    return 1;
                }
            };
            if parsed.get("name").and_then(Value::as_str) != Some("terminal_run")
                || parsed.get("__tool_call__").is_none()
            {
                println!("SELFTEST FAIL: not a terminal_run call: {parsed}");
                return 1;
            }
            expected = value.clone();
        }
        if (kind.as_str(), value.as_str()) != (want_kind, expected.as_str()) {
            println!(
                "SELFTEST FAIL: {} -> {kind:?}, wanted {want_kind:?}",
                body
            );
            return 1;
        }
    }
    if !config.pdf_command.contains("brazil.pdf") || !config.pdf_report.contains(".pdf") {
        println!("SELFTEST FAIL: the command or the report does not name the file");
        return 1;
    }
    let workdir = match make_temp_dir("mock-llm-selftest-") {
        Ok(path) => path,
        Err(error) => {
            println!("SELFTEST FAIL: cannot create temp dir: {error}");
            return 1;
        }
    };
    let args = vec!["-lc".to_string(), config.pdf_command.clone()];
    let run = run_capture(
        "bash",
        &args,
        Some(workdir.as_path()),
        &HashMap::new(),
        Some(60),
    );
    let result = match run {
        Ok(capture) => {
            if capture.code != Some(0) {
                let stderr: String = capture.stderr.chars().take(200).collect();
                println!(
                    "SELFTEST FAIL: command exit {}: {stderr}",
                    capture.code.unwrap_or(-1)
                );
                fs_cleanup(&workdir);
                return 1;
            }
            let written = workdir.join("brazil.pdf");
            if !written.is_file() {
                println!("SELFTEST FAIL: the command wrote no brazil.pdf");
                fs_cleanup(&workdir);
                return 1;
            }
            match std::fs::read(&written) {
                Ok(payload) => {
                    if !payload.starts_with(b"%PDF-") || payload.len() < 200 {
                        println!(
                            "SELFTEST FAIL: not a PDF the UAT accepts ({} bytes)",
                            payload.len()
                        );
                        1
                    } else {
                        println!("SELFTEST PASS: vm_pdf decision + a real PDF from the scripted command");
                        0
                    }
                }
                Err(error) => {
                    println!("SELFTEST FAIL: cannot read brazil.pdf: {error}");
                    1
                }
            }
        }
        Err(error) => {
            println!("SELFTEST FAIL: cannot run command: {error}");
            1
        }
    };
    fs_cleanup(&workdir);
    result
}

fn fs_cleanup(path: &std::path::Path) {
    let _ = std::fs::remove_dir_all(path);
}

pub fn main(args: &[String]) -> ExitCode {
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("mock_llm: {error}");
            return ExitCode::FAILURE;
        }
    };
    if args.iter().any(|arg| arg == "--self-test") {
        let code = self_test(&config);
        return ExitCode::from(code as u8);
    }
    let state = Arc::new(State::new());
    let address = format!("{}:{}", config.host, config.port);
    let listener = match TcpListener::bind(&address) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("mock_llm: cannot bind {address}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let config = Arc::new(config);
    write_log(
        &config,
        &format!(
            "mock listening on http://{}:{}/v1 mode={} model={}",
            config.host, config.port, config.mode, config.model
        ),
    );
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                let config = Arc::clone(&config);
                let state = Arc::clone(&state);
                thread::spawn(move || server::handle_connection(stream, config, state));
            }
            Err(_) => thread::sleep(std::time::Duration::from_millis(10)),
        }
    }
}
