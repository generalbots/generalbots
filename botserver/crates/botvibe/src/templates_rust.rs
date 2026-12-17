//! Built-in Rust/Cargo starter content (#4521), split from `templates.rs` to
//! respect the 450-line file limit.

pub(crate) const RUST_CARGO_TOML: &str = r#"[package]
name = "vibe-rust-app"
version = "0.1.0"
edition = "2021"

[dependencies]
"#;

pub(crate) const RUST_MAIN_RS: &str = r#"use std::io::{Read, Write};
use std::net::TcpListener;

fn main() -> std::io::Result<()> {
    let port = std::env::var("PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(3000);
    let listener = TcpListener::bind(("0.0.0.0", port))?;
    println!("rust starter listening on http://0.0.0.0:{port}");
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else {
            continue;
        };
        let mut buffer = [0u8; 1024];
        let read = stream.read(&mut buffer).unwrap_or(0);
        let request = String::from_utf8_lossy(&buffer[..read]);
        let (status, content_type, body) = if request.starts_with("GET /health") {
            ("200 OK", "application/json", "{\"status\":\"ok\"}")
        } else {
            (
                "200 OK",
                "text/html; charset=utf-8",
                "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Vibe Rust</title><style>body{margin:0;min-height:100vh;display:grid;place-items:center;background:#0d1117;color:#e6edf3;font:16px system-ui,sans-serif}main{max-width:520px;padding:32px;border:1px solid #30363d;border-radius:18px;background:#161b22;text-align:center}h1{color:#84d669}p{color:#8b949e}code{background:#0d1117;padding:2px 8px;border-radius:6px}</style></head><body><main><h1>Vibe Rust</h1><p>This is the starter for <strong>Rust / Cargo</strong> projects. Edit <code>src/main.rs</code> in the Editor to build your service, then press <strong>Run</strong> again.</p></main></body></html>",
            )
        };
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
    }
    Ok(())
}
"#;
