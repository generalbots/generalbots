//! Fragmented CDP viewport gate (#2421).
//! Usage: check-viewports [--cdp URL] [--url URL] [--out-dir DIR] [--self-test]
//! Exit codes: 0 clean, 1 overflow/browser failure, 2 usage error.
use serde_json::{json, Map, Value};
use std::{collections::BTreeMap, env, fs, io::{Read, Write}, net::{Shutdown, TcpStream}, path::{Path, PathBuf}, process::ExitCode, thread, time::{Duration, SystemTime, UNIX_EPOCH}};
const DEFAULT_CDP: &str = "http://127.0.0.1:9223";
const DEFAULT_URL: &str = "http://localhost:3000/default";
const DEFAULT_OUT: &str = "/tmp/opencode";
const RECORD_KEYS: [&str; 9] = ["viewport", "url", "inner_width", "inner_height", "scroll_width", "client_width", "horizontal_overflow", "pointer", "screenshot"];
const METRICS_JS: &str = "(() => {\n  const root = document.scrollingElement || document.documentElement;\n  return {\n    inner_width: window.innerWidth,\n    inner_height: window.innerHeight,\n    scroll_width: root.scrollWidth,\n    client_width: root.clientWidth\n  };\n})()";
struct Viewport { name: &'static str, width: u64, height: u64, pointer: &'static str, mobile: bool, scale: u64 }
const VIEWPORTS: [Viewport; 5] = [
    Viewport { name: "phone", width: 390, height: 844, pointer: "coarse", mobile: true, scale: 3 },
    Viewport { name: "phone-small", width: 320, height: 568, pointer: "coarse", mobile: true, scale: 3 },
    Viewport { name: "tablet-p", width: 768, height: 1024, pointer: "coarse", mobile: true, scale: 3 },
    Viewport { name: "tablet-l", width: 1024, height: 768, pointer: "coarse", mobile: true, scale: 3 },
    Viewport { name: "desktop", width: 1440, height: 900, pointer: "fine", mobile: false, scale: 1 },
];
struct Args { cdp: String, url: String, out_dir: String, self_test: bool }
struct Metrics { inner_width: i64, inner_height: i64, scroll_width: i64, client_width: i64 }
enum ParseErr { Help, Usage(String) }
fn parse_args(args: &[String]) -> Result<Args, ParseErr> {
    let mut out = Args { cdp: DEFAULT_CDP.into(), url: DEFAULT_URL.into(), out_dir: DEFAULT_OUT.into(), self_test: false };
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        let (name, inline) = match arg.split_once('=') { Some((n, v)) => (n, Some(v.to_string())), None => (arg.as_str(), None) };
        match name {
            "-h" | "--help" => return Err(ParseErr::Help),
            "--cdp" | "--url" | "--out-dir" => {
                let value = if let Some(v) = inline { v } else { i += 1; args.get(i).cloned().ok_or_else(|| ParseErr::Usage(format!("argument {name}: expected one argument")))? };
                match name { "--cdp" => out.cdp = value, "--url" => out.url = value, _ => out.out_dir = value }
            }
            "--self-test" => {
                if inline.is_some() { return Err(ParseErr::Usage(format!("argument {name}: ignored explicit argument"))); }
                out.self_test = true;
            }
            other => return Err(ParseErr::Usage(format!("unrecognized arguments: {other}"))),
        }
        i += 1;
    }
    Ok(out)
}
fn emit(payload: &BTreeMap<String, Value>) {
    match serde_json::to_string(payload) { Ok(text) => println!("{text}"), Err(_) => println!("{{}}") }
}
fn make_record(vp: &Viewport, target_url: &str, metrics: Option<&Metrics>, screenshot: Option<&str>, error: Option<&str>) -> BTreeMap<String, Value> {
    let num = |value: Option<i64>| value.map(|n| json!(n)).unwrap_or(Value::Null);
    let mut record: BTreeMap<String, Value> = BTreeMap::from([
        ("viewport".to_string(), json!(vp.name)), ("url".to_string(), json!(target_url)),
        ("inner_width".to_string(), num(metrics.map(|m| m.inner_width))), ("inner_height".to_string(), num(metrics.map(|m| m.inner_height))),
        ("scroll_width".to_string(), num(metrics.map(|m| m.scroll_width))), ("client_width".to_string(), num(metrics.map(|m| m.client_width))),
        ("horizontal_overflow".to_string(), metrics.map(|m| json!(m.scroll_width > m.inner_width)).unwrap_or(Value::Null)),
        ("pointer".to_string(), json!(vp.pointer)), ("screenshot".to_string(), screenshot.map(|s| json!(s)).unwrap_or(Value::Null)),
    ]);
    if let Some(error) = error { record.insert("error".to_string(), json!(error)); }
    record
}
fn fail_emit(check: &str, extra: Vec<(&str, Value)>) -> i32 {
    let payload: BTreeMap<String, Value> = extra.into_iter().map(|(k, v)| (k.to_string(), v)).chain([("self_test".to_string(), json!("FAIL")), ("check".to_string(), json!(check))]).collect();
    emit(&payload);
    1
}
fn self_test() -> i32 {
    let defaults = match parse_args(&[]) { Ok(args) => args, Err(_) => return fail_emit("defaults", vec![]) };
    let expected = json!([DEFAULT_CDP, DEFAULT_URL, DEFAULT_OUT, false]);
    let actual = json!([&defaults.cdp, &defaults.url, &defaults.out_dir, defaults.self_test]);
    if actual != expected { return fail_emit("defaults", vec![("expected", expected), ("actual", actual)]); }
    let custom: Vec<String> = ["--cdp", "http://127.0.0.1:9333", "--url", "http://localhost:4000/cloud", "--out-dir", "/tmp/other", "--self-test"].iter().map(|s| s.to_string()).collect();
    let expected = json!(["http://127.0.0.1:9333", "http://localhost:4000/cloud", "/tmp/other", true]);
    let (actual, custom_ok) = match parse_args(&custom) {
        Ok(args) => (json!([&args.cdp, &args.url, &args.out_dir, args.self_test]), args.cdp == "http://127.0.0.1:9333" && args.url == "http://localhost:4000/cloud" && args.out_dir == "/tmp/other" && args.self_test),
        Err(_) => (json!([]), false),
    };
    let missing = parse_args(&["--cdp".into(), "http://127.0.0.1:9333".into()]).map(|args| args.self_test).unwrap_or(false);
    if !custom_ok || missing { return fail_emit("custom args", vec![("expected", expected), ("actual", actual)]); }
    let metrics = Metrics { inner_width: 390, inner_height: 844, scroll_width: 390, client_width: 390 };
    let shot = "/tmp/opencode/viewport_phone_390x844.png";
    let sample = make_record(&VIEWPORTS[0], DEFAULT_URL, Some(&metrics), Some(shot), None);
    let decoded: Value = match serde_json::to_string(&sample).ok().and_then(|text| serde_json::from_str(&text).ok()) { Some(value) => value, None => return fail_emit("JSON output", vec![("error", json!("JSON decode failed"))]) };
    let Some(object) = decoded.as_object() else { return fail_emit("JSON output", vec![("error", json!("not an object"))]); };
    let mut actual_keys: Vec<String> = object.keys().cloned().collect();
    actual_keys.sort();
    let mut expected_keys: Vec<String> = RECORD_KEYS.iter().map(|key| key.to_string()).collect();
    expected_keys.sort();
    if actual_keys != expected_keys { return fail_emit("JSON keys", vec![("expected", json!(RECORD_KEYS)), ("actual", json!(actual_keys))]); }
    if !matches!(decoded.get("horizontal_overflow"), Some(Value::Bool(false))) || decoded.get("inner_width").and_then(Value::as_i64) != Some(390) || decoded.get("screenshot").and_then(Value::as_str) != Some(shot) {
        return fail_emit("JSON values", vec![("record", decoded)]);
    }
    let failure = make_record(&VIEWPORTS[0], DEFAULT_URL, None, None, Some("boom"));
    if failure.get("error").and_then(Value::as_str) != Some("boom") || !matches!(failure.get("horizontal_overflow"), Some(Value::Null)) {
        return fail_emit("error shape", vec![("record", Value::Object(failure.into_iter().collect()))]);
    }
    let names: Vec<&str> = VIEWPORTS.iter().map(|vp| vp.name).collect();
    let expected_names = ["phone", "phone-small", "tablet-p", "tablet-l", "desktop"];
    if names != expected_names { return fail_emit("viewport matrix", vec![("expected", json!(expected_names)), ("actual", json!(names))]); }
    let labels: Vec<String> = VIEWPORTS.iter().map(|vp| format!("{}={}x{}", vp.name, vp.width, vp.height)).collect();
    emit(&BTreeMap::from([("self_test".to_string(), json!("ok")), ("checks".to_string(), json!(["defaults", "custom args", "JSON shape", "error shape", "viewport matrix"])), ("viewports".to_string(), json!(labels))]));
    0
}
fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() { Some(0) } else { haystack.windows(needle.len()).position(|w| w == needle) }
}
fn parse_authority(authority: &str, default_port: u16) -> Result<(String, u16), String> {
    if let Some(close) = authority.strip_prefix('[').and_then(|rest| rest.find(']')) {
        let port = match authority.get(close + 2..).and_then(|tail| tail.strip_prefix(':')) { Some(text) => text.parse::<u16>().map_err(|_| format!("invalid port in {authority}"))?, None => default_port };
        return Ok((authority.get(1..close + 1).unwrap_or("").to_string(), port));
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') => Ok((host.to_string(), port.parse::<u16>().map_err(|_| format!("invalid port in {authority}"))?)),
        _ => Ok((authority.to_string(), default_port)),
    }
}
fn decode_chunked(body: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = body;
    loop {
        let Some((line, after)) = rest.split_once("\r\n") else { return Err("invalid chunked response".into()) };
        let size = usize::from_str_radix(line.split(';').next().unwrap_or("").trim(), 16).map_err(|_| "invalid chunk size".to_string())?;
        if size == 0 { break; }
        let Some(chunk) = after.as_bytes().get(..size) else { return Err("truncated chunk".into()) };
        out.push_str(&String::from_utf8_lossy(chunk));
        let tail = after.get(size..).unwrap_or("");
        rest = tail.strip_prefix("\r\n").unwrap_or(tail);
    }
    Ok(out)
}
fn read_http_response(raw: &[u8]) -> Result<(u16, String), String> {
    let text = String::from_utf8_lossy(raw);
    let Some((head, body)) = text.split_once("\r\n\r\n") else { return Err("invalid HTTP response".into()) };
    let status = head.lines().next().and_then(|line| line.split_whitespace().nth(1)).and_then(|code| code.parse::<u16>().ok()).ok_or("invalid HTTP status")?;
    let body = if head.to_ascii_lowercase().contains("transfer-encoding: chunked") { decode_chunked(body)? } else { body.to_string() };
    Ok((status, body))
}
fn http_request(cdp: &str, path: &str, method: &str) -> Result<String, String> {
    let base = cdp.trim_end_matches('/');
    let fail = |error: String| format!("CDP HTTP {path} failed: {error}");
    let rest = base.strip_prefix("http://").ok_or_else(|| fail(format!("unsupported URL {base}")))?;
    let (authority, base_path) = match rest.find('/') { Some(index) => (&rest[..index], &rest[index..]), None => (rest, "") };
    let (host, port) = parse_authority(authority, 80).map_err(|e| fail(e))?;
    let mut stream = TcpStream::connect((host.as_str(), port)).map_err(|e| fail(e.to_string()))?;
    stream.set_read_timeout(Some(Duration::from_secs(15))).map_err(|e| fail(e.to_string()))?;
    stream.set_write_timeout(Some(Duration::from_secs(15))).map_err(|e| fail(e.to_string()))?;
    write!(stream, "{method} {base_path}{path} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n\r\n").map_err(|e| fail(e.to_string()))?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|e| fail(e.to_string()))?;
    let (status, body) = read_http_response(&raw).map_err(|e| fail(e))?;
    if !(200..300).contains(&status) { return Err(fail(format!("HTTP Error {status}"))); }
    Ok(body)
}
fn cdp_http(cdp: &str, path: &str, method: &str) -> Result<Map<String, Value>, String> {
    let body = http_request(cdp, path, method)?;
    if body.is_empty() { return Ok(Map::new()); }
    let decoded: Value = serde_json::from_str(&body).map_err(|_| format!("CDP HTTP {path} returned non-JSON"))?;
    Ok(match decoded { Value::Object(map) => map, _ => Map::new() })
}
fn percent_encode(input: &str, safe: &str) -> String {
    let mut out = String::new();
    for &byte in input.as_bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) || safe.as_bytes().contains(&byte) { out.push(byte as char); }
        else { out.push_str(&format!("%{byte:02X}")); }
    }
    out
}
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn b64_encode(data: &[u8]) -> String {
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let triple = ((chunk[0] as u32) << 16) | ((chunk.get(1).copied().unwrap_or(0) as u32) << 8) | (chunk.get(2).copied().unwrap_or(0) as u32);
        out.push(B64[((triple >> 18) & 63) as usize] as char);
        out.push(B64[((triple >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { B64[((triple >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[(triple & 63) as usize] as char } else { '=' });
    }
    out
}
fn b64_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut values: Vec<u8> = Vec::new();
    for byte in input.bytes() {
        if byte.is_ascii_whitespace() { continue; }
        if byte == b'=' { break; }
        let value = match byte { b'A'..=b'Z' => byte - b'A', b'a'..=b'z' => byte - b'a' + 26, b'0'..=b'9' => byte - b'0' + 52, b'+' => 62, b'/' => 63, _ => return Err("invalid base64 character".into()) };
        values.push(value);
    }
    if values.len() % 4 == 1 { return Err("invalid base64 length".into()); }
    let mut out = Vec::new();
    for chunk in values.chunks_exact(4) {
        let (a, b, c, d) = (chunk[0], chunk[1], chunk[2], chunk[3]);
        out.extend_from_slice(&[(a << 2) | (b >> 4), (b << 4) | (c >> 2), (c << 6) | d]);
    }
    let rem = values.chunks_exact(4).remainder();
    if rem.len() == 2 { out.push((rem[0] << 2) | (rem[1] >> 4)); }
    else if rem.len() == 3 { out.push((rem[0] << 2) | (rem[1] >> 4)); out.push((rem[1] << 4) | (rem[2] >> 2)); }
    Ok(out)
}
fn pseudo_bytes(count: usize) -> Vec<u8> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let seed = stamp ^ ((std::process::id() as u64) << 32) ^ 0x9e37_79b9_7f4a_7c15;
    let mut state = if seed == 0 { 1 } else { seed };
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        state ^= state << 13; state ^= state >> 7; state ^= state << 17;
        out.push((state & 0xff) as u8);
    }
    out
}
struct WsClient { stream: TcpStream, buffer: Vec<u8> }
impl WsClient {
    fn connect(ws_url: &str) -> Result<Self, String> {
        let wfail = |error: String| format!("CDP websocket connect failed: {error}");
        let rest = ws_url.strip_prefix("ws://").ok_or_else(|| wfail(format!("unsupported URL {ws_url}")))?;
        let (authority, path) = match rest.find('/') { Some(index) => (&rest[..index], &rest[index..]), None => (rest, "/") };
        let (host, port) = parse_authority(authority, 80).map_err(|e| wfail(e))?;
        let mut stream = TcpStream::connect((host.as_str(), port)).map_err(|e| wfail(e.to_string()))?;
        stream.set_read_timeout(Some(Duration::from_secs(60))).map_err(|e| e.to_string())?;
        stream.set_write_timeout(Some(Duration::from_secs(60))).map_err(|e| e.to_string())?;
        let key = b64_encode(&pseudo_bytes(16));
        write!(stream, "GET {path} HTTP/1.1\r\nHost: {authority}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n").map_err(|e| wfail(e.to_string()))?;
        let mut raw = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            let count = stream.read(&mut chunk).map_err(|e| wfail(e.to_string()))?;
            if count == 0 { break; }
            raw.extend_from_slice(&chunk[..count]);
            if let Some(pos) = find_bytes(&raw, b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&raw[..pos]).to_string();
                if !head.lines().next().map(|line| line.contains(" 101 ")).unwrap_or(false) { return Err(wfail(format!("handshake rejected: {head}"))); }
                let buffer = raw.get(pos + 4..).map(|s| s.to_vec()).unwrap_or_default();
                return Ok(Self { stream, buffer });
            }
        }
        Err(wfail("handshake incomplete".into()))
    }
    fn read_n(&mut self, count: usize) -> Result<Vec<u8>, String> {
        while self.buffer.len() < count {
            let mut chunk = vec![0u8; 8192.max(count - self.buffer.len())];
            let read = self.stream.read(&mut chunk).map_err(|e| e.to_string())?;
            if read == 0 { return Err("connection closed".into()); }
            self.buffer.extend_from_slice(&chunk[..read]);
        }
        Ok(self.buffer.drain(..count).collect())
    }
    fn send_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), String> {
        let mut frame = vec![0x80 | opcode];
        let len = payload.len();
        if len < 126 { frame.push(0x80 | len as u8); }
        else if len <= 0xffff { frame.push(0x80 | 126); frame.extend_from_slice(&(len as u16).to_be_bytes()); }
        else { frame.push(0x80 | 127); frame.extend_from_slice(&(len as u64).to_be_bytes()); }
        let mask = pseudo_bytes(4);
        frame.extend_from_slice(&mask);
        for (index, byte) in payload.iter().enumerate() { frame.push(*byte ^ mask[index % 4]); }
        self.stream.write_all(&frame).map_err(|e| e.to_string())?;
        self.stream.flush().map_err(|e| e.to_string())
    }
    fn recv_text(&mut self) -> Result<String, String> {
        let mut message: Vec<u8> = Vec::new();
        loop {
            let head = self.read_n(2)?;
            let (fin, opcode, masked) = (head[0] & 0x80 != 0, head[0] & 0x0f, head[1] & 0x80 != 0);
            let mut len = (head[1] & 0x7f) as usize;
            if len == 126 { let size = self.read_n(2)?; len = u16::from_be_bytes([size[0], size[1]]) as usize; }
            else if len == 127 {
                let size = self.read_n(8)?;
                let mut bytes = [0u8; 8];
                bytes.copy_from_slice(&size);
                len = u64::from_be_bytes(bytes) as usize;
            }
            let mask = if masked { let raw = self.read_n(4)?; Some([raw[0], raw[1], raw[2], raw[3]]) } else { None };
            let mut payload = self.read_n(len)?;
            if let Some(mask) = mask { for (index, byte) in payload.iter_mut().enumerate() { *byte ^= mask[index % 4]; } }
            match opcode {
                9 => self.send_frame(10, &payload)?,
                8 => return Ok(String::new()),
                10 => {}
                1 | 0 => { message.extend_from_slice(&payload); if fin { return Ok(String::from_utf8_lossy(&message).to_string()); } }
                _ => {}
            }
        }
    }
}
struct TabSession { ws: WsClient, next_id: u64 }
impl TabSession {
    fn connect(ws_url: &str) -> Result<Self, String> { Ok(Self { ws: WsClient::connect(ws_url)?, next_id: 0 }) }
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let ident = self.next_id;
        let text = serde_json::to_string(&json!({ "id": ident, "method": method, "params": params })).map_err(|e| format!("CDP {method} failed: {e}"))?;
        self.ws.send_frame(1, text.as_bytes()).map_err(|e| format!("CDP {method} failed: {e}"))?;
        loop {
            let raw = self.ws.recv_text().map_err(|e| format!("CDP {method} failed: {e}"))?;
            if raw.is_empty() { return Err(format!("CDP {method} closed the connection")); }
            let message: Value = serde_json::from_str(&raw).map_err(|e| format!("CDP {method} failed: {e}"))?;
            if message.get("id").and_then(Value::as_u64) != Some(ident) { continue; }
            if let Some(error) = message.get("error") { return Err(format!("CDP {method} failed: {error}")); }
            return Ok(match message.get("result") { Some(Value::Object(map)) => Value::Object(map.clone()), _ => json!({}) });
        }
    }
    fn close(&mut self) { let _ = self.ws.stream.shutdown(Shutdown::Both); }
}
fn open_tab(cdp: &str, target_url: &str) -> Result<(String, String), String> {
    let info = cdp_http(cdp, &format!("/json/new?{}", percent_encode(target_url, ":/?=&%")), "PUT")?;
    let ws = info.get("webSocketDebuggerUrl").and_then(Value::as_str).filter(|s| !s.is_empty());
    let id = info.get("id").and_then(Value::as_str);
    match (ws, id) {
        (Some(ws), Some(id)) => Ok((ws.to_string(), id.to_string())),
        _ => Err("CDP did not return webSocketDebuggerUrl/id for the new tab".into()),
    }
}
fn close_tab(cdp: &str, target_id: &str) {
    let _ = cdp_http(cdp, &format!("/json/close/{}", percent_encode(target_id, "")), "GET");
}
fn apply_viewport(session: &mut TabSession, vp: &Viewport) -> Result<(), String> {
    session.call("Emulation.setDeviceMetricsOverride", json!({ "width": vp.width, "height": vp.height, "deviceScaleFactor": vp.scale, "mobile": vp.mobile }))?;
    session.call("Emulation.setTouchEmulationEnabled", json!({ "enabled": vp.mobile, "maxTouchPoints": 1 }))?;
    Ok(())
}
fn to_i64(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64().or_else(|| number.as_f64().map(|n| n as i64)),
        Value::String(text) => text.trim().parse::<i64>().ok(),
        Value::Bool(flag) => Some(if *flag { 1 } else { 0 }),
        _ => None,
    }
}
fn read_metrics(session: &mut TabSession) -> Result<Metrics, String> {
    let response = session.call("Runtime.evaluate", json!({"expression": METRICS_JS, "returnByValue": true}))?;
    let null = Value::Null;
    let value = response.get("result").and_then(|r| r.get("value")).unwrap_or(&null);
    let object = match value { Value::Object(map) => map, _ => return Err("CDP Runtime.evaluate did not return metrics".into()) };
    let field = |key: &str| -> Option<i64> { object.get(key).and_then(to_i64) };
    match (field("inner_width"), field("inner_height"), field("scroll_width"), field("client_width")) {
        (Some(inner_width), Some(inner_height), Some(scroll_width), Some(client_width)) => Ok(Metrics { inner_width, inner_height, scroll_width, client_width }),
        _ => Err("CDP Runtime.evaluate did not return metrics".into()),
    }
}
fn capture_screenshot(session: &mut TabSession, out_dir: &Path, vp: &Viewport) -> Result<String, String> {
    let result = session.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": false}))?;
    let data = result.get("data").and_then(Value::as_str).filter(|s| !s.is_empty()).ok_or("CDP Page.captureScreenshot returned no image data")?;
    let bytes = b64_decode(data).map_err(|e| format!("CDP Page.captureScreenshot failed: {e}"))?;
    let path = out_dir.join(format!("viewport_{}_{}x{}.png", vp.name, vp.width, vp.height));
    fs::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path.to_string_lossy().to_string())
}
fn wait_for_page(session: &mut TabSession) -> Result<(), String> {
    for _ in 0..20 {
        let state = session.call("Runtime.evaluate", json!({ "expression": "document.readyState + '|' + location.href", "returnByValue": true }));
        if let Ok(state) = state {
            let value = state.get("result").and_then(|r| r.get("value")).and_then(Value::as_str).unwrap_or("");
            if value.starts_with("complete|") && !value.contains("about:blank") { return Ok(()); }
        }
        thread::sleep(Duration::from_millis(250));
    }
    Err("page did not commit a URL and reach readyState=complete".into())
}
fn run_session(session: &mut TabSession, target_url: &str, vp: &Viewport, out_dir: &Path) -> Result<(Metrics, String), String> {
    apply_viewport(session, vp)?;
    session.call("Page.enable", json!({}))?;
    session.call("Page.navigate", json!({"url": target_url}))?;
    wait_for_page(session)?;
    let metrics = read_metrics(session)?;
    let screenshot = capture_screenshot(session, out_dir, vp)?;
    Ok((metrics, screenshot))
}
fn check_viewport(cdp: &str, target_url: &str, vp: &Viewport, out_dir: &Path) -> bool {
    let mut session: Option<TabSession> = None;
    let mut target_id: Option<String> = None;
    let outcome = (|| -> Result<(Metrics, String), String> {
        let (ws_url, id) = open_tab(cdp, "about:blank")?;
        target_id = Some(id);
        let mut connected = TabSession::connect(&ws_url)?;
        let inner = run_session(&mut connected, target_url, vp, out_dir);
        session = Some(connected);
        inner
    })();
    let (record, ok) = match outcome {
        Ok((metrics, screenshot)) => {
            let ok = metrics.scroll_width <= metrics.inner_width;
            (make_record(vp, target_url, Some(&metrics), Some(screenshot.as_str()), None), ok)
        }
        Err(error) => (make_record(vp, target_url, None, None, Some(error.as_str())), false),
    };
    emit(&record);
    if let Some(mut ws_session) = session.take() { ws_session.close(); }
    if let Some(id) = target_id { close_tab(cdp, &id); }
    ok
}
fn resolve_path(path: &Path) -> std::io::Result<PathBuf> {
    let absolute = if path.is_absolute() { path.to_path_buf() } else { env::current_dir()?.join(path) };
    let mut suffix: Vec<std::ffi::OsString> = Vec::new();
    let mut current = absolute.clone();
    loop {
        if let Ok(canonical) = fs::canonicalize(&current) {
            let mut out = canonical;
            for part in suffix.iter().rev() { out.push(part); }
            return Ok(out);
        }
        let Some(name) = current.file_name() else { return Ok(absolute); };
        suffix.push(name.to_os_string());
        if !current.pop() { return Ok(absolute); }
    }
}
fn usage() -> &'static str { "usage: check-viewports [-h] [--cdp CDP] [--url URL] [--out-dir OUT_DIR] [--self-test]\n" }
fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let parsed = match parse_args(&args) {
        Ok(parsed) => parsed,
        Err(ParseErr::Help) => {
            println!(
                "{}\nFragmented CDP viewport gate (#2421).\n\noptions:\n  -h, --help   show this help message and exit\n  --cdp CDP    Chrome CDP endpoint (default: {DEFAULT_CDP})\n  --url URL    page to open in each new tab (default: {DEFAULT_URL})\n  --out-dir OUT_DIR  screenshot destination (default: {DEFAULT_OUT})\n  --self-test  validate args and JSON shape without a browser",
                usage()
            );
            return Ok(ExitCode::SUCCESS);
        }
        Err(ParseErr::Usage(message)) => { eprint!("{}", usage()); eprintln!("check-viewports: error: {message}"); return Ok(ExitCode::from(2)); }
    };
    if parsed.self_test { return Ok(if self_test() == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }); }
    let raw_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = fs::canonicalize(&raw_root).unwrap_or(raw_root);
    let out_dir = PathBuf::from(&parsed.out_dir);
    if resolve_path(&out_dir)?.starts_with(&root) {
        emit(&BTreeMap::from([("error".to_string(), json!("--out-dir must be outside the repository"))]));
        return Ok(ExitCode::from(2));
    }
    fs::create_dir_all(&out_dir)?;
    let results = [
        check_viewport(&parsed.cdp, &parsed.url, &VIEWPORTS[0], &out_dir),
        check_viewport(&parsed.cdp, &parsed.url, &VIEWPORTS[1], &out_dir),
        check_viewport(&parsed.cdp, &parsed.url, &VIEWPORTS[2], &out_dir),
        check_viewport(&parsed.cdp, &parsed.url, &VIEWPORTS[3], &out_dir),
        check_viewport(&parsed.cdp, &parsed.url, &VIEWPORTS[4], &out_dir),
    ];
    Ok(if results.iter().all(|ok| *ok) { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}
fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check-viewports: {error}"); ExitCode::FAILURE }
    }
}
