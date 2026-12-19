use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;

pub struct Request {
    pub method: String,
    pub target: String,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
    pub body_error: bool,
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        _ => "OK",
    }
}

pub fn header(request: &Request, name: &str) -> String {
    request
        .headers
        .get(&name.to_ascii_lowercase())
        .cloned()
        .unwrap_or_default()
}

pub fn read_request(reader: &mut BufReader<TcpStream>) -> io::Result<Option<Request>> {
    let mut first_line = String::new();
    let bytes = reader.read_line(&mut first_line)?;
    if bytes == 0 {
        return Ok(None);
    }
    let trimmed = first_line.trim_end_matches(&['\r', '\n'][..]);
    let mut parts = trimmed.split_whitespace();
    let method = match parts.next() {
        Some(value) => value.to_string(),
        None => return Ok(None),
    };
    let target = parts.next().unwrap_or("/").to_string();
    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        let count = reader.read_line(&mut line)?;
        if count == 0 {
            break;
        }
        let clean = line.trim_end_matches(&['\r', '\n'][..]);
        if clean.is_empty() {
            break;
        }
        if let Some((name, value)) = clean.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    let mut body = Vec::new();
    let mut body_error = false;
    let transfer = headers
        .get("transfer-encoding")
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default();
    if transfer.contains("chunked") {
        loop {
            let mut line = String::new();
            let count = match reader.read_line(&mut line) {
                Ok(count) => count,
                Err(_) => {
                    body_error = true;
                    break;
                }
            };
            if count == 0 {
                break;
            }
            let size_text = line
                .trim_end_matches(&['\r', '\n'][..])
                .split(';')
                .next()
                .unwrap_or("")
                .trim();
            let size = match usize::from_str_radix(size_text, 16) {
                Ok(size) => size,
                Err(_) => break,
            };
            if size == 0 {
                loop {
                    let mut tail = String::new();
                    let count = reader.read_line(&mut tail);
                    match count {
                        Ok(0) => break,
                        Ok(_) => {
                            let clean = tail.trim_end_matches(&['\r', '\n'][..]);
                            if clean.is_empty() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                break;
            }
            let mut chunk = vec![0u8; size];
            if reader.read_exact(&mut chunk).is_err() {
                body_error = true;
                break;
            }
            body.extend_from_slice(&chunk);
            let mut crlf = [0u8; 2];
            if reader.read_exact(&mut crlf).is_err() {
                body_error = true;
                break;
            }
        }
    } else {
        let length_text = headers
            .get("content-length")
            .cloned()
            .unwrap_or_else(|| "0".to_string());
        let length = length_text.trim().parse::<usize>().unwrap_or(0);
        if length > 0 {
            let mut chunk = vec![0u8; length];
            let mut read = 0;
            while read < length {
                match reader.read(&mut chunk[read..]) {
                    Ok(0) => break,
                    Ok(count) => read += count,
                    Err(_) => {
                        body_error = true;
                        break;
                    }
                }
            }
            chunk.truncate(read);
            body = chunk;
        }
    }
    Ok(Some(Request {
        method,
        target,
        headers,
        body,
        body_error,
    }))
}

pub fn write_head(
    stream: &mut TcpStream,
    status: u16,
    headers: &[(String, String)],
) -> io::Result<()> {
    let mut head = format!("HTTP/1.1 {status} {}\r\n", reason_phrase(status));
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.flush()
}

pub fn write_response(
    stream: &mut TcpStream,
    status: u16,
    headers: &[(String, String)],
    body: &[u8],
) -> io::Result<()> {
    write_head(stream, status, headers)?;
    if !body.is_empty() {
        stream.write_all(body)?;
    }
    stream.flush()
}

pub fn json_headers(length: usize) -> Vec<(String, String)> {
    vec![
        ("Content-Type".to_string(), "application/json".to_string()),
        ("Content-Length".to_string(), length.to_string()),
    ]
}

pub fn empty_headers(length: usize) -> Vec<(String, String)> {
    vec![("Content-Length".to_string(), length.to_string())]
}
