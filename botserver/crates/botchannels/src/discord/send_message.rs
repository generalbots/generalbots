use super::*;
use botsecurity_core::validation::{resolve_checked, validate_url_ssrf_strict};
use url::Url;

/// Exact hosts allowed to receive a custom-channel Discord webhook (#2641).
/// A suffix or substring match would let `discord.com.evil.example` through.
const WEBHOOK_HOSTS: [&str; 2] = ["discord.com", "discordapp.com"];

/// Longest preview of an untrusted provider body that may reach the log.
const BODY_LOG_LIMIT: usize = 256;

/// Single generic refusal used for every rejected webhook target. The detail
/// (host, reason) goes to the server log only, never into a `ChannelError`
/// that the UI renders back to the caller.
fn webhook_rejected() -> ChannelError {
    ChannelError::ApiError {
        code: None,
        message: "Discord webhook URL is not permitted".to_string(),
    }
}

fn valid_webhook_path(parsed: &Url) -> bool {
    let segments: Vec<&str> = parsed
        .path()
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    let (webhook_id, token) = match segments.len() {
        4 if segments[0] == "api" && segments[1] == "webhooks" => (segments[2], segments[3]),
        5 if segments[0] == "api"
            && segments[2] == "webhooks"
            && segments[1].starts_with('v')
            && segments[1].len() > 1
            && segments[1][1..].bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            (segments[3], segments[4])
        }
        _ => return false,
    };
    if !valid_snowflake_id(webhook_id) || token.is_empty() || token.len() > 256 {
        return false;
    }
    token
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

/// Synchronous parse + host pin. `validate_url_ssrf_strict` rejects non-http(s)
/// schemes, userinfo, local/metadata hosts, obfuscated IPv4, non-global IP
/// literals and control-plane ports; the exact-host and path checks then close
/// the remaining SSRF surface. No DNS is performed, so this is also safe to
/// call while validating stored credentials.
pub fn parse_webhook_url(raw: &str) -> Result<Url, ChannelError> {
    let parsed = validate_url_ssrf_strict(raw).map_err(|error| {
        log::warn!("Refusing Discord webhook URL: {}", error.detail());
        webhook_rejected()
    })?;

    if parsed.scheme() != "https" {
        log::warn!("Refusing Discord webhook URL: scheme is not https");
        return Err(webhook_rejected());
    }

    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    if !WEBHOOK_HOSTS.contains(&host.as_str()) {
        log::warn!("Refusing Discord webhook URL: host is not a Discord host");
        return Err(webhook_rejected());
    }

    if parsed.query().is_some() || parsed.fragment().is_some() || !valid_webhook_path(&parsed) {
        log::warn!("Refusing Discord webhook URL: path or query is not a canonical webhook URL");
        return Err(webhook_rejected());
    }

    Ok(parsed)
}

/// Static validation result for credential setup and rotation.
pub fn validate_webhook_url(raw: &str) -> Result<(), String> {
    parse_webhook_url(raw)
        .map(|_| ())
        .map_err(|_| "Discord webhook URL is not permitted".to_string())
}

/// Resolves the pinned host before the POST so a poisoned DNS answer cannot
/// redirect the request to a private address (mixed public/private answers are
/// refused too). reqwest's rustls backend then verifies the TLS peer for the
/// same host, completing the peer check.
pub(super) async fn check_webhook_target(raw: &str) -> Result<Url, ChannelError> {
    let parsed = parse_webhook_url(raw)?;
    resolve_checked(&parsed).await.map_err(|error| {
        log::warn!(
            "Refusing Discord webhook after DNS check: {}",
            error.detail()
        );
        webhook_rejected()
    })?;
    Ok(parsed)
}

/// Provider bodies are untrusted (and, for a webhook, may echo caller data).
/// Keep them out of user-facing errors; log only a bounded, printable preview.
pub(super) fn sanitized_body_preview(body: &str) -> String {
    let mut preview = String::with_capacity(body.len().min(BODY_LOG_LIMIT));
    let mut printed = 0usize;
    for ch in body.chars() {
        if ch.is_control() {
            continue;
        }
        if printed == BODY_LOG_LIMIT {
            preview.push_str("...[truncated]");
            return preview;
        }
        preview.push(ch);
        printed += 1;
    }
    preview
}

pub(super) fn provider_api_error(
    status: reqwest::StatusCode,
    body: &str,
    context: &str,
) -> ChannelError {
    log::warn!(
        "Discord {context} failed with status {status}: {}",
        sanitized_body_preview(body)
    );
    ChannelError::ApiError {
        code: Some(status.to_string()),
        message: format!("Discord API request failed ({status})"),
    }
}

fn status_code(status: u16) -> reqwest::StatusCode {
    match reqwest::StatusCode::from_u16(status) {
        Ok(code) => code,
        Err(_) => reqwest::StatusCode::INTERNAL_SERVER_ERROR,
    }
}

fn provider_decode_error(context: &str) -> ChannelError {
    log::warn!("Discord {context} response could not be decoded");
    ChannelError::ApiError {
        code: None,
        message: format!("Discord {context} response could not be decoded"),
    }
}

fn provider_auth_error(status: reqwest::StatusCode, body: &str) -> ChannelError {
    log::warn!(
        "Discord credential check failed with status {status}: {}",
        sanitized_body_preview(body)
    );
    ChannelError::AuthenticationFailed("Discord rejected the bot credentials".to_string())
}

fn bot_headers(bot_token: &str, json: bool) -> Vec<(&'static str, String)> {
    let mut headers = vec![
        ("authorization", format!("Bot {}", bot_token.trim())),
        ("accept", "application/json".to_string()),
    ];
    if json {
        headers.push(("content-type", "application/json".to_string()));
    }
    headers
}

fn parse_body_retry_after(body: &[u8]) -> Option<u64> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let seconds = value.get("retry_after")?.as_f64()?;
    if !seconds.is_finite() || seconds < 0.0 {
        return None;
    }
    Some(seconds.ceil() as u64)
}

fn decode_message(response: &DiscordResponse, context: &str) -> Result<DiscordMessage, ChannelError> {
    let status = status_code(response.status);
    if response.status == 429 {
        let retry_after = response
            .retry_after
            .or_else(|| parse_body_retry_after(&response.body));
        return Err(ChannelError::RateLimited { retry_after });
    }
    if !(200..300).contains(&response.status) {
        return Err(provider_api_error(status, &response.text_lossy(), context));
    }
    let message: DiscordMessage =
        serde_json::from_slice(&response.body).map_err(|_| provider_decode_error(context))?;
    if message.id.trim().is_empty() || message.channel_id.trim().is_empty() {
        return Err(provider_decode_error(context));
    }
    Ok(message)
}

fn json_payload<T: Serialize>(value: &T, context: &str) -> Result<Vec<u8>, ChannelError> {
    serde_json::to_vec(value).map_err(|_| provider_decode_error(context))
}

impl DiscordProvider {
    pub(super) async fn send_request(
        &self,
        request: DiscordRequest,
    ) -> Result<DiscordResponse, ChannelError> {
        self.transport
            .send(request)
            .await
            .map_err(|_| ChannelError::NetworkError("Discord request failed".to_string()))
    }

    pub async fn send_message(
        &self,
        bot_token: &str,
        channel_id: &str,
        content: &MessageContent,
    ) -> Result<DiscordMessage, ChannelError> {
        self.send_message_with_files(bot_token, channel_id, content, Vec::new())
            .await
    }

    pub async fn send_message_with_files(
        &self,
        bot_token: &str,
        channel_id: &str,
        content: &MessageContent,
        files: Vec<DiscordFile>,
    ) -> Result<DiscordMessage, ChannelError> {
        let channel_id = checked_id(channel_id, "channel id")?;
        let body = json_payload(content, "message send")?;
        let headers = bot_headers(bot_token, files.is_empty());
        let response = self
            .send_request(DiscordRequest {
                method: reqwest::Method::POST,
                url: format!("{}/channels/{}/messages", self.base_url, channel_id),
                headers,
                json_body: Some(body),
                files,
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        decode_message(&response, "message send")
    }

    pub async fn send_webhook_message(
        &self,
        webhook_url: &str,
        content: &WebhookContent,
    ) -> Result<DiscordMessage, ChannelError> {
        self.send_webhook_message_with_files(webhook_url, content, Vec::new())
            .await
    }

    pub async fn send_webhook_message_with_files(
        &self,
        webhook_url: &str,
        content: &WebhookContent,
        files: Vec<DiscordFile>,
    ) -> Result<DiscordMessage, ChannelError> {
        // #2641 — re-check at send time: credentials may have been stored before
        // this guard existed, and DNS may have changed since configuration.
        let parsed = if self.verify_webhook_dns {
            check_webhook_target(webhook_url).await?
        } else {
            parse_webhook_url(webhook_url)?
        };
        let mut url = parsed;
        url.set_query(Some("wait=true"));
        let body = json_payload(content, "webhook delivery")?;
        let mut headers = vec![("accept", "application/json".to_string())];
        if files.is_empty() {
            headers.push(("content-type", "application/json".to_string()));
        }
        let response = self
            .send_request(DiscordRequest {
                method: reqwest::Method::POST,
                url: url.to_string(),
                headers,
                json_body: Some(body),
                files,
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        decode_message(&response, "webhook delivery")
    }

    pub async fn get_current_user(&self, bot_token: &str) -> Result<DiscordUser, ChannelError> {
        let response = self
            .send_request(DiscordRequest {
                method: reqwest::Method::GET,
                url: format!("{}/users/@me", self.base_url),
                headers: bot_headers(bot_token, false),
                json_body: None,
                files: Vec::new(),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        if !(200..300).contains(&response.status) {
            return Err(provider_auth_error(
                status_code(response.status),
                &response.text_lossy(),
            ));
        }
        serde_json::from_slice::<DiscordUser>(&response.body)
            .map_err(|_| provider_decode_error("credential check"))
    }

    pub async fn fetch_asset(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, ChannelError> {
        let parsed = validate_url_ssrf_strict(url).map_err(|error| {
            log::warn!("Refusing Discord asset URL: {}", error.detail());
            ChannelError::ApiError {
                code: Some("invalid_asset_url".to_string()),
                message: "Discord asset URL is not permitted".to_string(),
            }
        })?;
        let cap = match usize::try_from(max_bytes.saturating_add(1)) {
            Ok(value) => value,
            Err(_) => usize::MAX,
        };
        let response = self
            .send_request(DiscordRequest {
                method: reqwest::Method::GET,
                url: parsed.to_string(),
                headers: vec![("accept", "*/*".to_string())],
                json_body: None,
                files: Vec::new(),
                response_cap: cap,
            })
            .await?;
        if (200..300).contains(&response.status) && response.body.len() as u64 > max_bytes {
            return Err(ChannelError::ApiError {
                code: Some("asset_too_large".to_string()),
                message: format!("Discord asset exceeds the {max_bytes} byte limit"),
            });
        }
        if !(200..300).contains(&response.status) {
            return Err(provider_api_error(
                status_code(response.status),
                &response.text_lossy(),
                "asset download",
            ));
        }
        Ok(response.body)
    }

    pub(super) fn build_message_url(guild_id: &str, channel_id: &str, message_id: &str) -> String {
        format!(
            "https://discord.com/channels/{}/{}/{}",
            guild_id, channel_id, message_id
        )
    }

    pub fn message_permalink(
        guild_id: Option<&str>,
        channel_id: &str,
        message_id: &str,
    ) -> String {
        let guild = guild_id
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("@me");
        Self::build_message_url(guild, channel_id, message_id)
    }

    fn build_embeds(link: Option<&str>, image_urls: &[String]) -> Vec<DiscordEmbed> {
        let mut embeds = Vec::new();

        if link.is_some() || !image_urls.is_empty() {
            let mut embed = DiscordEmbed {
                title: None,
                description: None,
                url: link.map(str::to_string),
                color: Some(0x5865F2),
                image: None,
                thumbnail: None,
                fields: vec![],
                footer: None,
                timestamp: None,
            };

            if let Some(first_image) = image_urls.first() {
                embed.image = Some(EmbedImage {
                    url: first_image.clone(),
                });
            }

            embeds.push(embed);

            for image_url in image_urls.iter().skip(1).take(3) {
                embeds.push(DiscordEmbed {
                    title: None,
                    description: None,
                    url: None,
                    color: None,
                    image: Some(EmbedImage {
                        url: image_url.clone(),
                    }),
                    thumbnail: None,
                    fields: vec![],
                    footer: None,
                    timestamp: None,
                });
            }
        }

        embeds
    }

    pub fn create_embeds(content: &PostContent) -> Vec<DiscordEmbed> {
        Self::build_embeds(content.link.as_deref(), &content.image_urls)
    }

    pub fn link_embeds(link: Option<&str>, image_urls: &[String]) -> Vec<DiscordEmbed> {
        Self::build_embeds(link, image_urls)
    }
}
