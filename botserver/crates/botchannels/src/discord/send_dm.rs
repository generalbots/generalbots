use super::*;
use serde::de::DeserializeOwned;

fn decode_json<T: DeserializeOwned>(
    response: &DiscordResponse,
    context: &str,
) -> Result<T, ChannelError> {
    let status = match reqwest::StatusCode::from_u16(response.status) {
        Ok(status) => status,
        Err(_) => reqwest::StatusCode::INTERNAL_SERVER_ERROR,
    };
    if response.status == 429 {
        let retry_after = response
            .retry_after
            .or_else(|| {
                let value: serde_json::Value = serde_json::from_slice(&response.body).ok()?;
                let seconds = value.get("retry_after")?.as_f64()?;
                if !seconds.is_finite() || seconds < 0.0 {
                    return None;
                }
                Some(seconds.ceil() as u64)
            });
        return Err(ChannelError::RateLimited { retry_after });
    }
    if !(200..300).contains(&response.status) {
        return Err(super::send_message::provider_api_error(
            status,
            &response.text_lossy(),
            context,
        ));
    }
    serde_json::from_slice::<T>(&response.body).map_err(|_| ChannelError::ApiError {
        code: None,
        message: format!("Discord {context} response could not be decoded"),
    })
}

impl DiscordProvider {
    pub async fn send_dm(
        &self,
        bot_token: &str,
        user_id: &str,
        message: &str,
    ) -> Result<DiscordMessage, ChannelError> {
        let user_id = checked_id(user_id, "user id")?;
        let payload = serde_json::to_vec(&CreateDMChannel {
            recipient_id: user_id.to_string(),
        })
        .map_err(|_| ChannelError::ApiError {
            code: None,
            message: "Discord DM request could not be encoded".to_string(),
        })?;
        let response = self
            .send_request(DiscordRequest {
                method: reqwest::Method::POST,
                url: format!("{}/users/@me/channels", self.base_url),
                headers: vec![
                    ("authorization", format!("Bot {}", bot_token.trim())),
                    ("content-type", "application/json".to_string()),
                    ("accept", "application/json".to_string()),
                ],
                json_body: Some(payload),
                files: Vec::new(),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        #[derive(Deserialize)]
        struct DMChannel {
            id: String,
        }
        let channel: DMChannel = decode_json(&response, "DM channel create")?;
        let content = MessageContent {
            content: Some(message.to_string()),
            embeds: None,
            attachments: None,
            tts: Some(false),
        };
        self.send_message(bot_token, &channel.id, &content).await
    }

    pub async fn get_guild_channels(
        &self,
        bot_token: &str,
        guild_id: &str,
    ) -> Result<Vec<GuildChannel>, ChannelError> {
        let guild_id = checked_id(guild_id, "guild id")?;
        let response = self
            .send_request(DiscordRequest {
                method: reqwest::Method::GET,
                url: format!("{}/guilds/{}/channels", self.base_url, guild_id),
                headers: vec![
                    ("authorization", format!("Bot {}", bot_token.trim())),
                    ("accept", "application/json".to_string()),
                ],
                json_body: None,
                files: Vec::new(),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        decode_json::<Vec<GuildChannel>>(&response, "guild channels")
    }

    pub async fn list_guilds(&self, bot_token: &str) -> Result<Vec<Guild>, ChannelError> {
        let response = self
            .send_request(DiscordRequest {
                method: reqwest::Method::GET,
                url: format!("{}/users/@me/guilds", self.base_url),
                headers: vec![
                    ("authorization", format!("Bot {}", bot_token.trim())),
                    ("accept", "application/json".to_string()),
                ],
                json_body: None,
                files: Vec::new(),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        decode_json::<Vec<Guild>>(&response, "guild discovery")
    }

    pub async fn get_channel(
        &self,
        bot_token: &str,
        channel_id: &str,
    ) -> Result<GuildChannel, ChannelError> {
        let channel_id = checked_id(channel_id, "channel id")?;
        let response = self
            .send_request(DiscordRequest {
                method: reqwest::Method::GET,
                url: format!("{}/channels/{}", self.base_url, channel_id),
                headers: vec![
                    ("authorization", format!("Bot {}", bot_token.trim())),
                    ("accept", "application/json".to_string()),
                ],
                json_body: None,
                files: Vec::new(),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        decode_json::<GuildChannel>(&response, "channel lookup")
    }
}
