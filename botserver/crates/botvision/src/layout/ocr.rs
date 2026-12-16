//! OCR engine seam for the layout parser (#3091).
//!
//! The engine is the model/OCR component already registered in the stack:
//! `botmodels`, reached over the canonical internal URL constant. The trait
//! keeps the parser testable without a running engine and lets the caller
//! decide *when* a scan is worth an engine round-trip.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use botcore::InternalUrls as Urls;

use super::types::BoundingBox;

/// One box the engine reported. `normalized` is true when every component is
/// already in `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EngineBox {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub normalized: bool,
}

impl EngineBox {
    /// Converts to a normalised box using the page's pixel size.
    pub fn to_bbox(self, page_width: f32, page_height: f32) -> Option<BoundingBox> {
        if self.normalized {
            return Some(BoundingBox::from_corners(
                self.x0, self.y0, self.x1, self.y1,
            ));
        }
        if page_width <= 0.0 || page_height <= 0.0 {
            return None;
        }
        Some(BoundingBox::from_corners(
            self.x0 / page_width,
            self.y0 / page_height,
            self.x1 / page_width,
            self.y1 / page_height,
        ))
    }
}

/// One cell of a table the engine reported.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineCell {
    pub row: u32,
    pub column: u32,
    pub text: String,
    pub bbox: Option<EngineBox>,
}

/// One region the engine reported.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineRegion {
    pub page: Option<u32>,
    pub text: String,
    pub bbox: Option<EngineBox>,
    /// Engine-side classification, when it reports one.
    pub label: Option<String>,
    pub confidence: Option<f32>,
    /// Table cells, when the region is a table.
    pub cells: Vec<EngineCell>,
    /// True when this entry came from the engine's word list (#4000). Words
    /// feed the review queue and never become layout blocks.
    pub word: bool,
}

/// One page of engine output.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EnginePage {
    pub page: Option<u32>,
    pub text: String,
    pub regions: Vec<EngineRegion>,
}

/// Everything the engine answered for one request.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EngineResponse {
    pub pages: Vec<EnginePage>,
}

/// One layout request to the engine.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineRequest {
    pub document_id: String,
    pub file_name: String,
    pub mime_type: String,
    pub data: Vec<u8>,
    /// Page the caller wants, when it can name one.
    pub page: Option<u32>,
    pub language: Option<String>,
}

/// Why an engine call did not produce a layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineFailure {
    NotConfigured,
    Transport,
    Http(u16),
    Malformed,
}

impl EngineFailure {
    /// Client-safe sentence; never echoes the upstream body or URL.
    pub fn message(&self) -> String {
        match self {
            Self::NotConfigured => "layout engine is not configured".to_string(),
            Self::Transport => "layout engine could not be reached".to_string(),
            Self::Http(status) => format!("layout engine answered HTTP {status}"),
            Self::Malformed => "layout engine returned an unusable answer".to_string(),
        }
    }
}

/// Future returned by [`LayoutOcrEngine::recognize`].
pub type EngineFuture<'a> =
    Pin<Box<dyn Future<Output = Result<EngineResponse, EngineFailure>> + Send + 'a>>;

/// Anything that can recognise a page of a document.
pub trait LayoutOcrEngine: Send + Sync {
    /// Recognises `request`; the returned future borrows both.
    fn recognize<'a>(&'a self, request: &'a EngineRequest) -> EngineFuture<'a>;

    /// False when the engine has no address, so the caller can skip the call.
    fn is_configured(&self) -> bool;
}

/// Engine bound to the `botmodels` base URL of this deployment.
pub struct ReqwestOcrEngine {
    base_url: String,
    api_key: Option<String>,
    language: Option<String>,
    timeout: Duration,
    client: reqwest::Client,
}

impl ReqwestOcrEngine {
    /// How long one engine call may take: a multi-page scan is slow.
    pub const ENGINE_TIMEOUT_SECS: u64 = 180;

    /// Builds the engine from the installer-owned BotModels endpoint. The
    /// address is the stack default or the per-bot `botmodels-host` — never
    /// `BOTMODELS_HOST`/`BOTMODELS_PORT` (#3243). The credential is Vault-owned
    /// (#3242); a transient Vault timeout falls back to the local BotModels key
    /// instead of sending no key, which answered every OCR call with HTTP 422.
    pub fn from_stack() -> Option<Self> {
        let base_url = botcore::config::botmodels_base_url();
        let api_key = botcoresecrets::botmodels_key_blocking();
        Some(Self::new(base_url, Some(api_key), None))
    }

    /// Accepts a full URL or a bare `host[:port]`, as the stack configures it.
    pub fn new(base_url: String, api_key: Option<String>, language: Option<String>) -> Self {
        let host = base_url.trim().trim_end_matches('/').to_string();
        let resolved = if host.starts_with("http://") || host.starts_with("https://") {
            host
        } else if host.is_empty() {
            String::new()
        } else {
            let port = botcore::config::botmodels_port();
            let host = if host == "0.0.0.0" {
                "127.0.0.1".to_string()
            } else {
                host
            };
            format!("http://{host}:{port}")
        };
        Self {
            base_url: resolved,
            api_key,
            language,
            timeout: Duration::from_secs(Self::ENGINE_TIMEOUT_SECS),
            client: reqwest::Client::new(),
        }
    }
}

impl LayoutOcrEngine for ReqwestOcrEngine {
    fn recognize<'a>(&'a self, request: &'a EngineRequest) -> EngineFuture<'a> {
        Box::pin(async move {
            if self.base_url.is_empty() {
                return Err(EngineFailure::NotConfigured);
            }
            let part = reqwest::multipart::Part::bytes(request.data.clone())
                .file_name(request.file_name.clone())
                .mime_str(&request.mime_type)
                .map_err(|error| {
                    log::warn!("layout engine: multipart body refused: {error}");
                    EngineFailure::Malformed
                })?;
            let mut form = reqwest::multipart::Form::new().part("file", part);
            if let Some(page) = request.page {
                form = form.text("page", page.to_string());
            }
            if let Some(language) = self.language.as_ref().or(request.language.as_ref()) {
                // BotModels' OCR form field is `language`; `lang` was ignored
                // and every call silently ran as English.
                form = form.text("language", language.clone());
            }

            let mut call = self
                .client
                .post(format!("{}{}", self.base_url, Urls::BOTMODELS_VISION_OCR))
                .timeout(self.timeout)
                .multipart(form);
            if let Some(key) = self.api_key.as_ref() {
                call = call.header("X-API-Key", key.as_str());
            }

            let response = call.send().await.map_err(|error| {
                log::warn!("layout engine: request failed: {error}");
                EngineFailure::Transport
            })?;
            let status = response.status();
            if !status.is_success() {
                log::warn!("layout engine: answered HTTP {}", status.as_u16());
                return Err(EngineFailure::Http(status.as_u16()));
            }
            let payload: serde_json::Value = response.json().await.map_err(|error| {
                log::warn!("layout engine: answer is not JSON: {error}");
                EngineFailure::Malformed
            })?;
            Ok(super::ocr_response::parse(&payload))
        })
    }

    fn is_configured(&self) -> bool {
        !self.base_url.is_empty()
    }
}

/// Engine used when the deployment has no OCR component: every page degrades
/// instead of failing the whole document.
pub struct MissingEngine;

impl LayoutOcrEngine for MissingEngine {
    fn recognize<'a>(&'a self, _request: &'a EngineRequest) -> EngineFuture<'a> {
        Box::pin(async { Err(EngineFailure::NotConfigured) })
    }

    fn is_configured(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod botmodels_secret_tests {
    use super::ReqwestOcrEngine;

    /// The engine authenticates with the Vault key, not `BOTMODELS_API_KEY`.
    #[test]
    fn the_ocr_engine_key_ignores_the_environment() {
        std::env::set_var("BOTMODELS_API_KEY", "environment-owned");
        let engine =
            ReqwestOcrEngine::from_stack().expect("the engine builds from the stack address");
        assert_ne!(engine.api_key.as_deref(), Some("environment-owned"));
    }
}
