//! Minimal Chrome DevTools Protocol client, port of suite/audit/cdp_client.py.
//! Raw HTTP + one RFC 6455 websocket per tab; never starts or closes a browser.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn parse_authority(authority: &str, default_port: u16) -> Result<(String, u16), String> {
    if let Some(rest) = authority.strip_prefix('[') {
        if let Some(close) = rest.find(']') {
            let host = rest.get(..close).unwrap_or("").to_string();
            let tail = authority.get(close + 2..).unwrap_or("");
            let port = match tail.strip_prefix(':') {
                Some(text) => text
                    .parse::<u16>()
                    .map_err(|_| format!("invalid port in {authority}"))?,
                None => default_port,
            };
            return Ok((host, port));
        }
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') => Ok((
            host.to_string(),
            port.parse::<u16>()
                .map_err(|_| format!("invalid port in {authority}"))?,
        )),
        _ => Ok((authority.to_string(), default_port)),
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        Some(0)
    } else {
        haystack.windows(needle.len()).position(|window| window == needle)
    }
}

fn decode_chunked(body: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = body;
    loop {
        let Some((line, after)) = rest.split_once("\r\n") else {
            return Err("invalid chunked response".into());
        };
        let size_text = line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_text, 16)
            .map_err(|_| "invalid chunk size".to_string())?;
        if size == 0 {
            break;
        }
        let Some(chunk) = after.as_bytes().get(..size) else {
            return Err("truncated chunk".into());
        };
        out.push_str(&String::from_utf8_lossy(chunk));
        let tail = after.get(size..).unwrap_or("");
        rest = tail.strip_prefix("\r\n").unwrap_or(tail);
    }
    Ok(out)
}

fn read_http_response(raw: &[u8]) -> Result<(u16, String), String> {
    let text = String::from_utf8_lossy(raw);
    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        return Err("invalid HTTP response".into());
    };
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or("invalid HTTP status")?;
    let body = if head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        decode_chunked(body)?
    } else {
        body.to_string()
    };
    Ok((status, body))
}

pub(crate) fn percent_encode(input: &str, safe: &str) -> String {
    let mut out = String::new();
    for &byte in input.as_bytes() {
        if byte.is_ascii_alphanumeric()
            || b"-_.~".contains(&byte)
            || safe.as_bytes().contains(&byte)
        {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub(crate) fn http_json(cdp_url: &str, path: &str, method: &str) -> Result<Value, String> {
    let base = cdp_url.trim_end_matches('/');
    let fail = |error: String| format!("CDP HTTP {path} failed: {error}");
    let rest = base
        .strip_prefix("http://")
        .ok_or_else(|| fail(format!("unsupported URL {base}")))?;
    let (authority, base_path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let (host, port) = parse_authority(authority, 80).map_err(&fail)?;
    let mut stream = TcpStream::connect((host.as_str(), port)).map_err(|e| fail(e.to_string()))?;
    let timeout = Some(Duration::from_secs(15));
    stream.set_read_timeout(timeout).map_err(|e| fail(e.to_string()))?;
    stream.set_write_timeout(timeout).map_err(|e| fail(e.to_string()))?;
    write!(
        stream,
        "{method} {base_path}{path} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n\r\n"
    )
    .map_err(|e| fail(e.to_string()))?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|e| fail(e.to_string()))?;
    let (status, body) = read_http_response(&raw).map_err(&fail)?;
    if !(200..300).contains(&status) {
        return Err(fail(format!("HTTP Error {status}")));
    }
    if body.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(&body).map_err(|_| format!("CDP HTTP {path} returned non-JSON"))
}

pub(crate) fn new_tab(cdp_url: &str, target_url: &str) -> Result<(String, String), String> {
    let path = format!("/json/new?{}", percent_encode(target_url, ":/?=&%"));
    let info = match http_json(cdp_url, &path, "PUT") {
        Ok(value) => value,
        Err(_) => http_json(cdp_url, &path, "GET")?,
    };
    let Some(object) = info.as_object() else {
        return Err("CDP did not return a target description for the new tab".into());
    };
    let ws_url = object
        .get("webSocketDebuggerUrl")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty());
    let target_id = object.get("id").and_then(Value::as_str);
    match (ws_url, target_id) {
        (Some(ws), Some(id)) => Ok((id.to_string(), ws.to_string())),
        _ => Err("CDP did not return webSocketDebuggerUrl/id for the new tab".into()),
    }
}

pub(crate) fn close_tab(cdp_url: &str, target_id: &str) {
    let path = format!("/json/close/{}", percent_encode(target_id, ""));
    let _ = http_json(cdp_url, &path, "GET");
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_encode(data: &[u8]) -> String {
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let triple = ((chunk[0] as u32) << 16)
            | ((chunk.get(1).copied().unwrap_or(0) as u32) << 8)
            | (chunk.get(2).copied().unwrap_or(0) as u32);
        out.push(B64[((triple >> 18) & 63) as usize] as char);
        out.push(B64[((triple >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64[((triple >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[(triple & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn pseudo_bytes(count: usize) -> Vec<u8> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    let seed = stamp ^ ((std::process::id() as u64) << 32) ^ 0x9e37_79b9_7f4a_7c15;
    let mut state = if seed == 0 { 1 } else { seed };
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.push((state & 0xff) as u8);
    }
    out
}

struct WebSocket {
    stream: TcpStream,
    buffer: Vec<u8>,
}

impl WebSocket {
    fn connect(ws_url: &str, timeout: Duration) -> Result<Self, String> {
        let wfail = |error: String| format!("CDP websocket connect failed: {error}");
        let rest = ws_url
            .strip_prefix("ws://")
            .ok_or_else(|| wfail(format!("unsupported CDP websocket URL (ws:// only): {ws_url}")))?;
        let (authority, path) = match rest.find('/') {
            Some(index) => (&rest[..index], &rest[index..]),
            None => (rest, "/"),
        };
        let (host, port) = parse_authority(authority, 80).map_err(&wfail)?;
        let mut stream = TcpStream::connect((host.as_str(), port)).map_err(|e| wfail(e.to_string()))?;
        stream.set_read_timeout(Some(timeout)).map_err(|e| wfail(e.to_string()))?;
        stream.set_write_timeout(Some(timeout)).map_err(|e| wfail(e.to_string()))?;
        let key = b64_encode(&pseudo_bytes(16));
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        )
        .map_err(|e| wfail(e.to_string()))?;
        stream.flush().map_err(|e| wfail(e.to_string()))?;
        let mut raw = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let count = stream.read(&mut chunk).map_err(|e| wfail(e.to_string()))?;
            if count == 0 {
                break;
            }
            raw.extend_from_slice(&chunk[..count]);
            if let Some(pos) = find_bytes(&raw, b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&raw[..pos]);
                let status_line = head.lines().next().unwrap_or("");
                if !status_line.contains(" 101 ") {
                    let _ = stream.shutdown(Shutdown::Both);
                    return Err("CDP websocket handshake was not accepted (no 101)".into());
                }
                let buffer = raw.get(pos + 4..).map(|rest| rest.to_vec()).unwrap_or_default();
                return Ok(Self { stream, buffer });
            }
        }
        Err("CDP websocket handshake failed: connection closed".into())
    }

    fn read_exact(&mut self, count: usize) -> Result<Vec<u8>, String> {
        while self.buffer.len() < count {
            let mut chunk = vec![0u8; 8192.max(count - self.buffer.len())];
            let read = self.stream.read(&mut chunk).map_err(|e| e.to_string())?;
            if read == 0 {
                return Err("CDP websocket closed by the browser".into());
            }
            self.buffer.extend_from_slice(&chunk[..read]);
        }
        Ok(self.buffer.drain(..count).collect())
    }

    fn send_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), String> {
        let mut frame = vec![0x80 | opcode];
        let length = payload.len();
        if length < 126 {
            frame.push(0x80 | length as u8);
        } else if length <= 0xffff {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(length as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(length as u64).to_be_bytes());
        }
        let mask = pseudo_bytes(4);
        frame.extend_from_slice(&mask);
        for (index, byte) in payload.iter().enumerate() {
            frame.push(*byte ^ mask[index % 4]);
        }
        self.stream
            .write_all(&frame)
            .map_err(|e| format!("CDP websocket send failed: {e}"))?;
        self.stream
            .flush()
            .map_err(|e| format!("CDP websocket send failed: {e}"))
    }

    fn send_text(&mut self, message: &str) -> Result<(), String> {
        self.send_frame(0x1, message.as_bytes())
    }

    fn recv_text(&mut self) -> Result<String, String> {
        let mut message = Vec::new();
        loop {
            let head = self.read_exact(2)?;
            let fin = head[0] & 0x80 != 0;
            let opcode = head[0] & 0x0f;
            let mut length = (head[1] & 0x7f) as usize;
            let masked = head[1] & 0x80 != 0;
            if length == 126 {
                let extended = self.read_exact(2)?;
                length = u16::from_be_bytes([extended[0], extended[1]]) as usize;
            } else if length == 127 {
                let extended = self.read_exact(8)?;
                let mut bytes = [0u8; 8];
                bytes.copy_from_slice(&extended);
                length = u64::from_be_bytes(bytes) as usize;
            }
            let mask = if masked {
                let raw = self.read_exact(4)?;
                Some([raw[0], raw[1], raw[2], raw[3]])
            } else {
                None
            };
            let mut payload = if length > 0 {
                self.read_exact(length)?
            } else {
                Vec::new()
            };
            if let Some(mask) = mask {
                for (index, byte) in payload.iter_mut().enumerate() {
                    *byte ^= mask[index % 4];
                }
            }
            match opcode {
                0x8 => return Err("CDP websocket closed by the browser".into()),
                0x9 => self.send_frame(0xA, &payload)?,
                0xA => continue,
                0x1 | 0x0 => {
                    message.extend_from_slice(&payload);
                    if fin {
                        return String::from_utf8(message)
                            .map_err(|_| "CDP websocket returned non-UTF-8 data".into());
                    }
                }
                _ => {}
            }
        }
    }

    fn close(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

pub(crate) struct Session {
    ws: WebSocket,
    next_id: u64,
    events: Vec<Value>,
}

impl Session {
    pub(crate) fn connect(ws_url: &str) -> Result<Self, String> {
        Ok(Self {
            ws: WebSocket::connect(ws_url, Duration::from_secs(60))?,
            next_id: 0,
            events: Vec::new(),
        })
    }

    pub(crate) fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let ident = self.next_id;
        let message = json!({"id": ident, "method": method, "params": params});
        let text = serde_json::to_string(&message)
            .map_err(|error| format!("CDP {method} failed: {error}"))?;
        self.ws
            .send_text(&text)
            .map_err(|error| format!("CDP {method} failed: {error}"))?;
        loop {
            let raw = self
                .ws
                .recv_text()
                .map_err(|error| format!("CDP {method} failed: {error}"))?;
            let parsed: Value = match serde_json::from_str(&raw) {
                Ok(value) => value,
                Err(_) => continue,
            };
            let Some(object) = parsed.as_object() else {
                continue;
            };
            if object.get("id").and_then(Value::as_u64) != Some(ident) {
                if object.contains_key("method") {
                    self.events.push(parsed);
                }
                continue;
            }
            if let Some(error) = object.get("error") {
                return Err(format!("CDP {method} failed: {error}"));
            }
            return Ok(match object.get("result") {
                Some(Value::Object(map)) => Value::Object(map.clone()),
                _ => json!({}),
            });
        }
    }

    pub(crate) fn call_no_params(&mut self, method: &str) -> Result<Value, String> {
        self.call(method, json!({}))
    }

    pub(crate) fn evaluate(&mut self, expression: &str, await_promise: bool) -> Result<Value, String> {
        let result = self.call(
            "Runtime.evaluate",
            json!({
                "expression": expression,
                "awaitPromise": await_promise,
                "returnByValue": true,
            }),
        )?;
        if let Some(details) = result.get("exceptionDetails").filter(|value| !value.is_null()) {
            let text = details
                .get("exception")
                .and_then(|exception| exception.get("description"))
                .and_then(Value::as_str)
                .or_else(|| details.get("text").and_then(Value::as_str))
                .unwrap_or("evaluation failed");
            let short: String = text.chars().take(300).collect();
            return Err(format!("CDP Runtime.evaluate failed: {short}"));
        }
        Ok(result
            .get("result")
            .and_then(|inner| inner.get("value"))
            .cloned()
            .unwrap_or(Value::Null))
    }

    pub(crate) fn wait_for(
        &mut self,
        expression: &str,
        timeout: Duration,
        interval: Duration,
    ) -> Result<Value, String> {
        let start = std::time::Instant::now();
        while start.elapsed() < timeout {
            let value = self.evaluate(expression, false).unwrap_or(Value::Null);
            if truthy(&value) {
                return Ok(value);
            }
            thread::sleep(interval);
        }
        let short: String = expression.chars().take(120).collect();
        Err(format!(
            "timed out after {:.0}s waiting for: {short}",
            timeout.as_secs_f64()
        ))
    }

    pub(crate) fn drain(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.events)
    }

    pub(crate) fn close(&mut self) {
        self.ws.close();
    }
}

pub(crate) fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().map_or(false, |value| value != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

pub(crate) fn json_string_literal(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
}

pub(crate) fn run(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") || args.is_empty() {
        println!("cdp_client: minimal CDP HTTP/websocket client (library subcommand)");
        println!("usage: suite-tools cdp_client [--self-test]");
        return 0;
    }
    if args.iter().any(|arg| arg == "--self-test") {
        let encoded = percent_encode("/json/new?http://localhost:3000/a b", ":/?=&%");
        if !encoded.contains("%20") {
            eprintln!("SELFTEST FAIL: percent encoding");
            return 1;
        }
        if !truthy(&json!(true)) || truthy(&json!(null)) {
            eprintln!("SELFTEST FAIL: truthiness");
            return 1;
        }
        println!("SELFTEST PASS: cdp_client helpers OK (no browser)");
        return 0;
    }
    eprintln!("cdp_client: unrecognized arguments");
    2
}
