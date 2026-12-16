//! Minimal HTTP server helpers for the local loopback fixtures.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;

pub struct Request {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        let lower = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(key, _)| key == &lower)
            .map(|(_, value)| value.as_str())
    }

    pub fn route_path(&self) -> String {
        let raw = self.path.as_str();
        let without_fragment = raw.split('#').next().unwrap_or(raw);
        without_fragment
            .split('?')
            .next()
            .unwrap_or(without_fragment)
            .to_string()
    }
}

fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer
        .windows(4)
        .position(|window| window == &b"\r\n\r\n"[..])
}

pub fn read_request(stream: &mut TcpStream) -> Result<Option<Request>, String> {
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        if let Some(position) = find_header_end(&buffer) {
            break position;
        }
        if buffer.len() > 128 * 1024 {
            return Err("request headers too large".to_string());
        }
        let read = stream
            .read(&mut chunk)
            .map_err(|error| error.to_string())?;
        if read == 0 {
            if buffer.is_empty() {
                return Ok(None);
            }
            return Err("incomplete request".to_string());
        }
        buffer.extend_from_slice(&chunk[..read]);
    };
    let header_text = String::from_utf8_lossy(&buffer[..header_end]).into_owned();
    let mut lines = header_text.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let path = parts.next().unwrap_or("/").to_string();
    let mut headers = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            headers.push((key.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let content_length = headers
        .iter()
        .find(|(key, _)| key == "content-length")
        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
        .unwrap_or(0);
    let mut body: Vec<u8> = buffer[header_end + 4..].to_vec();
    while body.len() < content_length {
        let read = stream
            .read(&mut chunk)
            .map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(content_length);
    Ok(Some(Request {
        method,
        path,
        headers,
        body,
    }))
}

pub fn write_head(
    stream: &mut TcpStream,
    status: u16,
    headers: &[(&str, String)],
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "OK",
    };
    let mut head = format!("HTTP/1.1 {status} {reason}\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.flush()
}

pub fn write_json(
    stream: &mut TcpStream,
    status: u16,
    payload: &serde_json::Value,
) -> std::io::Result<()> {
    let body = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    write_json_bytes(stream, status, body.as_bytes())
}

pub fn write_json_bytes(stream: &mut TcpStream, status: u16, body: &[u8]) -> std::io::Result<()> {
    write_head(
        stream,
        status,
        &[
            ("Content-Type", "application/json; charset=utf-8".to_string()),
            ("Content-Length", body.len().to_string()),
            ("Connection", "close".to_string()),
        ],
    )?;
    stream.write_all(body)?;
    stream.flush()
}

pub fn serve_http<F>(host: &str, port: u16, handler: F) -> Result<(), String>
where
    F: Fn(Request, &mut TcpStream) + Send + Sync + 'static,
{
    let listener = TcpListener::bind((host, port)).map_err(|error| error.to_string())?;
    let handler = Arc::new(handler);
    loop {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let handler = Arc::clone(&handler);
                let result = std::thread::Builder::new().spawn(move || {
                    let outcome = match read_request(&mut stream) {
                        Ok(Some(request)) => {
                            (*handler)(request, &mut stream);
                            Ok(())
                        }
                        Ok(None) => Ok(()),
                        Err(error) => Err(error),
                    };
                    let _ = outcome;
                    let _ = stream.shutdown(std::net::Shutdown::Both);
                });
                if result.is_err() {
                    continue;
                }
            }
            Err(_) => {
                continue;
            }
        }
    }
}
