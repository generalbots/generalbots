//! BotModels speech-to-text client shared by Meet, Minutes and live rooms.
//!
//! Recording egress writes a WebM file into Drive, so transcription is a
//! server-side upload: the bytes are read from Drive (or arrive as a live
//! audio chunk) and posted as a multipart `file` to BotModels'
//! `/api/speech/totext`. The previous caller posted JSON `{audio_url}` to that
//! route — which only accepts a multipart upload and never saw the recording —
//! so every transcription answered 422 and the room path emitted placeholder
//! text. Both paths now go through this one client.

use std::time::Duration;

use anyhow::{anyhow, Result};
use serde::Deserialize;
use uuid::Uuid;

use botcore::config::ConfigManager;
use botcore::shared::state::AppState;

const DEFAULT_PORT: &str = "8085";
const DEFAULT_BASE: &str = "http://127.0.0.1:8085";
const DEFAULT_KEY: &str = "starter";
const DEFAULT_EXTENSION: &str = "webm";

/// BotModels rejects uploads above 50 MB (`MAX_AUDIO_BYTES` in speech.py).
const MAX_AUDIO_BYTES: usize = 50 * 1024 * 1024;

/// Where the speech service lives and how to authenticate to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SttEndpoint {
    pub base_url: String,
    pub api_key: String,
}

/// What BotModels returns from `/api/speech/totext`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SttResult {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub confidence: Option<f64>,
}

/// The installation-wide BotModels credential (#3242).
///
/// Vault only: `secret/gbo/system/models` field `api_key`. A per-bot
/// `botmodels-api-key` setting still wins where one is configured; the old
/// `BOTMODELS_API_KEY` process variable is ignored. A missing value logs the
/// sanitized position and leaves the caller on [`DEFAULT_KEY`], which is what an
/// unconfigured local BotModels expects.
fn botmodels_api_key_from_vault() -> Option<String> {
    match botcoresecrets::resolve_blocking("BOTMODELS_API_KEY") {
        Ok(key) => Some(key),
        Err(e) => {
            log::debug!("{e}");
            None
        }
    }
}

/// Accepts a bare host (`botmodels`), a host:port pair or a full URL and
/// returns a base URL without a trailing slash.
fn normalize_base(host: Option<&str>, port: &str) -> String {
    let Some(host) = host.map(str::trim).filter(|host| !host.is_empty()) else {
        return DEFAULT_BASE.to_string();
    };
    let host = if host == "0.0.0.0" { "127.0.0.1" } else { host };
    let base = if host.starts_with("http://") || host.starts_with("https://") {
        host.to_string()
    } else {
        format!("http://{host}:{port}")
    };
    base.trim_end_matches('/').to_string()
}

/// MIME type sent with the multipart part. The extension also decides which
/// temporary file BotModels writes, so it must match the audio container.
pub fn mime_for_extension(extension: &str) -> &'static str {
    match extension.to_ascii_lowercase().as_str() {
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "ogg" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "mp4" => "video/mp4",
        _ => "audio/webm",
    }
}

/// Drive keys end with the container (`meet/<id>.webm`); BotModels only reads
/// the extension, so derive a plain upload name from it.
pub fn upload_name_for(key: &str) -> String {
    let extension = key
        .rsplit('.')
        .next()
        .filter(|ext| !ext.is_empty() && ext.len() <= 5)
        .unwrap_or(DEFAULT_EXTENSION)
        .to_ascii_lowercase();
    format!("recording.{extension}")
}

impl SttEndpoint {
    /// Bot config wins (`botmodels-host`/`-port`/`-api-key`), the Vault key is
    /// the installation-wide credential, then the local default. Returns `None`
    /// only when the bot explicitly disables BotModels.
    pub fn resolve(state: &AppState, bot_id: Uuid) -> Option<Self> {
        let cfg = ConfigManager::new(state.conn.clone());

        // `get_config` answers Ok("") for a missing key, so only an explicit
        // false disables the service.
        let enabled = match cfg.get_config(&bot_id, "botmodels-enabled", None) {
            Ok(value) if !value.trim().is_empty() => value.eq_ignore_ascii_case("true"),
            _ => true,
        };
        if !enabled {
            return None;
        }

        // #3243 — the port is the per-bot setting or the installer default.
        let port = cfg
            .get_config(&bot_id, "botmodels-port", Some(DEFAULT_PORT))
            .ok()
            .filter(|port| !port.trim().is_empty())
            .unwrap_or_else(|| botcore::config::botmodels_port().to_string());

        // #3243 — the host is the per-bot setting; the installer default
        // applies when the bot does not name one.
        let host = cfg
            .get_config(&bot_id, "botmodels-host", None)
            .ok()
            .filter(|host| !host.trim().is_empty());

        let api_key = cfg
            .get_config(&bot_id, "botmodels-api-key", None)
            .ok()
            .filter(|key| !key.trim().is_empty())
            .or_else(botmodels_api_key_from_vault)
            .unwrap_or_else(|| DEFAULT_KEY.to_string());

        Some(Self {
            base_url: normalize_base(host.as_deref(), &port),
            api_key,
        })
    }

    /// Resolution for callers that only have the process configuration (the
    /// live-room transcription service is constructed without an AppState).
    /// #3243 — the installer owns the endpoint; the credential is the Vault one
    /// (#3242), never a `BOTMODELS_*` process variable.
    pub fn from_env() -> Self {
        Self {
            base_url: botcore::config::botmodels_base_url(),
            api_key: botmodels_api_key_from_vault().unwrap_or_else(|| DEFAULT_KEY.to_string()),
        }
    }

    /// Uploads audio and returns the recognized text.
    ///
    /// The result keeps an empty `text` when the model heard no speech: the
    /// caller decides whether that is "no speech" (live chunk) or a failed
    /// transcription (a completed recording).
    pub async fn transcribe(
        &self,
        audio: &[u8],
        upload_name: &str,
        language: Option<&str>,
    ) -> Result<SttResult> {
        if audio.is_empty() {
            return Err(anyhow!("there is no audio to transcribe"));
        }
        if audio.len() > MAX_AUDIO_BYTES {
            return Err(anyhow!(
                "the audio is {} MB, above the {} MB speech-to-text limit",
                audio.len() / (1024 * 1024),
                MAX_AUDIO_BYTES / (1024 * 1024)
            ));
        }

        let extension = upload_name.rsplit('.').next().unwrap_or(DEFAULT_EXTENSION);
        let part = reqwest::multipart::Part::bytes(audio.to_vec())
            .file_name(upload_name.to_string())
            .mime_str(mime_for_extension(extension))
            .map_err(|error| anyhow!("could not build the audio upload: {error}"))?;

        let mut form = reqwest::multipart::Form::new().part("file", part);
        if let Some(language) = language
            .map(str::trim)
            .filter(|language| !language.is_empty() && !language.eq_ignore_ascii_case("auto"))
        {
            form = form.text("language", language.to_string());
        }

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(600))
            .build()
            .map_err(|error| anyhow!("could not build the speech-to-text client: {error}"))?;

        let response = client
            .post(format!("{}/api/speech/totext", self.base_url))
            .header("X-API-Key", &self.api_key)
            .multipart(form)
            .send()
            .await
            .map_err(|error| anyhow!("speech-to-text request failed: {error}"))?;

        let status = response.status();
        if !status.is_success() {
            // The body is a sanitized error code from BotModels, never audio
            // content; keep it short so a proxy page cannot flood the log.
            let body = response.text().await.unwrap_or_else(|_| String::new());
            let body: String = body.chars().take(200).collect();
            return Err(anyhow!("speech-to-text answered {status}: {body}"));
        }

        response
            .json::<SttResult>()
            .await
            .map_err(|error| anyhow!("could not read the speech-to-text response: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_url_is_kept_without_trailing_slash() {
        assert_eq!(
            normalize_base(Some("https://speech.example/"), "8085"),
            "https://speech.example"
        );
    }

    #[test]
    fn bare_host_gets_scheme_and_port() {
        assert_eq!(
            normalize_base(Some("botmodels"), "9000"),
            "http://botmodels:9000"
        );
    }

    #[test]
    fn missing_host_falls_back_to_local_default() {
        assert_eq!(normalize_base(None, "8085"), DEFAULT_BASE);
    }

    #[test]
    fn upload_name_follows_the_drive_extension() {
        assert_eq!(upload_name_for("meet/abc.webm"), "recording.webm");
        assert_eq!(upload_name_for("meet/abc.m4a"), "recording.m4a");
        assert_eq!(upload_name_for("meet/abc"), "recording.webm");
        assert_eq!(mime_for_extension("m4a"), "audio/mp4");
    }
}
