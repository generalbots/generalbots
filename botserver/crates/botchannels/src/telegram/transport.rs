//! Transport seam for Telegram Bot API calls.

use std::future::Future;
use std::pin::Pin;

/// Upper bound for Telegram JSON responses (updates, chats, messages).
pub const JSON_RESPONSE_CAP: usize = 512 * 1024;

/// One uploaded media file attached to a multipart Bot API request.
#[derive(Debug, Clone)]
pub struct TelegramFile {
    /// Form field name: `photo` or `video`.
    pub field_name: String,
    pub filename: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// Provider-neutral request handed to a [`TelegramTransport`].
#[derive(Clone)]
pub struct TelegramRequest {
    pub method: reqwest::Method,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub json_body: Option<Vec<u8>>,
    /// Text form fields sent when a multipart request is assembled.
    pub form_fields: Vec<(String, String)>,
    /// Optional multipart file upload.
    pub file: Option<TelegramFile>,
    pub response_cap: usize,
}

#[derive(Clone, Debug)]
pub struct TelegramResponse {
    pub status: u16,
    pub body: Vec<u8>,
    pub retry_after: Option<u64>,
}

impl TelegramResponse {
    pub fn text_lossy(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// Narrow transport abstraction used by the Telegram provider.
pub trait TelegramTransport: Send + Sync {
    fn send<'a>(
        &'a self,
        request: TelegramRequest,
    ) -> Pin<Box<dyn Future<Output = Result<TelegramResponse, String>> + Send + 'a>>;
}

/// Production transport backed by the shared `reqwest` client.
pub struct ReqwestTelegramTransport {
    client: reqwest::Client,
}

impl ReqwestTelegramTransport {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }
}

impl Default for ReqwestTelegramTransport {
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

impl TelegramTransport for ReqwestTelegramTransport {
    fn send<'a>(
        &'a self,
        request: TelegramRequest,
    ) -> Pin<Box<dyn Future<Output = Result<TelegramResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            let TelegramRequest {
                method,
                url,
                headers,
                json_body,
                form_fields,
                file,
                response_cap,
            } = request;
            let mut builder = self.client.request(method, url.as_str());
            for (name, value) in &headers {
                builder = builder.header(*name, value.as_str());
            }
            if form_fields.is_empty() && file.is_none() {
                if let Some(body) = json_body {
                    builder = builder.body(body);
                }
            } else {
                let mut form = reqwest::multipart::Form::new();
                for (key, value) in form_fields {
                    form = form.text(key, value);
                }
                if let Some(file) = file {
                    let part = match reqwest::multipart::Part::bytes(file.bytes)
                        .file_name(file.filename)
                        .mime_str(&file.content_type)
                    {
                        Ok(part) => part,
                        Err(_) => {
                            return Err(
                                "telegram multipart request could not be prepared".to_string()
                            )
                        }
                    };
                    form = form.part(file.field_name, part);
                }
                builder = builder.multipart(form);
            }
            let response = match builder.send().await {
                Ok(response) => response,
                Err(_) => return Err("telegram request failed".to_string()),
            };
            let status = response.status().as_u16();
            let retry_after = response
                .headers()
                .get("retry-after")
                .and_then(|value| value.to_str().ok())
                .and_then(parse_retry_after);
            let body = match response.bytes().await {
                Ok(bytes) => bytes.to_vec(),
                Err(_) => return Err("telegram response could not be read".to_string()),
            };
            if body.len() > response_cap {
                return Err(
                    "invalid_response: telegram response exceeded the size limit".to_string(),
                );
            }
            Ok(TelegramResponse {
                status,
                body,
                retry_after,
            })
        })
    }
}
