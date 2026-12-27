//! Transport seam for Discord API calls so the existing channel provider and
//! the Integrations publishing adapter share one request/response path and
//! offline tests can replace network I/O.

use std::future::Future;
use std::pin::Pin;

/// Upper bound for Discord JSON responses (messages, channels, guilds).
pub const JSON_RESPONSE_CAP: usize = 512 * 1024;

/// One file attached to a Discord message or webhook execution.
#[derive(Debug, Clone)]
pub struct DiscordFile {
    pub filename: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
    pub description: Option<String>,
}

/// Provider-neutral request handed to a [`DiscordTransport`].
#[derive(Clone)]
pub struct DiscordRequest {
    pub method: reqwest::Method,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub json_body: Option<Vec<u8>>,
    /// Non-empty means the request is sent as `multipart/form-data` with
    /// `payload_json` plus `files[0]`, `files[1]`, ... parts.
    pub files: Vec<DiscordFile>,
    pub response_cap: usize,
}

#[derive(Clone, Debug)]
pub struct DiscordResponse {
    pub status: u16,
    pub body: Vec<u8>,
    pub retry_after: Option<u64>,
}

impl DiscordResponse {
    pub fn text_lossy(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// Narrow transport abstraction used by the Discord provider.
pub trait DiscordTransport: Send + Sync {
    fn send<'a>(
        &'a self,
        request: DiscordRequest,
    ) -> Pin<Box<dyn Future<Output = Result<DiscordResponse, String>> + Send + 'a>>;
}

/// Production transport backed by the shared `reqwest` client.
pub struct ReqwestDiscordTransport {
    client: reqwest::Client,
}

impl ReqwestDiscordTransport {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }
}

impl Default for ReqwestDiscordTransport {
    fn default() -> Self {
        Self::new()
    }
}

fn parse_retry_after(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if let Ok(whole) = trimmed.parse::<u64>() {
        return Some(whole);
    }
    trimmed
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|value| value.ceil() as u64)
}

impl DiscordTransport for ReqwestDiscordTransport {
    fn send<'a>(
        &'a self,
        request: DiscordRequest,
    ) -> Pin<Box<dyn Future<Output = Result<DiscordResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            let mut builder = self
                .client
                .request(request.method.clone(), request.url.as_str());
            for (name, value) in &request.headers {
                builder = builder.header(*name, value.as_str());
            }
            if request.files.is_empty() {
                if let Some(body) = request.json_body {
                    builder = builder.body(body);
                }
            } else {
                let payload = match request.json_body.as_deref() {
                    Some(bytes) => String::from_utf8_lossy(bytes).into_owned(),
                    None => "{}".to_string(),
                };
                let mut form = reqwest::multipart::Form::new().text("payload_json", payload);
                for (index, file) in request.files.iter().enumerate() {
                    let part = match reqwest::multipart::Part::bytes(file.bytes.clone())
                        .file_name(file.filename.clone())
                        .mime_str(&file.content_type)
                    {
                        Ok(part) => part,
                        Err(_) => {
                            return Err("discord multipart request could not be prepared".to_string())
                        }
                    };
                    form = form.part(format!("files[{index}]"), part);
                }
                builder = builder.multipart(form);
            }
            let response = match builder.send().await {
                Ok(response) => response,
                Err(_) => return Err("discord request failed".to_string()),
            };
            let status = response.status().as_u16();
            let retry_after = response
                .headers()
                .get("retry-after")
                .and_then(|value| value.to_str().ok())
                .and_then(parse_retry_after);
            let body = match response.bytes().await {
                Ok(bytes) => bytes.to_vec(),
                Err(_) => return Err("discord response could not be read".to_string()),
            };
            if body.len() > request.response_cap {
                return Err("invalid_response: discord response exceeded the size limit".to_string());
            }
            Ok(DiscordResponse {
                status,
                body,
                retry_after,
            })
        })
    }
}
