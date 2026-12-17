use anyhow::Result;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const PAGE: &str = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>General Bots Rust App</title><style>body{margin:0;min-height:100vh;display:grid;place-items:center;background:#0d1117;color:#e6edf3;font:16px system-ui,sans-serif}main{max-width:560px;padding:32px;border:1px solid #30363d;border-radius:18px;background:#161b22;text-align:center}h1{color:#84d669}p{color:#8b949e}code{background:#0d1117;padding:2px 8px;border-radius:6px}</style></head><body><main><h1>Hello from General Bots Rust App!</h1><p>This Rust starter listens on <code>PORT</code> (default 3000) and answers <code>/health</code>.</p></main></body></html>";

#[tokio::main]
async fn main() -> Result<()> {
    let port = std::env::var("PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(3000);
    let listener = TcpListener::bind(("0.0.0.0", port)).await?;
    println!("General Bots Rust app listening on http://0.0.0.0:{port}");
    loop {
        let Ok((mut stream, _)) = listener.accept().await else {
            continue;
        };
        tokio::spawn(async move {
            let mut buffer = [0u8; 1024];
            let read = stream.read(&mut buffer).await.unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..read]);
            let (status, content_type, body) = if request.starts_with("GET /health") {
                ("200 OK", "application/json", "{\"status\":\"ok\"}")
            } else {
                ("200 OK", "text/html; charset=utf-8", PAGE)
            };
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.shutdown().await;
        });
    }
}
