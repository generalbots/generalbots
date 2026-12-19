use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub fn root() -> PathBuf {
    if let Ok(value) = env::var("GB_ROOT") {
        if !value.is_empty() {
            return PathBuf::from(value);
        }
    }
    let candidate = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::canonicalize(&candidate).unwrap_or(candidate)
}

pub fn read_repo(relative: &str) -> Result<String, String> {
    let path = root().join(relative);
    fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))
}

pub fn read_suite(relative: &str) -> Result<String, String> {
    read_repo(&format!("botui/ui/suite/{relative}"))
}

pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());
    let mut chunk = [0u8; 64];
    let mut offset = 0;
    while offset < message.len() {
        chunk.copy_from_slice(&message[offset..offset + 64]);
        let mut w = [0u32; 80];
        for (index, word) in w.iter_mut().take(16).enumerate() {
            let base = index * 4;
            *word = u32::from_be_bytes([
                chunk[base],
                chunk[base + 1],
                chunk[base + 2],
                chunk[base + 3],
            ]);
        }
        for index in 16..80 {
            w[index] = (w[index - 3] ^ w[index - 8] ^ w[index - 14] ^ w[index - 16])
                .rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (index, word) in w.iter().enumerate() {
            let (f, k) = match index {
                0..=19 => ((b & c) | ((!b) & d), 0x5a827999),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        offset += 64;
    }
    let mut out = [0u8; 20];
    for (index, word) in h.iter().enumerate() {
        out[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn base64_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut index = 0;
    while index + 3 <= data.len() {
        let value = ((data[index] as u32) << 16)
            | ((data[index + 1] as u32) << 8)
            | data[index + 2] as u32;
        out.push(ALPHABET[((value >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 12) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 6) & 63) as usize] as char);
        out.push(ALPHABET[(value & 63) as usize] as char);
        index += 3;
    }
    let remaining = data.len() - index;
    if remaining == 1 {
        let value = (data[index] as u32) << 16;
        out.push(ALPHABET[((value >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 12) & 63) as usize] as char);
        out.push('=');
        out.push('=');
    } else if remaining == 2 {
        let value = ((data[index] as u32) << 16) | ((data[index + 1] as u32) << 8);
        out.push(ALPHABET[((value >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 12) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 6) & 63) as usize] as char);
        out.push('=');
    }
    out
}

pub fn random_bytes(length: usize) -> Vec<u8> {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_nanos() as u64)
        .unwrap_or(0);
    let mut state = nanos
        ^ (std::process::id() as u64).rotate_left(17)
        ^ COUNTER.fetch_add(0x9e3779b97f4a7c15, Ordering::SeqCst);
    let mut out = Vec::with_capacity(length);
    while out.len() < length {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        for byte in state.to_le_bytes() {
            if out.len() < length {
                out.push(byte);
            }
        }
    }
    out
}

pub fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')');
        if keep {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrl {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub path: String,
}

pub fn parse_url(url: &str, default_port: u16) -> Result<ParsedUrl, String> {
    let (scheme, rest) = match url.find("://") {
        Some(index) => (&url[..index], &url[index + 3..]),
        None => return Err(format!("invalid URL: {url}")),
    };
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], rest[index..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port_text) = match authority.rfind(':') {
        Some(index) => (&authority[..index], Some(&authority[index + 1..])),
        None => (authority, None),
    };
    if host.is_empty() {
        return Err(format!("invalid URL: {url}"));
    }
    let port = match port_text {
        Some(text) => text
            .parse::<u16>()
            .map_err(|_| format!("invalid port in URL: {url}"))?,
        None => default_port,
    };
    Ok(ParsedUrl {
        scheme: scheme.to_ascii_lowercase(),
        host: host.to_string(),
        port,
        path,
    })
}

#[derive(Debug, Clone)]
pub struct HttpError {
    pub code: String,
    pub message: String,
}

impl HttpError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: String,
}

pub fn http_request(
    url: &str,
    method: &str,
    headers: &[(&str, &str)],
    timeout_ms: u64,
    max_body: Option<(usize, &str)>,
) -> Result<HttpResponse, HttpError> {
    let parsed = parse_url(url, 80).map_err(|message| HttpError::new("INVALID_URL", message))?;
    let address = format!("{}:{}", parsed.host, parsed.port)
        .to_socket_addrs()
        .map_err(|error| HttpError::new("NETWORK", error.to_string()))?
        .next()
        .ok_or_else(|| HttpError::new("NETWORK", format!("cannot resolve {}", parsed.host)))?;
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(timeout_ms))
        .map_err(|error| HttpError::new("NETWORK", error.to_string()))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(timeout_ms)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(timeout_ms)));
    let mut request = format!(
        "{method} {} HTTP/1.1\r\nHost: {}:{}\r\nConnection: close\r\n",
        parsed.path, parsed.host, parsed.port
    );
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(|error| HttpError::new("NETWORK", error.to_string()))?;
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_end = loop {
        if let Some(position) = find_bytes(&buffer, b"\r\n\r\n") {
            break position;
        }
        match stream.read(&mut chunk) {
            Ok(0) => {
                if buffer.is_empty() {
                    return Err(HttpError::new("NETWORK", "connection closed before response"));
                }
                break buffer.len();
            }
            Ok(count) => buffer.extend_from_slice(&chunk[..count]),
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.kind() == std::io::ErrorKind::TimedOut =>
            {
                return Err(HttpError::new("TIMEOUT", "request timed out"));
            }
            Err(error) => return Err(HttpError::new("NETWORK", error.to_string())),
        }
    };
    let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse::<u16>().ok())
        .ok_or_else(|| HttpError::new("HTTP_INVALID", "invalid HTTP status line"))?;
    let mut parsed_headers = HashMap::new();
    for line in lines {
        if let Some(index) = line.find(':') {
            parsed_headers.insert(
                line[..index].trim().to_ascii_lowercase(),
                line[index + 1..].trim().to_string(),
            );
        }
    }
    let expected_length = parsed_headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok());
    let mut body = if header_end < buffer.len() {
        buffer[header_end + 4..].to_vec()
    } else {
        Vec::new()
    };
    if let Some(max) = max_body {
        if body.len() > max.0 {
            return Err(HttpError::new("TOO_LARGE", max.1));
        }
    }
    while expected_length.map_or(true, |length| body.len() < length) {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => {
                body.extend_from_slice(&chunk[..count]);
                if let Some(max) = max_body {
                    if body.len() > max.0 {
                        return Err(HttpError::new("TOO_LARGE", max.1));
                    }
                }
            }
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.kind() == std::io::ErrorKind::TimedOut =>
            {
                return Err(HttpError::new("TIMEOUT", "request timed out"));
            }
            Err(error) => return Err(HttpError::new("NETWORK", error.to_string())),
        }
    }
    Ok(HttpResponse {
        status,
        headers: parsed_headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

pub fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|window| window == needle)
}

pub fn dead_port() -> Option<u16> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").ok()?;
    let port = listener.local_addr().ok()?.port();
    drop(listener);
    Some(port)
}

pub struct TestServer {
    pub port: u16,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl TestServer {
    pub fn start<F>(handler: F) -> Option<Self>
    where
        F: Fn(&str, &str, &[u8]) -> (u16, String, String) + Send + Sync + 'static,
    {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").ok()?;
        listener.set_nonblocking(true).ok()?;
        let port = listener.local_addr().ok()?.port();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let thread_stop = std::sync::Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            let handler = std::sync::Arc::new(handler);
            while !thread_stop.load(std::sync::atomic::Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _addr)) => {
                        handle_http_connection(stream, handler.as_ref());
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Some(Self {
            port,
            stop,
            handle: Some(handle),
        })
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn handle_http_connection<F>(mut stream: TcpStream, handler: &F)
where
    F: Fn(&str, &str, &[u8]) -> (u16, String, String),
{
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1000)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1000)));
    let mut request = Vec::new();
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        if let Some(position) = find_bytes(&request, b"\r\n\r\n") {
            break Some(position);
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break None,
            Ok(count) => request.extend_from_slice(&chunk[..count]),
        }
    };
    let Some(header_end) = header_end else { return; };
    let head = String::from_utf8_lossy(&request[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let path = parts.next().unwrap_or("/");
    let content_length = lines
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = request[header_end + 4..].to_vec();
    while body.len() < content_length {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(count) => body.extend_from_slice(&chunk[..count]),
        }
    }
    if body.len() > content_length {
        body.truncate(content_length);
    }
    let body = &body;
    let (status, content_type, response_body) = handler(method, path, body);
    let response = format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response_body}",
        response_body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.shutdown(std::net::Shutdown::Both);
}

