use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};

const MAX_REQUEST_BYTES: u64 = 16 * 1024;

pub(super) struct Request {
    method: String,
    target: String,
}

impl Request {
    pub(super) fn read(reader: impl BufRead) -> io::Result<Option<Self>> {
        let mut reader = reader.take(MAX_REQUEST_BYTES);
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let mut fields = line.split_ascii_whitespace();
        let Some(method) = fields.next() else {
            return Err(invalid_request());
        };
        let Some(target) = fields.next() else {
            return Err(invalid_request());
        };
        if !matches!(fields.next(), Some("HTTP/1.0" | "HTTP/1.1")) || fields.next().is_some() {
            return Err(invalid_request());
        }
        let request = Self {
            method: method.into(),
            target: target.into(),
        };
        // Drain the bounded header section before responding and closing the socket.
        let mut header = Vec::new();
        loop {
            header.clear();
            if reader.read_until(b'\n', &mut header)? == 0 {
                return Err(invalid_request());
            }
            if matches!(header.as_slice(), b"\r\n" | b"\n") {
                return Ok(Some(request));
            }
        }
    }
}

fn invalid_request() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "malformed or oversized HTTP request",
    )
}

pub(super) fn bad_request(output: impl Write) -> io::Result<()> {
    error_response(output, false, "400 Bad Request")
}

pub(super) fn serve(mut output: impl Write, root: &Path, request: Request) -> io::Result<()> {
    let head = request.method == "HEAD";
    if !head && request.method != "GET" {
        let body = b"405 Method Not Allowed\n";
        write_headers(
            &mut output,
            "405 Method Not Allowed",
            "text/plain; charset=utf-8",
            body.len() as u64,
            Some(("Allow", "GET, HEAD")),
        )?;
        return output.write_all(body);
    }
    let Some((url_path, query, relative)) = split_target(&request.target) else {
        return error_response(output, head, "400 Bad Request");
    };
    let Some(path) = resolve_inside(root, &root.join(relative)) else {
        return error_response(output, head, "404 Not Found");
    };
    if path.is_dir() {
        if !url_path.ends_with('/') {
            let mut location = format!("{url_path}/");
            if let Some(query) = query {
                location.push('?');
                location.push_str(query);
            }
            return write_headers(
                output,
                "301 Moved Permanently",
                "text/plain; charset=utf-8",
                0,
                Some(("Location", &location)),
            );
        }
        for index in ["index.html", "index.htm"] {
            if let Some(index) =
                resolve_inside(root, &path.join(index)).filter(|index| index.is_file())
            {
                return serve_file(output, head, &index);
            }
        }
        return serve_listing(output, head, root, &path, url_path);
    }
    if !path.is_file() || url_path.ends_with('/') {
        return error_response(output, head, "404 Not Found");
    }
    serve_file(output, head, &path)
}

fn resolve_inside(root: &Path, requested: &Path) -> Option<PathBuf> {
    requested
        .canonicalize()
        .ok()
        .filter(|path| path.starts_with(root))
}

fn split_target(target: &str) -> Option<(&str, Option<&str>, PathBuf)> {
    if !target.starts_with('/')
        || target.starts_with("//")
        || !target
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && byte != b'#')
    {
        return None;
    }
    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (target, None),
    };
    let mut relative = PathBuf::new();
    for component in path.split('/').filter(|part| !part.is_empty()) {
        let component = decode_component(component)?;
        if component == "."
            || component == ".."
            || component
                .chars()
                .any(|character| matches!(character, '/' | '\\' | ':') || character.is_control())
        {
            return None;
        }
        relative.push(component);
    }
    Some((path, query, relative))
}

fn decode_component(component: &str) -> Option<String> {
    let mut bytes = component.bytes();
    let mut decoded = Vec::with_capacity(component.len());
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let high = char::from(bytes.next()?).to_digit(16)?;
            let low = char::from(bytes.next()?).to_digit(16)?;
            decoded.push((high * 16 + low) as u8);
        } else {
            decoded.push(byte);
        }
    }
    String::from_utf8(decoded).ok()
}

fn serve_file(mut output: impl Write, head: bool, path: &Path) -> io::Result<()> {
    let Ok(file) = File::open(path) else {
        return error_response(output, head, "404 Not Found");
    };
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return error_response(output, head, "404 Not Found");
    }
    let length = metadata.len();
    write_headers(&mut output, "200 OK", mime_type(path), length, None)?;
    if !head {
        io::copy(&mut file.take(length), &mut output)?;
    }
    Ok(())
}

fn serve_listing(
    mut output: impl Write,
    head: bool,
    root: &Path,
    directory: &Path,
    url_path: &str,
) -> io::Result<()> {
    let Ok(entries) = fs::read_dir(directory) else {
        return error_response(output, head, "404 Not Found");
    };
    let mut links = Vec::new();
    for entry in entries.flatten() {
        let Some(path) = resolve_inside(root, &entry.path()) else {
            continue;
        };
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        links.push((name, path.is_dir()));
    }
    links.sort_unstable();
    let mut body = String::from(
        "<!doctype html><meta charset=\"utf-8\"><title>Directory listing</title><h1>Directory listing</h1><ul>",
    );
    if url_path != "/" {
        body.push_str("<li><a href=\"../\">../</a></li>");
    }
    for (name, directory) in links {
        let ending = if directory { "/" } else { "" };
        let href = encode_component(&name);
        let label = escape_html(&name);
        let _ = write!(
            body,
            "<li><a href=\"{href}{ending}\">{label}{ending}</a></li>"
        );
    }
    body.push_str("</ul>\n");
    write_headers(
        &mut output,
        "200 OK",
        "text/html; charset=utf-8",
        body.len() as u64,
        None,
    )?;
    if !head {
        output.write_all(body.as_bytes())?;
    }
    Ok(())
}

fn encode_component(component: &str) -> String {
    let mut encoded = String::new();
    for byte in component.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn mime_type(path: &Path) -> &'static str {
    let extension = path.extension().and_then(|extension| extension.to_str());
    match extension.map(str::to_ascii_lowercase).as_deref() {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("json" | "map") => "application/json",
        Some("webmanifest") => "application/manifest+json",
        Some("wasm") => "application/wasm",
        Some("xml") => "application/xml",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("avif") => "image/avif",
        Some("ico") => "image/x-icon",
        Some("icns") => "image/icns",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("pfb") => "application/x-font-type1",
        Some("mp3") => "audio/mpeg",
        Some("ogg") => "audio/ogg",
        Some("wav") => "audio/wav",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("pdf") => "application/pdf",
        Some("txt" | "md" | "py") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn write_headers(
    mut output: impl Write,
    status: &str,
    mime: &str,
    length: u64,
    extra: Option<(&str, &str)>,
) -> io::Result<()> {
    write!(
        output,
        "HTTP/1.0 {status}\r\nContent-Type: {mime}\r\nContent-Length: {length}\r\nCache-Control: no-store\r\nConnection: close\r\n",
    )?;
    if let Some((name, value)) = extra {
        write!(output, "{name}: {value}\r\n")?;
    }
    output.write_all(b"\r\n")
}

fn error_response(mut output: impl Write, head: bool, status: &str) -> io::Result<()> {
    let body = format!("{status}\n");
    write_headers(
        &mut output,
        status,
        "text/plain; charset=utf-8",
        body.len() as u64,
        None,
    )?;
    if !head {
        output.write_all(body.as_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
