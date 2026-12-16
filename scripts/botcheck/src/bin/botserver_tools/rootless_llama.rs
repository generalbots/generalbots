//! Rootless llama.cpp-shaped loopback fixture (`rootless_llama_server.py`).

use crate::http_server::{read_request, write_head, Request};
use crate::util::{py_display, truthy};
use serde_json::{json, Value};
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;

#[derive(Clone)]
struct Config {
    host: String,
    port: i64,
    model: String,
    alias: String,
    context: i64,
    slots: i64,
}

struct Options {
    config: Config,
    help: bool,
}

fn parse_args(argv: &[String]) -> Result<Options, String> {
    let mut config = Config {
        host: "127.0.0.1".to_string(),
        port: 18081,
        model: "/fixtures/qwen-local.gguf".to_string(),
        alias: "qwen-local".to_string(),
        context: 4096,
        slots: 2,
    };
    let mut help = false;
    let mut index = 0usize;
    while index < argv.len() {
        let (name, inline) = match argv[index].split_once('=') {
            Some((left, right)) if left.starts_with("--") => {
                (left.to_string(), Some(right.to_string()))
            }
            _ => (argv[index].clone(), None),
        };
        match name.as_str() {
            "-h" | "--help" => help = true,
            "--host" => {
                config.host = take_inline(&inline, argv, &mut index, "argument --host: expected one argument")?
            }
            "--port" => {
                let value = take_inline(&inline, argv, &mut index, "argument --port: expected one argument")?;
                config.port = parse_int("--port", &value)?;
            }
            "--model" => {
                config.model = take_inline(&inline, argv, &mut index, "argument --model: expected one argument")?
            }
            "--alias" => {
                config.alias = take_inline(&inline, argv, &mut index, "argument --alias: expected one argument")?
            }
            "--ctx-size" => {
                let value = take_inline(&inline, argv, &mut index, "argument --ctx-size: expected one argument")?;
                config.context = parse_int("--ctx-size", &value)?;
            }
            "--parallel" => {
                let value = take_inline(&inline, argv, &mut index, "argument --parallel: expected one argument")?;
                config.slots = parse_int("--parallel", &value)?;
            }
            other => return Err(format!("unrecognized arguments: {other}")),
        }
        index += 1;
    }
    Ok(Options { config, help })
}

fn take_inline(
    inline: &Option<String>,
    argv: &[String],
    index: &mut usize,
    error: &str,
) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(value.clone());
    }
    *index += 1;
    argv.get(*index)
        .cloned()
        .ok_or_else(|| error.to_string())
}

fn parse_int(name: &str, value: &str) -> Result<i64, String> {
    value
        .trim()
        .parse::<i64>()
        .map_err(|_| format!("argument {name}: invalid int value: '{value}'"))
}

fn log_line(method: &str, path: &str, status: u16) {
    println!("rootless-engine-fixture: \"{method} {path} HTTP/1.1\" {status} -");
    let _ = std::io::stdout().flush();
}

fn send_json(
    stream: &mut TcpStream,
    status: u16,
    payload: &Value,
    method: &str,
    path: &str,
) {
    let body = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    let headers = [
        ("Content-Type", "application/json; charset=utf-8".to_string()),
        ("Content-Length", body.len().to_string()),
        ("Connection", "close".to_string()),
    ];
    if write_head(stream, status, &headers).is_ok() {
        let _ = stream.write_all(body.as_bytes());
        let _ = stream.flush();
    }
    log_line(method, path, status);
}

fn message_content(message: &Value) -> String {
    match message.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(other) => py_display(other),
        None => String::new(),
    }
}

fn handle_request(config: &Config, request: Request, stream: &mut TcpStream) {
    let method = request.method.clone();
    let raw_path = request.path.clone();
    if method == "GET" {
        let path = request.route_path();
        if path == "/health" {
            send_json(stream, 200, &json!({"status": "ok"}), &method, &raw_path);
        } else if path == "/props" {
            send_json(
                stream,
                200,
                &json!({
                    "default_generation_settings": {"n_ctx": config.context, "temperature": 0.0},
                    "total_slots": config.slots,
                    "model_path": config.model,
                    "model_alias": config.alias,
                }),
                &method,
                &raw_path,
            );
        } else {
            send_json(
                stream,
                404,
                &json!({"error": "fixture endpoint not found"}),
                &method,
                &raw_path,
            );
        }
        return;
    }
    if method != "POST" {
        send_json(
            stream,
            405,
            &json!({"error": "method not allowed"}),
            &method,
            &raw_path,
        );
        return;
    }
    let request_body: Value = if request.body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&request.body) {
            Ok(value) => value,
            Err(_) => {
                send_json(
                    stream,
                    400,
                    &json!({"error": "invalid JSON request"}),
                    &method,
                    &raw_path,
                );
                return;
            }
        }
    };
    let path = request.route_path();
    if path == "/v1/chat/completions" {
        let messages = request_body
            .get("messages")
            .filter(|value| truthy(value))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let prompt = messages
            .iter()
            .rev()
            .find(|message| message.get("role").and_then(Value::as_str) == Some("user"))
            .map(message_content)
            .unwrap_or_default();
        send_json(
            stream,
            200,
            &json!({
                "id": "chatcmpl-rootless-fixture",
                "object": "chat.completion",
                "created": 0,
                "model": config.alias,
                "choices": [{
                    "index": 0,
                    "message": {"role": "assistant", "content": format!("Fixture response: {prompt}")},
                    "finish_reason": "stop",
                }],
                "usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2},
            }),
            &method,
            &raw_path,
        );
    } else if path == "/v1/embeddings" {
        let inputs = request_body.get("input").cloned().unwrap_or_else(|| json!(""));
        let count = match &inputs {
            Value::Array(items) => items.len() as i64,
            _ => 1,
        };
        let mut data = Vec::new();
        for index in 0..count {
            data.push(json!({
                "object": "embedding",
                "index": index,
                "embedding": [0.125, 0.25, 0.5, 1.0],
            }));
        }
        send_json(
            stream,
            200,
            &json!({
                "object": "list",
                "model": config.alias,
                "data": data,
                "usage": {"prompt_tokens": count, "total_tokens": count},
            }),
            &method,
            &raw_path,
        );
    } else {
        send_json(
            stream,
            404,
            &json!({"error": "fixture endpoint not found"}),
            &method,
            &raw_path,
        );
    }
}

pub fn run(argv: &[String]) -> i32 {
    let options = match parse_args(argv) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("usage: rootless-llama-server [--host HOST] [--port PORT] [--model PATH] [--alias NAME] [--ctx-size N] [--parallel N]");
            eprintln!("error: {error}");
            return 2;
        }
    };
    if options.help {
        println!("usage: rootless-llama-server [--host HOST] [--port PORT] [--model PATH] [--alias NAME] [--ctx-size N] [--parallel N]");
        return 0;
    }
    let config = options.config;
    if config.context < 1 || config.slots < 1 {
        eprintln!("usage: rootless-llama-server [--host HOST] [--port PORT]");
        eprintln!("error: --ctx-size and --parallel must be positive");
        return 2;
    }
    if !(0..=65535).contains(&config.port) {
        eprintln!("error: port must be in 0-65535");
        return 1;
    }
    let listener = match TcpListener::bind((config.host.as_str(), config.port as u16)) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    println!(
        "rootless engine fixture listening on {}:{}",
        config.host, config.port
    );
    let _ = std::io::stdout().flush();
    let config = Arc::new(config);
    loop {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let config = Arc::clone(&config);
                let spawned = std::thread::Builder::new().spawn(move || {
                    match read_request(&mut stream) {
                        Ok(Some(request)) => handle_request(&config, request, &mut stream),
                        Ok(None) => {}
                        Err(_) => {}
                    }
                    let _ = stream.shutdown(std::net::Shutdown::Both);
                });
                if spawned.is_err() {
                    continue;
                }
            }
            Err(_) => continue,
        }
    }
}
