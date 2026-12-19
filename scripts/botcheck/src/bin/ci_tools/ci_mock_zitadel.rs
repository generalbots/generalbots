use super::http_server::{json_headers, read_request, write_response, Request};
use super::util::{env_or, hex, percent_decode, random_bytes};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Clone)]
struct UserRecord {
    id: String,
    password: String,
}

type Users = Arc<Mutex<HashMap<String, UserRecord>>>;

fn body_object(request: &Request) -> Map<String, Value> {
    if request.body.is_empty() {
        return Map::new();
    }
    let text = String::from_utf8_lossy(&request.body);
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

fn field_string(map: &Map<String, Value>, key: &str, default: &str) -> String {
    match map.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => default.to_string(),
        Some(other) => other.to_string(),
    }
}

fn nested_string(map: &Map<String, Value>, first: &str, second: &str, third: &str) -> String {
    map.get(first)
        .and_then(Value::as_object)
        .and_then(|inner| inner.get(second))
        .and_then(Value::as_object)
        .and_then(|inner| inner.get(third))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn send_json(stream: &mut TcpStream, status: u16, payload: &Value) {
    let raw = serde_json::to_vec(payload).unwrap_or_else(|_| b"{}".to_vec());
    let _ = write_response(stream, status, &json_headers(raw.len()), &raw);
}

fn handle_post(stream: &mut TcpStream, request: &Request, users: &Users) {
    let path = request.target.split('?').next().unwrap_or("").to_string();
    let data = body_object(request);
    if path.ends_with("/management/v1/users/human/_import") {
        let email = field_string(&data, "userName", "");
        let user_id = format!("zitadel-{}", hex(&random_bytes(16)));
        let password = field_string(&data, "password", "");
        if let Ok(mut guard) = users.lock() {
            guard.insert(
                email.clone(),
                UserRecord {
                    id: user_id.clone(),
                    password,
                },
            );
        }
        send_json(
            stream,
            200,
            &json!({"userId": user_id, "verifiedEmail": email}),
        );
    } else if path.ends_with("/password") && path.contains("/management/v1/users/") {
        let user_id = path
            .rsplit_once("/users/")
            .map(|(_, rest)| rest)
            .unwrap_or("")
            .rsplit_once("/password")
            .map(|(head, _)| head)
            .unwrap_or("")
            .to_string();
        let password = field_string(&data, "password", "");
        if let Ok(mut guard) = users.lock() {
            for record in guard.values_mut() {
                if record.id == user_id {
                    record.password = password;
                    break;
                }
            }
        }
        send_json(stream, 200, &json!({"status": "ok"}));
    } else if path.ends_with("/v2/sessions") {
        let login = nested_string(&data, "checks", "user", "loginName");
        let password = nested_string(&data, "checks", "password", "password");
        let mut matched: Option<String> = None;
        if let Ok(guard) = users.lock() {
            if let Some(record) = guard.get(&login) {
                if record.password == password {
                    matched = Some(record.id.clone());
                }
            }
        }
        match matched {
            Some(user_id) => send_json(
                stream,
                200,
                &json!({"sessionId": "ci-session", "factors": {"user": {"userId": user_id}}}),
            ),
            None => send_json(stream, 401, &json!({"error": "COMMAND-3M0fs"})),
        }
    } else if path.ends_with("/management/v1/users/_search") {
        send_json(stream, 200, &json!({"result": []}));
    } else {
        send_json(
            stream,
            404,
            &json!({"error": "not implemented in CI mock"}),
        );
    }
}

fn handle_delete(stream: &mut TcpStream, request: &Request, users: &Users) {
    let raw_path = request.target.split('?').next().unwrap_or("");
    let path = percent_decode(raw_path);
    let marker = "/by-login/";
    if let Ok(mut guard) = users.lock() {
        if let Some((_, email)) = path.rsplit_once(marker) {
            guard.remove(email);
        } else {
            let mut to_remove: Vec<String> = Vec::new();
            for (email, record) in guard.iter() {
                if path.contains(record.id.as_str()) {
                    to_remove.push(email.clone());
                }
            }
            for email in to_remove {
                guard.remove(&email);
            }
        }
    }
    send_json(stream, 200, &json!({"status": "ok"}));
}

fn handle_get(stream: &mut TcpStream, request: &Request) {
    let path = request.target.split('?').next().unwrap_or("");
    if path == "/health" {
        send_json(stream, 200, &json!({"ok": true}));
    } else {
        send_json(
            stream,
            404,
            &json!({"error": "not implemented in CI mock"}),
        );
    }
}

fn handle_connection(stream: TcpStream, users: Users) {
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let request = match read_request(&mut reader) {
        Ok(Some(request)) => request,
        _ => return,
    };
    let mut stream = stream;
    match request.method.as_str() {
        "POST" => handle_post(&mut stream, &request, &users),
        "DELETE" => handle_delete(&mut stream, &request, &users),
        "GET" => handle_get(&mut stream, &request),
        _ => send_json(
            &mut stream,
            404,
            &json!({"error": "not implemented in CI mock"}),
        ),
    }
}

pub fn main() -> ExitCode {
    let port_text = env_or("GB_MOCK_ZITADEL_PORT", "8099");
    let port = match port_text.parse::<u16>() {
        Ok(port) => port,
        Err(error) => {
            eprintln!("ci-mock-zitadel: invalid GB_MOCK_ZITADEL_PORT {port_text}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let address = format!("127.0.0.1:{port}");
    let listener = match TcpListener::bind(&address) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("ci-mock-zitadel: cannot bind {address}: {error}");
            return ExitCode::FAILURE;
        }
    };
    println!("mock Zitadel listening on {port}");
    let _ = std::io::stdout().flush();
    let users: Users = Arc::new(Mutex::new(HashMap::new()));
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                let users = Arc::clone(&users);
                thread::spawn(move || handle_connection(stream, users));
            }
            Err(_) => thread::sleep(std::time::Duration::from_millis(10)),
        }
    }
}
