use std::sync::Arc;
use botcore::InternalUrls as Urls;
use botlib::models::Attachment;
use botbasic_types::BasicRuntime;
use uuid::Uuid;

use super::types::InputType;
use super::validators::validate_input;

use botsecurity_core::validation::{fetch_user_url, FetchPolicy};

/// Downloads an attachment URL that arrived with a channel message.
///
/// #2131 — the URL is caller-supplied, so the shared SSRF guard decides what
/// may be fetched: public http(s) only, redirects re-validated per hop, and a
/// byte cap so a huge attachment cannot exhaust memory.
async fn download_attachment(url: &str) -> Result<Vec<u8>, String> {
    let policy = FetchPolicy::default()
        .with_timeout(std::time::Duration::from_secs(60))
        .with_max_bytes(32 * 1024 * 1024);
    let response = fetch_user_url(url, &policy).await.map_err(|e| {
        log::warn!(
            "hearing: refused attachment URL ({}): {}",
            e.kind().as_str(),
            e.detail()
        );
        e.to_string()
    })?;
    if !response.is_success() {
        return Err(format!("attachment URL answered HTTP {}", response.status));
    }
    Ok(response.body)
}

pub async fn process_hear_input(
    state: &Arc<dyn BasicRuntime>,
    session_id: Uuid,
    variable_name: &str,
    input: &str,
    attachments: Option<Vec<Attachment>>,
) -> Result<(String, Option<serde_json::Value>), String> {
    let wait_data = if let Some(redis_client) = &state.cache_client() {
        if let Ok(mut conn) = redis_client.get_multiplexed_async_connection().await {
            let key = format!("hear:{session_id}:{variable_name}");

            let data: Result<String, _> = redis::cmd("GET").arg(&key).query_async(&mut conn).await;

            match data {
                Ok(json_str) => serde_json::from_str::<serde_json::Value>(&json_str).ok(),
                Err(_) => None,
            }
        } else {
            None
        }
    } else {
        None
    };

    let input_type = wait_data
        .as_ref()
        .and_then(|d| d.get("type"))
        .and_then(|t| t.as_str())
        .unwrap_or("any");

    let options = wait_data
        .as_ref()
        .and_then(|d| d.get("options"))
        .and_then(|o| o.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect::<Vec<_>>()
        });

    let validation_type = if let Some(opts) = options {
        InputType::Menu(opts)
    } else {
        InputType::parse_type(input_type)
    };

    match validation_type {
        InputType::Image | InputType::QrCode => {
            if let Some(atts) = &attachments {
                if let Some(img) = atts
                    .iter()
                    .find(|a| a.mime_type.as_deref().unwrap_or("").starts_with("image/"))
                {
                    if validation_type == InputType::QrCode {
                        return process_qrcode(state, &img.url).await;
                    }
                    return Ok((
                        img.url.clone(),
                        Some(serde_json::json!({ "attachment": img })),
                    ));
                }
            }
            return Err(validation_type.error_message());
        }
        InputType::Audio => {
            if let Some(atts) = &attachments {
                if let Some(audio) = atts
                    .iter()
                    .find(|a| a.mime_type.as_deref().unwrap_or("").starts_with("audio/"))
                {
                    return process_audio_to_text(state, &audio.url).await;
                }
            }
            return Err(validation_type.error_message());
        }
        InputType::Video => {
            if let Some(atts) = &attachments {
                if let Some(video) = atts
                    .iter()
                    .find(|a| a.mime_type.as_deref().unwrap_or("").starts_with("video/"))
                {
                    return process_video_description(state, &video.url).await;
                }
            }
            return Err(validation_type.error_message());
        }
        InputType::File | InputType::Document => {
            if let Some(atts) = &attachments {
                if let Some(doc) = atts.first() {
                    return Ok((
                        doc.url.clone(),
                        Some(serde_json::json!({ "attachment": doc })),
                    ));
                }
            }
            return Err(validation_type.error_message());
        }
        _ => {}
    }

    let result = validate_input(input, &validation_type);

    if result.is_valid {
        if let Some(redis_client) = &state.cache_client() {
            if let Ok(mut conn) = redis_client.get_multiplexed_async_connection().await {
                let key = format!("hear:{session_id}:{variable_name}");
                let _: Result<(), _> = redis::cmd("DEL").arg(&key).query_async(&mut conn).await;
            }
        }

        Ok((result.normalized_value, result.metadata))
    } else {
        Err(result
            .error_message
            .unwrap_or_else(|| validation_type.error_message()))
    }
}

pub async fn process_qrcode(
    state: &Arc<dyn BasicRuntime>,
    image_url: &str,
) -> Result<(String, Option<serde_json::Value>), String> {
    let botmodels_url = {
        let config_url = state.db_pool().get().ok().and_then(|mut conn| {
            use botbasic_types::schema::bot_memories::dsl::*;
            use diesel::prelude::*;
            bot_memories
                .filter(key.eq("botmodels-url"))
                .select(value)
                .first::<String>(&mut conn)
                .ok()
        });
        config_url.unwrap_or_else(|| {
            std::env::var("BOTMODELS_URL").unwrap_or_else(|_| "".to_string())
        })
    };

    let client = reqwest::Client::new();

    let image_data = download_attachment(image_url).await?;

    // botmodels declares `file: UploadFile = File(...)`, so this must be
    // multipart. Sending a raw octet-stream body returned 422.
    let part = reqwest::multipart::Part::bytes(image_data.to_vec())
        .file_name("image")
        .mime_str("application/octet-stream")
        .map_err(|e| format!("Failed to build multipart body: {e}"))?;
    let form = reqwest::multipart::Form::new().part("file", part);

    let response = client
        .post(format!("{botmodels_url}{}", Urls::BOTMODELS_VISION_QRCODE))
        .multipart(form)
        .send()
        .await
        .map_err(|e| format!("Failed to call botmodels: {}", e))?;

    if response.status().is_success() {
        let result: serde_json::Value = response
            .json()
            .await
            .map_err(|e| format!("Failed to read image: {e}"))?;

        if let Some(qr_data) = result.get("data").and_then(|d| d.as_str()) {
            Ok((
                qr_data.to_string(),
                Some(serde_json::json!({
                    "type": "qrcode",
                    "raw": result
                })),
            ))
        } else {
            Err("No QR code found in image".to_string())
        }
    } else {
        Err("Failed to read QR code".to_string())
    }
}

/// Resolves the BotModels base URL the same way the bot configuration and the
/// process environment define it (`botmodels-host`/`BOTMODELS_HOST`,
/// `botmodels-port`/`BOTMODELS_PORT`), defaulting to the local port.
///
/// Reading only `BOTMODELS_URL` left the URL empty in deployments that
/// provision `BOTMODELS_HOST`, so the request went to a relative path and
/// speech-to-text could never answer.
fn botmodels_base_url(state: &Arc<dyn BasicRuntime>) -> Option<String> {
    let host = state.config_value("botmodels-host")?;
    let host = host.trim().trim_end_matches('/').to_string();
    if host.is_empty() {
        return None;
    }
    if host.starts_with("http://") || host.starts_with("https://") {
        return Some(host);
    }
    let host = if host == "0.0.0.0" {
        "127.0.0.1".to_string()
    } else {
        host
    };
    let port = state
        .config_value("botmodels-port")
        .filter(|port| !port.trim().is_empty())
        .unwrap_or_else(|| "8085".to_string());
    Some(format!("http://{host}:{port}"))
}

fn botmodels_api_key(state: &Arc<dyn BasicRuntime>) -> Result<String, String> {
    state
        .config_value("botmodels-api-key")
        .map(|key| key.trim().to_string())
        .filter(|key| !key.is_empty())
        .ok_or_else(|| "BotModels API key is not configured".to_string())
}

pub async fn process_audio_to_text(
    state: &Arc<dyn BasicRuntime>,
    audio_url: &str,
) -> Result<(String, Option<serde_json::Value>), String> {
    let botmodels_url = botmodels_base_url(state)
        .ok_or_else(|| "BotModels host is not configured".to_string())?;
    let api_key = botmodels_api_key(state)?;

    let client = reqwest::Client::new();

    let audio_data = download_attachment(audio_url).await?;

    // botmodels exposes /api/speech/totext (no hyphen), expects multipart and
    // requires the same key the other botmodels routes use (X-API-Key).
    let part = reqwest::multipart::Part::bytes(audio_data.to_vec())
        .file_name("audio.webm")
        .mime_str("audio/webm")
        .map_err(|e| format!("Failed to build multipart body: {e}"))?;
    let form = reqwest::multipart::Form::new().part("file", part);

    let response = client
        .post(format!("{botmodels_url}{}", Urls::BOTMODELS_SPEECH_TO_TEXT))
        .header("X-API-Key", api_key)
        .multipart(form)
        .send()
        .await
        .map_err(|e| format!("Failed to call botmodels: {}", e))?;

    if response.status().is_success() {
        let result: serde_json::Value = response
            .json()
            .await
            .map_err(|e| format!("Failed to parse response: {}", e))?;

        if let Some(text) = result.get("text").and_then(|t| t.as_str()) {
            Ok((
                text.to_string(),
                Some(serde_json::json!({
                    "type": "audio_transcription",
                    "language": result.get("language"),
                    "confidence": result.get("confidence")
                })),
            ))
        } else {
            Err("Could not transcribe audio".to_string())
        }
    } else {
        Err("Failed to process audio".to_string())
    }
}

pub async fn process_video_description(
    _state: &Arc<dyn BasicRuntime>,
    video_url: &str,
) -> Result<(String, Option<serde_json::Value>), String> {
    let botmodels_url =
        std::env::var("BOTMODELS_URL").unwrap_or_else(|_| "".to_string());

    let client = reqwest::Client::new();

    let video_data = download_attachment(video_url).await?;

    let response = client
        .post(format!("{botmodels_url}/api/vision/describe-video"))
        .header("Content-Type", "application/octet-stream")
        .body(video_data.to_vec())
        .send()
        .await
        .map_err(|e| format!("Failed to read video: {e}"))?;

    if response.status().is_success() {
        let result: serde_json::Value = response
            .json()
            .await
            .map_err(|e| format!("Failed to parse response: {}", e))?;

        if let Some(description) = result.get("description").and_then(|d| d.as_str()) {
            Ok((
                description.to_string(),
                Some(serde_json::json!({
                    "type": "video_description",
                    "frame_count": result.get("frame_count"),
                    "url": video_url
                })),
            ))
        } else {
            Err("Could not describe video".to_string())
        }
    } else {
        Err("Failed to process video".to_string())
    }
}
