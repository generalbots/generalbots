use botsources::state::McpServerInfo;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub struct Reply {
    status: u16,
    content_type: &'static str,
    body: String,
    delay: Duration,
}

impl Reply {
    pub fn json(body: Value) -> Self {
        Self {
            status: 200,
            content_type: "application/json",
            body: body.to_string(),
            delay: Duration::ZERO,
        }
    }

    pub fn raw(status: u16, content_type: &'static str, body: &str) -> Self {
        Self {
            status,
            content_type,
            body: body.to_string(),
            delay: Duration::ZERO,
        }
    }

    pub fn empty(status: u16) -> Self {
        Self::raw(status, "application/json", "")
    }

    pub fn delayed(mut self, ms: u64) -> Self {
        self.delay = Duration::from_millis(ms);
        self
    }
}

pub type Handler = Arc<dyn Fn(&Value, usize) -> Reply + Send + Sync>;

pub fn handler<F>(f: F) -> Handler
where
    F: Fn(&Value, usize) -> Reply + Send + Sync + 'static,
{
    Arc::new(f)
}

pub struct Fixture {
    pub url: String,
    requests: Arc<Mutex<Vec<Value>>>,
    stop: Arc<AtomicBool>,
    join: Option<thread::JoinHandle<()>>,
}

impl Fixture {
    pub fn start(handler: Handler) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind fixture listener");
        listener
            .set_nonblocking(true)
            .expect("nonblocking fixture listener");
        let addr = listener.local_addr().expect("fixture address");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let recorded = Arc::clone(&requests);
        let stop_flag = Arc::clone(&stop);
        let join = thread::spawn(move || {
            while !stop_flag.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => handle_connection(stream, &handler, &recorded),
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            url: format!("http://{addr}/mcp"),
            requests,
            stop,
            join: Some(join),
        }
    }

    pub fn requests(&self) -> Vec<Value> {
        self.requests.lock().expect("requests lock").clone()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

fn handle_connection(mut stream: TcpStream, handler: &Handler, requests: &Arc<Mutex<Vec<Value>>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        match stream.read(&mut chunk) {
            Ok(0) => return,
            Ok(count) => {
                buffer.extend_from_slice(&chunk[..count]);
                if let Some(position) = find_bytes(&buffer, b"\r\n\r\n") {
                    break position;
                }
            }
            Err(_) => return,
        }
    };
    let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let content_length = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name.eq_ignore_ascii_case("content-length") {
                value.trim().parse::<usize>().ok()
            } else {
                None
            }
        })
        .unwrap_or(0);
    let body_start = header_end + 4;
    while buffer.len() < body_start + content_length {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => buffer.extend_from_slice(&chunk[..count]),
            Err(_) => return,
        }
    }
    let body_end = buffer.len().min(body_start + content_length);
    let request: Value =
        serde_json::from_slice(&buffer[body_start..body_end]).unwrap_or(Value::Null);
    let index = {
        let mut guard = requests.lock().expect("requests lock");
        guard.push(request.clone());
        guard.len() - 1
    };
    let reply = handler(&request, index);
    if !reply.delay.is_zero() {
        thread::sleep(reply.delay);
    }
    let response = format!(
        "HTTP/1.1 {} OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        reply.status,
        reply.content_type,
        reply.body.len(),
        reply.body
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

pub fn request_id(request: &Value) -> Value {
    request.get("id").cloned().unwrap_or(Value::Null)
}

pub fn initialize_reply(request: &Value, capabilities: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": request_id(request),
        "result": {
            "protocolVersion": "2025-06-18",
            "capabilities": capabilities,
            "serverInfo": { "name": "fixture", "version": "1.0" }
        }
    })
}

pub fn tools_reply(request: &Value, tools: Value, next_cursor: Option<&str>) -> Value {
    let mut result = json!({ "tools": tools });
    if let Some(cursor) = next_cursor {
        result["nextCursor"] = Value::String(cursor.to_string());
    }
    json!({
        "jsonrpc": "2.0",
        "id": request_id(request),
        "result": result
    })
}

pub fn rpc_error(request: &Value, code: i64) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": request_id(request),
        "error": { "code": code, "message": "fixture failure" }
    })
}

pub fn test_server(
    bot_id: &str,
    name: &str,
    url: &str,
    enabled: bool,
    timeout: u64,
) -> McpServerInfo {
    McpServerInfo {
        id: format!("{bot_id}-{name}-id"),
        name: name.to_string(),
        description: String::new(),
        server_type: "web".to_string(),
        status: (if enabled { "active" } else { "inactive" }).to_string(),
        enabled,
        tools: Vec::new(),
        connection_type: "http".to_string(),
        url: url.to_string(),
        timeout_seconds: timeout,
        auth_type: "none".to_string(),
        auth_header: String::new(),
        auth_ref: String::new(),
    }
}

pub fn unique_bot(label: &str) -> String {
    format!("4339-{label}-{}", std::process::id())
}
