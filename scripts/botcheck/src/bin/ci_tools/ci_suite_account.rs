use super::util::{base64url_no_pad, env_or, exact_permissions, hex, quote_safe_empty, random_bytes, run_capture};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::process::ExitCode;
use std::time::Duration;

struct Config {
    api: String,
    account_file: String,
    directory: String,
    password: String,
}

impl Config {
    fn from_env() -> Self {
        let injected = std::env::var("GB_SMOKE_PASSWORD").unwrap_or_default();
        let password = if !injected.is_empty() {
            injected
        } else {
            format!("{}Aa1!", base64url_no_pad(&random_bytes(18)))
        };
        Self {
            api: env_or("GB_API_BASE", "http://127.0.0.1:8080")
                .trim_end_matches('/')
                .to_string(),
            account_file: env_or("GB_ACCOUNT_FILE", "/tmp/gb-smoke-account.json"),
            directory: env_or("GB_MOCK_ZITADEL_URL", "http://127.0.0.1:8099")
                .trim_end_matches('/')
                .to_string(),
            password,
        }
    }
}

struct HttpFailure {
    kind: &'static str,
    message: String,
}

fn parse_http_url(url: &str) -> Result<(String, String, String), HttpFailure> {
    let Some((scheme, rest)) = url.split_once("://") else {
        return Err(HttpFailure {
            kind: "URLError",
            message: format!("invalid URL: {url}"),
        });
    };
    if scheme != "http" {
        return Err(HttpFailure {
            kind: "URLError",
            message: format!("unsupported URL scheme: {scheme}"),
        });
    }
    let (authority, path) = match rest.split_once('/') {
        Some((authority, tail)) => (authority, format!("/{tail}")),
        None => (rest, "/".to_string()),
    };
    if authority.is_empty() {
        return Err(HttpFailure {
            kind: "URLError",
            message: format!("invalid URL: {url}"),
        });
    }
    Ok((scheme.to_string(), authority.to_string(), path))
}

fn raw_http(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: Option<&[u8]>,
    timeout_secs: u64,
) -> Result<(u16, String), HttpFailure> {
    let (_, authority, path) = parse_http_url(url)?;
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port_text)) if !host.contains(']') || port_text.chars().all(|c| c.is_ascii_digit()) => {
            match port_text.parse::<u16>() {
                Ok(port) => (host.to_string(), port),
                Err(_) => (authority.clone(), 80),
            }
        }
        _ => (authority.clone(), 80),
    };
    let address = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|error| HttpFailure {
            kind: "URLError",
            message: error.to_string(),
        })?
        .next()
        .ok_or_else(|| HttpFailure {
            kind: "URLError",
            message: format!("no address for {authority}"),
        })?;
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(timeout_secs))
        .map_err(|error| HttpFailure {
            kind: "URLError",
            message: error.to_string(),
        })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(timeout_secs)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(timeout_secs)));
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {authority}\r\n");
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(data) = body {
        request.push_str(&format!("Content-Length: {}\r\n", data.len()));
    }
    request.push_str("Connection: close\r\n\r\n");
    let write_error = |error: std::io::Error| HttpFailure {
        kind: if matches!(
            error.kind(),
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
        ) {
            "TimeoutError"
        } else {
            "URLError"
        },
        message: error.to_string(),
    };
    stream
        .write_all(request.as_bytes())
        .map_err(write_error)?;
    if let Some(data) = body {
        stream.write_all(data).map_err(|error| HttpFailure {
            kind: "URLError",
            message: error.to_string(),
        })?;
    }
    stream.flush().map_err(|error| HttpFailure {
        kind: "URLError",
        message: error.to_string(),
    })?;
    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    if reader.read_line(&mut status_line).is_err() {
        return Err(HttpFailure {
            kind: "URLError",
            message: "failed to read response".to_string(),
        });
    }
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse::<u16>().ok())
        .ok_or_else(|| HttpFailure {
            kind: "URLError",
            message: format!("invalid HTTP status line: {}", status_line.trim()),
        })?;
    let mut response_headers: HashMap<String, String> = HashMap::new();
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let clean = line.trim_end_matches(&['\r', '\n'][..]);
                if clean.is_empty() {
                    break;
                }
                if let Some((name, value)) = clean.split_once(':') {
                    response_headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
                }
            }
            Err(error) => {
                return Err(HttpFailure {
                    kind: "URLError",
                    message: error.to_string(),
                })
            }
        }
    }
    let mut raw_body = Vec::new();
    let transfer = response_headers
        .get("transfer-encoding")
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default();
    if transfer.contains("chunked") {
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                break;
            }
            let size_text = line.trim().split(';').next().unwrap_or("").trim();
            let size = usize::from_str_radix(size_text, 16).unwrap_or(0);
            if size == 0 {
                break;
            }
            let mut chunk = vec![0u8; size];
            if reader.read_exact(&mut chunk).is_err() {
                break;
            }
            raw_body.extend_from_slice(&chunk);
            let mut crlf = [0u8; 2];
            let _ = reader.read_exact(&mut crlf);
        }
    } else if let Some(length_text) = response_headers.get("content-length") {
        let length = length_text.parse::<usize>().unwrap_or(0);
        raw_body.resize(length, 0);
        if reader.read_exact(&mut raw_body).is_err() {
            raw_body.clear();
            let _ = reader.read_to_end(&mut raw_body);
        }
    } else {
        let _ = reader.read_to_end(&mut raw_body);
    }
    Ok((status, String::from_utf8_lossy(&raw_body).into_owned()))
}

fn request(
    config: &Config,
    method: &str,
    path: &str,
    body: Option<&Value>,
    token: &str,
) -> Result<(u16, Value), HttpFailure> {
    let encoded = body.map(|value| {
        serde_json::to_vec(value).unwrap_or_else(|_| b"null".to_vec())
    });
    let mut headers = vec![("Accept".to_string(), "application/json".to_string())];
    if encoded.is_some() {
        headers.push(("Content-Type".to_string(), "application/json".to_string()));
    }
    headers.push(("Origin".to_string(), config.api.clone()));
    if !token.is_empty() {
        headers.push(("Authorization".to_string(), format!("Bearer {token}")));
    }
    let url = format!("{}{}", config.api, path);
    let (status, raw) = raw_http(
        method,
        &url,
        &headers,
        encoded.as_deref(),
        30,
    )?;
    let parsed = serde_json::from_str::<Value>(&raw).ok();
    if status >= 400 {
        let data = match parsed {
            Some(value) => value,
            None => {
                let preview: String = raw.chars().take(200).collect();
                json!({"error": preview})
            }
        };
        return Ok((status, data));
    }
    Ok((status, parsed.unwrap_or_else(|| Value::Object(Map::new()))))
}

fn value_string(map: &Map<String, Value>, key: &str) -> String {
    match map.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn create(config: &Config) -> Result<i32, String> {
    let suffix: String = hex(&random_bytes(16)).chars().take(8).collect();
    let email = format!("smoke-{suffix}@example.test");
    let bot_name = format!("smoke-{suffix}");
    let payload = json!({
        "email": email,
        "name": "CI Smoke",
        "bot_name": bot_name,
        "password": config.password,
        "plan": "free",
    });
    let (status, data) = request(
        config,
        "POST",
        "/api/cloud/auth/signup",
        Some(&payload),
        "",
    )
    .map_err(|error| error.message)?;
    let data_map = data.as_object();
    let status_ok = data_map
        .and_then(|map| map.get("status"))
        .and_then(Value::as_str)
        == Some("ok");
    if status >= 400 || !status_ok {
        let rendered: String = data.to_string().chars().take(300).collect();
        println!("CREATE FAIL: signup returned {status}: {rendered}");
        return Ok(1);
    }
    let map = data.as_object().cloned().unwrap_or_default();
    let mut token = value_string(&map, "token");
    if token.is_empty() {
        let login_payload = json!({"email": email, "password": config.password});
        let (login_status, login) = request(
            config,
            "POST",
            "/api/cloud/auth/login",
            Some(&login_payload),
            "",
        )
        .map_err(|error| error.message)?;
        token = if login_status < 400 {
            login
                .as_object()
                .map(|login_map| value_string(login_map, "token"))
                .unwrap_or_default()
        } else {
            String::new()
        };
        if token.is_empty() {
            println!("CREATE FAIL: no token after login ({login_status})");
            return Ok(1);
        }
    }
    let org_id = value_string(&map, "org_id");
    let branch_id = value_string(&map, "branch_id");
    let account = json!({
        "email": email,
        "password": config.password,
        "bot_name": bot_name,
        "org_id": org_id,
        "branch_id": branch_id,
        "token": token,
    });
    let serialized = serde_json::to_string(&account)
        .map_err(|error| format!("cannot serialize account: {error}"))?;
    fs::write(&config.account_file, serialized)
        .map_err(|error| format!("cannot write account file: {error}"))?;
    exact_permissions(std::path::Path::new(&config.account_file), 0o600)
        .map_err(|error| format!("cannot chmod account file: {error}"))?;
    println!(
        "CREATE OK: bot={bot_name} org={org_id} token_len={}",
        token.chars().count()
    );
    Ok(0)
}

fn cleanup(config: &Config) -> Result<i32, String> {
    let text = match fs::read_to_string(&config.account_file) {
        Ok(text) => text,
        Err(_) => {
            println!("CLEANUP: no account file; nothing to do");
            return Ok(0);
        }
    };
    let parsed = match serde_json::from_str::<Value>(&text) {
        Ok(value) => value,
        Err(_) => {
            println!("CLEANUP: no account file; nothing to do");
            return Ok(0);
        }
    };
    let account = parsed.as_object().cloned().unwrap_or_default();
    let token = value_string(&account, "token");
    let org_id = value_string(&account, "org_id");
    let branch_id = value_string(&account, "branch_id");
    let email = value_string(&account, "email");
    if !org_id.is_empty() {
        let (status, _) = request(
            config,
            "DELETE",
            &format!("/api/cloud/organizations/{org_id}"),
            None,
            &token,
        )
        .map_err(|error| error.message)?;
        println!("CLEANUP: org DELETE -> {status}");
    }
    let identity_url = format!(
        "{}/management/v1/users/by-login/{}",
        config.directory,
        quote_safe_empty(&email)
    );
    match raw_http("DELETE", &identity_url, &[], None, 15) {
        Ok((status, _)) if status < 400 => {
            println!("CLEANUP: identity DELETE -> {status}");
        }
        Ok((status, _)) => {
            let _ = status;
            println!("CLEANUP: identity delete skipped (HTTPError)");
        }
        Err(error) => {
            println!("CLEANUP: identity delete skipped ({})", error.kind);
        }
    }
    let database_url = std::env::var("DATABASE_URL").unwrap_or_default();
    if !database_url.is_empty() && !org_id.is_empty() {
        let statements = [
            format!(
                "DELETE FROM workspace_resources WHERE workspace_id IN (SELECT id FROM cloud_workspaces WHERE org_id='{org_id}')"
            ),
            format!("DELETE FROM cloud_workspaces WHERE org_id='{org_id}'"),
            format!("DELETE FROM user_organizations WHERE org_id='{org_id}'"),
            format!("DELETE FROM billing_recurring WHERE org_id='{branch_id}'"),
            format!("DELETE FROM xrm_contacts WHERE org_id='{org_id}'"),
            format!("DELETE FROM bots WHERE org_id='{org_id}'"),
            format!("DELETE FROM branches WHERE id='{branch_id}'"),
            format!("DELETE FROM organizations WHERE id='{org_id}'"),
            format!("DELETE FROM users WHERE email='{email}'"),
        ];
        let sql = format!("{};", statements.join("; "));
        let args = vec![
            database_url,
            "-v".to_string(),
            "ON_ERROR_STOP=0".to_string(),
            "-c".to_string(),
            sql,
        ];
        match run_capture("psql", &args, None, &HashMap::new(), Some(60)) {
            Ok(result) => {
                println!(
                    "CLEANUP: SQL rc={}",
                    result.code.unwrap_or(-1)
                );
                let trimmed = result.stderr.trim();
                if !trimmed.is_empty() {
                    let first = trimmed.lines().next().unwrap_or("");
                    let preview: String = first.chars().take(180).collect();
                    println!("CLEANUP: SQL warnings: {preview}");
                }
            }
            Err(error) => return Err(format!("psql failed: {error}")),
        }
    }
    let _ = fs::remove_file(&config.account_file);
    Ok(0)
}

pub fn main(args: &[String]) -> ExitCode {
    let config = Config::from_env();
    let command = args.first().map(String::as_str).unwrap_or("");
    if command == "create" {
        return match create(&config) {
            Ok(code) => ExitCode::from(code as u8),
            Err(error) => {
                eprintln!("ci-suite-account: {error}");
                ExitCode::FAILURE
            }
        };
    }
    if command == "cleanup" {
        return match cleanup(&config) {
            Ok(code) => ExitCode::from(code as u8),
            Err(error) => {
                eprintln!("ci-suite-account: {error}");
                ExitCode::FAILURE
            }
        };
    }
    println!("usage: ci-suite-account.py create|cleanup");
    ExitCode::from(2)
}
