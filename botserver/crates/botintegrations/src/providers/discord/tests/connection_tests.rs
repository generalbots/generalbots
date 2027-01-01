use super::*;
use botchannels::discord::DiscordProvider;
use crate::providers::discord::connection::{
    auth_mode_for_envelope, merge_rotation, verify_with_provider, DiscordCredentials,
};

#[test]
fn discord_mode_survives_vault_binding_but_arbitrary_auth_values_do_not() {
    use crate::credential_ref::{contains_secret_material, with_vault_reference};
    let configuration = json!({
        "auth_mode": "webhook",
        "nested": { "auth_mode": "synthetic-private-value", "bot_token": BOT_TOKEN }
    });
    let bound = with_vault_reference(&configuration, uuid::Uuid::from_u128(4540));
    assert_eq!(bound["auth_mode"], "webhook");
    assert_eq!(bound["nested"], json!({}));
    assert!(!contains_secret_material(&bound));
}

#[test]
fn discord_request_moves_webhook_and_bot_token_into_vault_only() {
    let webhook = crate::request::split_request(&json!({
        "provider_slug": "discord",
        "display_name": "Discord announcement",
        "auth_kind": "token",
        "webhook_url": WEBHOOK_URL,
        "guild_id": GUILD_ID,
        "channel_id": CHANNEL_ID
    }))
    .expect("valid webhook connection");
    assert_eq!(webhook.secrets, json!({ "webhook_url": WEBHOOK_URL }));
    assert!(webhook.configuration.get("webhook_url").is_none());
    assert!(webhook.configuration.get("bot_token").is_none());
    assert_eq!(webhook.configuration["channel_id"], json!(CHANNEL_ID));
    assert_eq!(webhook.configuration["guild_id"], json!(GUILD_ID));
    assert_eq!(webhook.configuration["auth_mode"], json!("webhook"));

    let bot = crate::request::split_request(&json!({
        "provider_slug": "discord",
        "display_name": "Discord bot",
        "auth_kind": "token",
        "secrets": { "bot_token": BOT_TOKEN },
        "configuration": { "channel_id": CHANNEL_ID, "guild_id": GUILD_ID }
    }))
    .expect("valid bot connection");
    assert_eq!(bot.secrets, json!({ "bot_token": BOT_TOKEN }));
    assert!(bot.configuration.get("bot_token").is_none());
    assert_eq!(bot.configuration["channel_id"], json!(CHANNEL_ID));
    assert_eq!(bot.configuration["guild_id"], json!(GUILD_ID));
    assert_eq!(bot.configuration["auth_mode"], json!("bot"));
}

#[test]
fn discord_connection_rejects_missing_conflicting_and_invalid_credentials() {
    let missing = crate::request::split_request(&json!({
        "provider_slug": "discord",
        "display_name": "Discord",
        "auth_kind": "token"
    }))
    .expect_err("missing credential rejected");
    assert!(matches!(missing, crate::error::IntegrationError::Validation(_)));

    let both = crate::request::split_request(&json!({
        "provider_slug": "discord",
        "display_name": "Discord",
        "auth_kind": "token",
        "webhook_url": WEBHOOK_URL,
        "bot_token": BOT_TOKEN
    }))
    .expect_err("both auth modes rejected");
    assert!(matches!(both, crate::error::IntegrationError::Validation(_)));

    let bad_host = crate::request::split_request(&json!({
        "provider_slug": "discord",
        "display_name": "Discord",
        "auth_kind": "token",
        "webhook_url": "https://discord.com.evil.example/api/webhooks/1/token"
    }))
    .expect_err("lookalike host rejected");
    assert!(matches!(bad_host, crate::error::IntegrationError::Validation(_)));

    let bad_channel = crate::request::split_request(&json!({
        "provider_slug": "discord",
        "display_name": "Discord",
        "auth_kind": "token",
        "webhook_url": WEBHOOK_URL,
        "channel_id": "not-a-number/../secret"
    }))
    .expect_err("channel path injection rejected");
    assert!(matches!(bad_channel, crate::error::IntegrationError::Validation(_)));

    let token_space = DiscordCredentials::from_parts(None, Some("bad token"), None, None)
        .expect_err("whitespace in bot token rejected");
    assert!(token_space.contains("whitespace"));
    assert!(DiscordCredentials::from_parts(None, Some(BOT_TOKEN), Some("abc"), None).is_err());
    assert!(DiscordCredentials::from_parts(Some("http://discord.com/api/webhooks/1/t"), None, None, None).is_err());
}

#[test]
fn stored_discord_credentials_never_read_from_configuration() {
    let leaked = DiscordCredentials::from_stored(
        &json!({}),
        &json!({ "webhook_url": WEBHOOK_URL }),
    )
    .expect_err("configuration cannot carry webhook secret");
    assert!(leaked.contains("Vault"));
    let leaked_bot = DiscordCredentials::from_stored(
        &json!({}),
        &json!({ "bot_token": BOT_TOKEN }),
    )
    .expect_err("configuration cannot carry bot secret");
    assert!(leaked_bot.contains("Vault"));

    let stored = DiscordCredentials::from_stored(
        &json!({ "bot_token": BOT_TOKEN }),
        &json!({ "channel_id": CHANNEL_ID, "guild_id": GUILD_ID, "auth_mode": "bot" }),
    )
    .expect("vault envelope plus target config");
    assert_eq!(stored.bot_token.as_deref(), Some(BOT_TOKEN));
    assert_eq!(stored.channel_id.as_deref(), Some(CHANNEL_ID));
    assert_eq!(stored.guild_id.as_deref(), Some(GUILD_ID));
}

#[test]
fn discord_rotation_switches_mode_and_normalizes_webhook_secret() {
    let rotated_webhook = crate::request::split_rotation_secrets(&json!({ "webhook_url": WEBHOOK_URL }))
        .expect("webhook_url rotation accepted as secret");
    assert_eq!(rotated_webhook, json!({ "webhook_url": WEBHOOK_URL }));

    let mut webhook_secrets = json!({ "webhook_url": WEBHOOK_URL });
    merge_rotation("discord", &mut webhook_secrets, &json!({ "bot_token": BOT_TOKEN }))
        .expect("webhook rotation");
    assert_eq!(webhook_secrets, json!({ "webhook_url": WEBHOOK_URL }));
    assert_eq!(auth_mode_for_envelope(&webhook_secrets), Some("webhook"));

    let mut bot_secrets = crate::request::split_rotation_secrets(&json!({ "bot_token": "new-token-456" }))
        .expect("bot token rotation accepted");
    merge_rotation("discord", &mut bot_secrets, &json!({ "webhook_url": WEBHOOK_URL }))
        .expect("bot mode switch");
    assert_eq!(bot_secrets, json!({ "bot_token": "new-token-456" }));
    assert_eq!(auth_mode_for_envelope(&bot_secrets), Some("bot"));

    let mut duplicate = json!({ "webhook_url": WEBHOOK_URL, "bot_token": BOT_TOKEN });
    assert!(merge_rotation("discord", &mut duplicate, &json!({})).is_err());
    let mut unknown = json!({ "unrelated_secret": "x" });
    assert!(merge_rotation("discord", &mut unknown, &json!({})).is_err());
}

#[test]
fn verify_connection_checks_bot_user_and_writable_channel() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let webhook = DiscordCredentials::from_parts(Some(WEBHOOK_URL), None, Some(CHANNEL_ID), None)
        .expect("webhook credentials");
    let empty = FakeTransport::new(vec![]);
    let provider = DiscordProvider::with_transport(empty.clone());
    runtime
        .block_on(verify_with_provider(&provider, &webhook))
        .expect("webhook validates without network");
    assert!(empty.requests().is_empty());

    let voice = FakeTransport::new(vec![
        json_response(200, json!({"id": "1", "username": "bot", "discriminator": "0"})),
        json_response(200, channel_json(CHANNEL_ID, 2, GUILD_ID)),
    ]);
    let provider = DiscordProvider::with_transport(voice);
    let credentials = DiscordCredentials::from_parts(None, Some(BOT_TOKEN), Some(CHANNEL_ID), Some(GUILD_ID))
        .expect("bot credentials");
    let error = runtime
        .block_on(verify_with_provider(&provider, &credentials))
        .expect_err("voice channel rejected");
    assert!(error.to_string().contains("text or announcement"));

    let unavailable = FakeTransport::new(vec![json_response(
        401,
        json!({"message": "401: Unauthorized"}),
    )]);
    let provider = DiscordProvider::with_transport(unavailable);
    let error = runtime
        .block_on(verify_with_provider(&provider, &credentials))
        .expect_err("bad token rejected");
    assert!(error.to_string().contains("bot token was rejected"));
    assert!(!error.to_string().contains(BOT_TOKEN));
}
