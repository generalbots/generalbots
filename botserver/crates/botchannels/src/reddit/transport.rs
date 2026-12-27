//! Transport seam for Reddit OAuth, discovery, submission and media upload.
//!
//! Both the legacy `RedditChannel` connector and the Integrations publishing
//! adapter use the same request/response contract so offline tests can replace
//! network I/O with a deterministic fake transport.

use std::future::Future;
use std::pin::Pin;

/// Upper bound for Reddit JSON responses (listings, about, submit).
pub const JSON_RESPONSE_CAP: usize = 512 * 1024;
/// Upper bound for media asset metadata responses.
pub const MEDIA_RESPONSE_CAP: usize = 1024 * 1024;

/// One file part uploaded to Reddit's media asset target.
#[derive(Clone, Debug)]
pub struct RedditUploadFile {
    /// Multipart form field carrying the file (`file` for Reddit uploads).
    pub field: String,
    pub filename: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// Provider-neutral request handed to a [`RedditTransport`].
#[derive(Clone)]
pub struct RedditRequest {
    pub method: reqwest::Method,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    /// URL-encoded form body or JSON payload bytes.
    pub body: Option<Vec<u8>>,
    /// Non-file multipart fields; ignored when no upload file is present.
    pub multipart_fields: Vec<(String, String)>,
    /// Optional multipart file part.
    pub multipart_file: Option<RedditUploadFile>,
    pub response_cap: usize,
}

/// Capped provider response plus the rate-limit headers callers inspect.
#[derive(Clone, Debug)]
pub struct RedditResponse {
    pub status: u16,
    pub body: Vec<u8>,
    pub headers: Vec<(String, String)>,
}

impl RedditResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn text_lossy(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// Narrow transport abstraction used by the Reddit connector and offline tests.
pub trait RedditTransport: Send + Sync {
    fn send<'a>(
        &'a self,
        request: RedditRequest,
    ) -> Pin<Box<dyn Future<Output = Result<RedditResponse, String>> + Send + 'a>>;
}

/// Production transport backed by a dedicated `reqwest` client.
#[derive(Clone)]
pub struct ReqwestRedditTransport {
    client: reqwest::Client,
}

impl ReqwestRedditTransport {
    pub fn new() -> Self {
        let client = match reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .build()
        {
            Ok(client) => client,
            Err(error) => {
                log::warn!("Reddit HTTP client configuration failed: {error}");
                reqwest::Client::new()
            }
        };
        Self { client }
    }
}

impl Default for ReqwestRedditTransport {
    fn default() -> Self {
        Self::new()
    }
}

async fn read_capped(response: reqwest::Response, cap: usize) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    let mut response = response;
    loop {
        let chunk = tokio::time::timeout(
            std::time::Duration::from_secs(20),
            response.chunk(),
        )
        .await
        .map_err(|_| "provider_request_failed: reddit response timed out".to_string())?
        .map_err(|_| "provider_request_failed: reddit response could not be read".to_string())?;
        let Some(chunk) = chunk else {
            return Ok(body);
        };
        if body.len().saturating_add(chunk.len()) > cap {
            return Err("invalid_response: reddit response exceeded the size limit".to_string());
        }
        body.extend_from_slice(chunk.as_ref());
    }
}

async fn send_multipart(
    builder: reqwest::RequestBuilder,
    request: RedditRequest,
) -> Result<reqwest::Response, String> {
    let file = request
        .multipart_file
        .ok_or_else(|| "invalid_request: reddit upload file is missing".to_string())?;
    let mut form = reqwest::multipart::Form::new();
    for (name, value) in request.multipart_fields {
        form = form.text(name, value);
    }
    let part = reqwest::multipart::Part::bytes(file.bytes)
        .file_name(file.filename)
        .mime_str(&file.content_type)
        .map_err(|_| "invalid_request: reddit upload MIME type is invalid".to_string())?;
    form = form.part(file.field, part);
    builder
        .multipart(form)
        .send()
        .await
        .map_err(|_| "provider_request_failed: reddit upload failed".to_string())
}

impl RedditTransport for ReqwestRedditTransport {
    fn send<'a>(
        &'a self,
        request: RedditRequest,
    ) -> Pin<Box<dyn Future<Output = Result<RedditResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            let mut builder = self
                .client
                .request(request.method.clone(), request.url.as_str());
            for (name, value) in &request.headers {
                builder = builder.header(*name, value.as_str());
            }
            let response = if request.multipart_file.is_some() {
                send_multipart(builder, request.clone()).await?
            } else {
                if let Some(body) = request.body.clone() {
                    builder = builder.body(body);
                }
                builder
                    .send()
                    .await
                    .map_err(|_| "provider_request_failed: reddit request failed".to_string())?
            };
            let status = response.status().as_u16();
            let headers = response
                .headers()
                .iter()
                .filter_map(|(name, value)| {
                    value
                        .to_str()
                        .ok()
                        .map(|text| (name.as_str().to_string(), text.to_string()))
                })
                .collect::<Vec<_>>();
            let body = read_capped(response, request.response_cap).await?;
            Ok(RedditResponse {
                status,
                body,
                headers,
            })
        })
    }
}
