//! Telegram Bot API request methods for discovery and publishing (#4582).

use serde::Deserialize;
use serde_json::{json, Value};

use super::error::{
    decode_error, decode_result, json_headers, multipart_headers, sanitized_preview,
};
use super::{
    validate_bot_token, validate_chat_id, TelegramFile, TelegramProvider, TelegramRequest,
    TelegramResponse, JSON_RESPONSE_CAP, TELEGRAM_MAX_CAPTION_CHARS, TELEGRAM_MAX_TEXT_CHARS,
};
use crate::ChannelError;

/// Bot identity returned by `getMe`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TelegramUser {
    pub id: i64,
    #[serde(default)]
    pub is_bot: bool,
    #[serde(default)]
    pub username: Option<String>,
}

/// Chat/channel/group metadata returned by `getChat` and embedded in updates.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TelegramChat {
    pub id: i64,
    #[serde(rename = "type", default)]
    pub chat_type: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
}

/// Bot membership returned by `getChatMember`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TelegramChatMember {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub can_post_messages: Option<bool>,
    #[serde(default)]
    pub can_send_messages: Option<bool>,
}

/// Published message id and chat metadata returned by send methods.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TelegramMessage {
    pub message_id: i64,
    #[serde(default)]
    pub chat: Option<TelegramChat>,
}


fn validated_token(bot_token: &str) -> Result<String, ChannelError> {
    validate_bot_token(bot_token).map_err(ChannelError::AuthenticationFailed)
}

fn validated_chat(chat_id: &str) -> Result<String, ChannelError> {
    validate_chat_id(chat_id).map_err(|detail| ChannelError::ApiError {
        code: Some("invalid_request".to_string()),
        message: detail,
    })
}

fn caption_field(caption: Option<&str>) -> Result<Option<String>, ChannelError> {
    let Some(caption) = caption.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let count = caption.chars().count();
    if count > TELEGRAM_MAX_CAPTION_CHARS {
        return Err(ChannelError::ApiError {
            code: Some("invalid_request".to_string()),
            message: format!(
                "telegram media caption must be at most {TELEGRAM_MAX_CAPTION_CHARS} characters"
            ),
        });
    }
    if caption
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err(ChannelError::ApiError {
            code: Some("invalid_request".to_string()),
            message: "telegram caption must not contain control characters".to_string(),
        });
    }
    Ok(Some(caption.to_string()))
}

impl TelegramProvider {
    async fn send_request(
        &self,
        request: TelegramRequest,
    ) -> Result<TelegramResponse, ChannelError> {
        self.transport
            .send(request)
            .await
            .map_err(|_| ChannelError::NetworkError("Telegram request failed".to_string()))
    }

    async fn post_json(
        &self,
        bot_token: &str,
        method: &str,
        payload: Value,
        context: &str,
    ) -> Result<Value, ChannelError> {
        let token = validated_token(bot_token)?;
        let body = serde_json::to_vec(&payload).map_err(|_| decode_error(context))?;
        let response = self
            .send_request(TelegramRequest {
                method: reqwest::Method::POST,
                url: self.method_url(&token, method),
                headers: json_headers(),
                json_body: Some(body),
                form_fields: Vec::new(),
                file: None,
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        decode_result(&response, context, Some(token.as_str()))
    }

    pub async fn get_me(&self, bot_token: &str) -> Result<TelegramUser, ChannelError> {
        let result = self
            .post_json(bot_token, "getMe", json!({}), "getMe")
            .await?;
        serde_json::from_value(result).map_err(|_| decode_error("getMe"))
    }

    pub async fn get_updates(&self, bot_token: &str) -> Result<Value, ChannelError> {
        self.post_json(
            bot_token,
            "getUpdates",
            json!({
                "limit": 100,
                "allowed_updates": [
                    "message",
                    "channel_post",
                    "edited_message",
                    "edited_channel_post",
                    "my_chat_member",
                    "callback_query"
                ]
            }),
            "getUpdates",
        )
        .await
    }

    pub async fn get_chat(
        &self,
        bot_token: &str,
        chat_id: &str,
    ) -> Result<TelegramChat, ChannelError> {
        let chat = validated_chat(chat_id)?;
        let result = self
            .post_json(bot_token, "getChat", json!({"chat_id": chat}), "getChat")
            .await?;
        serde_json::from_value(result).map_err(|_| decode_error("getChat"))
    }

    pub async fn get_chat_member(
        &self,
        bot_token: &str,
        chat_id: &str,
        user_id: i64,
    ) -> Result<TelegramChatMember, ChannelError> {
        let chat = validated_chat(chat_id)?;
        let result = self
            .post_json(
                bot_token,
                "getChatMember",
                json!({"chat_id": chat, "user_id": user_id}),
                "getChatMember",
            )
            .await?;
        serde_json::from_value(result).map_err(|_| decode_error("getChatMember"))
    }

    pub async fn send_message(
        &self,
        bot_token: &str,
        chat_id: &str,
        text: &str,
    ) -> Result<TelegramMessage, ChannelError> {
        let chat = validated_chat(chat_id)?;
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(ChannelError::ApiError {
                code: Some("invalid_request".to_string()),
                message: "telegram message text is required".to_string(),
            });
        }
        let count = trimmed.chars().count();
        if count > TELEGRAM_MAX_TEXT_CHARS {
            return Err(ChannelError::ContentTooLong {
                max_length: TELEGRAM_MAX_TEXT_CHARS,
                actual_length: count,
            });
        }
        let result = self
            .post_json(
                bot_token,
                "sendMessage",
                json!({"chat_id": chat, "text": trimmed}),
                "sendMessage",
            )
            .await?;
        serde_json::from_value(result).map_err(|_| decode_error("sendMessage"))
    }

    pub async fn send_photo(
        &self,
        bot_token: &str,
        chat_id: &str,
        caption: Option<&str>,
        bytes: Vec<u8>,
        content_type: &str,
        filename: &str,
    ) -> Result<TelegramMessage, ChannelError> {
        self.send_media(
            bot_token,
            "sendPhoto",
            "photo",
            chat_id,
            caption,
            bytes,
            content_type,
            filename,
        )
        .await
    }

    pub async fn send_video(
        &self,
        bot_token: &str,
        chat_id: &str,
        caption: Option<&str>,
        bytes: Vec<u8>,
        content_type: &str,
        filename: &str,
    ) -> Result<TelegramMessage, ChannelError> {
        self.send_media(
            bot_token,
            "sendVideo",
            "video",
            chat_id,
            caption,
            bytes,
            content_type,
            filename,
        )
        .await
    }

    async fn send_media(
        &self,
        bot_token: &str,
        method: &str,
        file_field: &str,
        chat_id: &str,
        caption: Option<&str>,
        bytes: Vec<u8>,
        content_type: &str,
        filename: &str,
    ) -> Result<TelegramMessage, ChannelError> {
        let token = validated_token(bot_token)?;
        let chat = validated_chat(chat_id)?;
        if bytes.is_empty() {
            return Err(ChannelError::ApiError {
                code: Some("invalid_request".to_string()),
                message: "telegram media asset is empty".to_string(),
            });
        }
        let mut form_fields = vec![("chat_id".to_string(), chat)];
        if let Some(caption) = caption_field(caption)? {
            form_fields.push(("caption".to_string(), caption));
        }
        if method == "sendVideo" {
            form_fields.push(("supports_streaming".to_string(), "true".to_string()));
        }
        let file = TelegramFile {
            field_name: file_field.to_string(),
            filename: filename.to_string(),
            content_type: content_type.to_string(),
            bytes,
        };
        let response = self
            .send_request(TelegramRequest {
                method: reqwest::Method::POST,
                url: self.method_url(&token, method),
                headers: multipart_headers(),
                json_body: None,
                form_fields,
                file: Some(file),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        let result = decode_result(&response, method, Some(token.as_str()))?;
        serde_json::from_value(result).map_err(|_| decode_error(method))
    }

    pub async fn fetch_asset(
        &self,
        url: &str,
        max_bytes: u64,
    ) -> Result<Vec<u8>, ChannelError> {
        let parsed = botsecurity_core::validation::validate_url_ssrf_strict(url).map_err(
            |error| {
                log::warn!("Refusing Telegram asset URL: {}", error.detail());
                ChannelError::ApiError {
                    code: Some("invalid_asset_url".to_string()),
                    message: "Telegram asset URL is not permitted".to_string(),
                }
            },
        )?;
        let cap = match usize::try_from(max_bytes.saturating_add(1)) {
            Ok(value) => value,
            Err(_) => usize::MAX,
        };
        let response = self
            .transport
            .send(TelegramRequest {
                method: reqwest::Method::GET,
                url: parsed.to_string(),
                headers: vec![("accept", "*/*".to_string())],
                json_body: None,
                form_fields: Vec::new(),
                file: None,
                response_cap: cap,
            })
            .await
            .map_err(|error| {
                if error.contains("exceeded the size limit") {
                    ChannelError::ApiError {
                        code: Some("asset_too_large".to_string()),
                        message: format!("Telegram asset exceeds the {max_bytes} byte limit"),
                    }
                } else {
                    ChannelError::NetworkError("Telegram request failed".to_string())
                }
            })?;
        if (200..300).contains(&response.status) && response.body.len() as u64 > max_bytes {
            return Err(ChannelError::ApiError {
                code: Some("asset_too_large".to_string()),
                message: format!("Telegram asset exceeds the {max_bytes} byte limit"),
            });
        }
        if !(200..300).contains(&response.status) {
            log::warn!(
                "Telegram asset download failed with status {}: {}",
                response.status,
                sanitized_preview(&response.text_lossy(), None)
            );
            return Err(ChannelError::ApiError {
                code: Some(response.status.to_string()),
                message: "Telegram asset download failed".to_string(),
            });
        }
        Ok(response.body)
    }
}
