use super::*;
use botchannels::telegram::TelegramProvider;
use crate::providers::telegram::connection::{
    merge_rotation, verify_with_provider, TelegramCredentials,
};

#[test]
fn telegram_request_moves_token_and_webhook_secret_to_vault_only() {
    let parsed = crate::request::split_request(&json!({
        "provider_slug": "telegram",
        "display_name": "Telegram announcements",
        "auth_kind": "token",
        "bot_token": BOT_TOKEN,
        "webhook_secret": "webhook-secret-synthetic-4582",
        "chat_id": CHAT_ID
    }))
    .expect("valid telegram connection");
    assert_eq!(
        parsed.secrets,
        json!({
            "bot_token": BOT_TOKEN,
            "webhook_secret": "webhook-secret-synthetic-4582"
        })
    );
    assert!(parsed.configuration.get("bot_token").is_none());
    assert!(parsed.configuration.get("webhook_secret").is_none());
    assert_eq!(parsed.configuration["chat_id"], json!(CHAT_ID));

    let nested = crate::request::split_request(&json!({
        "provider_slug": "telegram",
        "display_name": "Telegram bot",
        "auth_kind": "token",
        "secrets": { "bot_token": BOT_TOKEN },
        "configuration": { "channel_id": CHAT_ID }
    }))
    .expect("valid nested telegram connection");
    assert_eq!(nested.secrets, json!({ "bot_token": BOT_TOKEN }));
    assert_eq!(nested.configuration["chat_id"], json!(CHAT_ID));
    assert!(nested.configuration.get("channel_id").is_none());
}

#[test]
fn telegram_connection_rejects_missing_and_invalid_credentials() {
    let missing = crate::request::split_request(&json!({
        "provider_slug": "telegram",
        "display_name": "Telegram",
        "auth_kind": "token"
    }))
    .expect_err("missing bot token rejected");
    assert!(matches!(missing, crate::error::IntegrationError::Validation(_)));

    let bad_token = crate::request::split_request(&json!({
        "provider_slug": "telegram",
        "display_name": "Telegram",
        "auth_kind": "token",
        "bot_token": "bad token/with/slash"
    }))
    .expect_err("invalid bot token rejected");
    assert!(matches!(bad_token, crate::error::IntegrationError::Validation(_)));

    let bad_chat = crate::request::split_request(&json!({
        "provider_slug": "telegram",
        "display_name": "Telegram",
        "auth_kind": "token",
        "bot_token": BOT_TOKEN,
        "chat_id": "not a chat id"
    }))
    .expect_err("invalid chat id rejected");
    assert!(matches!(bad_chat, crate::error::IntegrationError::Validation(_)));

    let token_space = TelegramCredentials::from_parts(Some("bad token"), None)
        .expect_err("whitespace in token rejected");
    assert!(token_space.contains("whitespace"));
    assert!(TelegramCredentials::from_parts(Some(BOT_TOKEN), Some("123/../secret")).is_err());
    assert!(TelegramCredentials::from_parts(Some(BOT_TOKEN), Some("x")).is_err());
}

#[test]
fn stored_telegram_credentials_never_read_token_from_configuration() {
    let leaked = TelegramCredentials::from_stored(
        &json!({}),
        &json!({ "bot_token": BOT_TOKEN }),
    )
    .expect_err("configuration cannot carry bot token");
    assert!(leaked.contains("Vault"));
    let leaked_webhook = TelegramCredentials::from_stored(
        &json!({"bot_token": BOT_TOKEN}),
        &json!({ "webhook_secret": "leak" }),
    )
    .expect_err("configuration cannot carry webhook secret");
    assert!(leaked_webhook.contains("Vault"));

    let stored = TelegramCredentials::from_stored(
        &json!({ "bot_token": BOT_TOKEN }),
        &json!({ "chat_id": CHAT_ID }),
    )
    .expect("vault envelope plus target config");
    assert_eq!(stored.bot_token, BOT_TOKEN);
    assert_eq!(stored.chat_id.as_deref(), Some(CHAT_ID));
}

#[test]
fn telegram_rotation_preserves_missing_token_or_webhook_secret() {
    let mut rotated = crate::request::split_rotation_secrets(&json!({
        "bot_token": "654321:new-synthetic-token-4582"
    }))
    .expect("bot token rotation accepted");
    merge_rotation(
        "telegram",
        &mut rotated,
        &json!({ "bot_token": BOT_TOKEN, "webhook_secret": "old-webhook-secret" }),
    )
    .expect("rotation keeps webhook secret");
    assert_eq!(
        rotated,
        json!({
            "bot_token": "654321:new-synthetic-token-4582",
            "webhook_secret": "old-webhook-secret"
        })
    );

    let mut webhook = crate::request::split_rotation_secrets(&json!({
        "webhook_secret": "new-webhook-secret"
    }))
    .expect("webhook rotation accepted");
    merge_rotation(
        "telegram",
        &mut webhook,
        &json!({ "bot_token": BOT_TOKEN, "webhook_secret": "old" }),
    )
    .expect("rotation keeps bot token");
    assert_eq!(webhook["bot_token"], json!(BOT_TOKEN));
    assert_eq!(webhook["webhook_secret"], json!("new-webhook-secret"));

    let mut unknown = json!({ "unrelated_secret": "x" });
    assert!(merge_rotation("telegram", &mut unknown, &json!({})).is_err());
}

#[test]
fn verify_connection_checks_bot_user_chat_kind_and_posting_rights() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![
        json_response(200, json!({"ok": true, "result": {"id": BOT_USER_ID, "is_bot": true, "username": "publisher_bot"}})),
        json_response(200, json!({"ok": true, "result": chat_json(-1001234567890, "channel", "Updates", None)})),
        json_response(200, member_json("administrator", Some(true))),
    ]);
    let provider = TelegramProvider::with_transport(transport.clone());
    let credentials = TelegramCredentials::from_parts(Some(BOT_TOKEN), Some(CHAT_ID))
        .expect("credentials");
    runtime
        .block_on(verify_with_provider(&provider, &credentials))
        .expect("connection verified");
    let requests = transport.requests();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].url.ends_with("/getMe"));
    assert!(requests[1].url.ends_with("/getChat"));
    assert!(requests[2].url.ends_with("/getChatMember"));

    let left_transport = FakeTransport::new(vec![
        json_response(200, json!({"ok": true, "result": {"id": BOT_USER_ID, "is_bot": true}})),
        json_response(200, json!({"ok": true, "result": chat_json(-1001234567890, "channel", "Updates", None)})),
        json_response(200, member_json("left", None)),
    ]);
    let denied_error = runtime
        .block_on(verify_with_provider(
            &TelegramProvider::with_transport(left_transport.clone()),
            &credentials,
        ))
        .expect_err("left channel rejected");
    assert!(denied_error.to_string().contains("cannot post"));
    assert!(!denied_error.to_string().contains(BOT_TOKEN));
    assert_eq!(left_transport.requests().len(), 3);

    let unavailable = FakeTransport::new(vec![json_response(
        401,
        json!({"ok": false, "error_code": 401, "description": "Unauthorized"}),
    )]);
    let error = runtime
        .block_on(verify_with_provider(
            &TelegramProvider::with_transport(unavailable),
            &credentials,
        ))
        .expect_err("bad token rejected");
    assert!(error.to_string().contains("bot token was rejected"));
    assert!(!error.to_string().contains(BOT_TOKEN));
}
