use super::*;
use crate::providers::discord::publish::DiscordPublishAdapter;
use crate::providers::discord::{
    list_guilds, list_writable_channels, DiscordCredentials, MAX_IMAGE_BYTES, MAX_VIDEO_BYTES,
};
use crate::publishing::{
    built_in_publishing_matrix, validate_request, MediaKind, PublishAdapter, PublishError,
};
use botchannels::discord::DiscordProvider;

fn bot_credentials() -> DiscordCredentials {
    DiscordCredentials::from_parts(None, Some(BOT_TOKEN), Some(CHANNEL_ID), Some(GUILD_ID))
        .expect("bot credentials")
}

fn webhook_credentials() -> DiscordCredentials {
    DiscordCredentials::from_parts(Some(WEBHOOK_URL), None, None, Some(GUILD_ID))
        .expect("webhook credentials")
}

#[test]
fn capability_matrix_has_explicit_discord_limits() {
    let matrix = built_in_publishing_matrix();
    let capability = matrix.capability("discord").expect("discord capability");
    assert!(capability.supports_text && capability.supports_image);
    assert!(capability.supports_video && capability.supports_link);
    assert_eq!(capability.max_caption_chars, 2_000);
    assert_eq!(capability.max_image_bytes, MAX_IMAGE_BYTES);
    assert_eq!(capability.max_video_bytes, MAX_VIDEO_BYTES);
    assert_eq!(capability.max_image_bytes, 10 * 1024 * 1024);
    assert!(capability.image_mime_types.contains(&"image/png".to_string()));
    assert!(capability.image_mime_types.contains(&"image/webp".to_string()));
    assert!(capability.video_mime_types.contains(&"video/mp4".to_string()));
    assert!(capability.video_mime_types.contains(&"video/webm".to_string()));
    assert_eq!(capability.max_attachments, 1);
    assert!(!capability.async_publish);
    assert!(capability.requires_connection);
    assert!(capability.account_selection.contains(&"channel".to_string()));

    let mut too_long = request(MediaKind::Text, "cap-text");
    too_long.caption = Some("x".repeat(2_001));
    assert_eq!(
        validate_request(&matrix, &too_long),
        Err(PublishError::CaptionTooLong { limit: 2_000 })
    );
    let mut image = request(MediaKind::Image, "cap-image");
    image.asset_bytes = Some(vec![0; (MAX_IMAGE_BYTES + 1) as usize]);
    assert_eq!(
        validate_request(&matrix, &image),
        Err(PublishError::AssetTooLarge { limit: MAX_IMAGE_BYTES })
    );
    let mut video = request(MediaKind::Video, "cap-video");
    video.asset_bytes = Some(vec![0; (MAX_VIDEO_BYTES + 1) as usize]);
    assert_eq!(
        validate_request(&matrix, &video),
        Err(PublishError::AssetTooLarge { limit: MAX_VIDEO_BYTES })
    );
}

#[test]
fn text_publish_with_bot_token_returns_message_id_and_channel_link() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![
        json_response(200, channel_json(CHANNEL_ID, 0, GUILD_ID)),
        json_response(200, message_json("900000000000000001", CHANNEL_ID, GUILD_ID)),
    ]);
    let adapter = DiscordPublishAdapter::new(transport.clone(), bot_credentials());
    let outcome = runtime
        .block_on(adapter.publish(&request(MediaKind::Text, "text-bot")))
        .expect("text published");
    assert_eq!(outcome.remote_id, "900000000000000001");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://discord.com/channels/111111111111111111/222222222222222222/900000000000000001")
    );
    let requests = transport.requests();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].url.ends_with(&format!("/channels/{CHANNEL_ID}")));
    let expected_auth = format!("Bot {BOT_TOKEN}");
    assert_eq!(header(&requests[0], "authorization"), Some(expected_auth.as_str()));
    assert!(requests[1].url.ends_with(&format!("/channels/{CHANNEL_ID}/messages")));
    let body = request_body(&requests[1]);
    assert_eq!(body["content"], "Hello Discord");
    assert_eq!(body["tts"], false);
}

#[test]
fn webhook_publish_reuses_sender_and_returns_fixed_channel_link() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![json_response(
        200,
        message_json("900000000000000002", CHANNEL_ID, GUILD_ID),
    )]);
    let adapter = DiscordPublishAdapter::new(transport.clone(), webhook_credentials());
    let outcome = runtime
        .block_on(adapter.publish(&request(MediaKind::Text, "text-webhook")))
        .expect("webhook published");
    assert_eq!(outcome.remote_id, "900000000000000002");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://discord.com/channels/111111111111111111/222222222222222222/900000000000000002")
    );
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].url,
        format!("{WEBHOOK_URL}?wait=true")
    );
    assert!(header(&requests[0], "authorization").is_none());
    assert_eq!(request_body(&requests[0])["content"], "Hello Discord");
}

#[test]
fn channel_mismatch_missing_channel_and_bad_webhook_fail_explicitly() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let empty = FakeTransport::new(vec![]);
    let adapter = DiscordPublishAdapter::new(empty.clone(), bot_credentials());
    let mut mismatched = request(MediaKind::Text, "channel-mismatch");
    mismatched.target_channel = Some("333333333333333333".to_string());
    let error = runtime
        .block_on(adapter.publish(&mismatched))
        .expect_err("target mismatch rejected");
    assert!(matches!(error, PublishError::InvalidRequest(_)));
    assert!(error.to_string().contains("does not match"));
    assert!(empty.requests().is_empty());

    let no_channel = DiscordCredentials::from_parts(None, Some(BOT_TOKEN), None, Some(GUILD_ID))
        .expect("bot without channel");
    let adapter = DiscordPublishAdapter::new(empty.clone(), no_channel);
    let error = runtime
        .block_on(adapter.publish(&request(MediaKind::Text, "no-channel")))
        .expect_err("missing channel rejected");
    assert!(error.to_string().contains("channel_id is required"));
    assert!(empty.requests().is_empty());

    let webhook = DiscordCredentials::from_parts(
        Some("https://discord.com/api/webhooks/123456789012345678/token"),
        None,
        None,
        None,
    )
    .expect("webhook");
    let adapter = DiscordPublishAdapter::new(empty.clone(), webhook);
    let mut fallback = request(MediaKind::Text, "webhook-fallback");
    fallback.target_channel = Some("333333333333333333".to_string());
    let error = runtime
        .block_on(adapter.publish(&fallback))
        .expect_err("webhook cannot switch channels");
    assert!(error.to_string().contains("fixed channel"));
    assert!(empty.requests().is_empty());
}

#[test]
fn permission_channel_type_and_guild_errors_are_explicit_without_fallback() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let forbidden = FakeTransport::new(vec![json_response(
        403,
        json!({"message": "Missing Permissions"}),
    )]);
    let adapter = DiscordPublishAdapter::new(forbidden.clone(), bot_credentials());
    let error = runtime
        .block_on(adapter.publish(&request(MediaKind::Text, "forbidden")))
        .expect_err("403 rejected");
    assert!(matches!(error, PublishError::ProviderFailure(_)));
    assert!(error.to_string().contains("permission denied"));
    assert!(!error.to_string().contains(BOT_TOKEN));
    assert_eq!(forbidden.requests().len(), 1, "no fallback POST after permission error");

    let voice = FakeTransport::new(vec![json_response(200, channel_json(CHANNEL_ID, 2, GUILD_ID))]);
    let adapter = DiscordPublishAdapter::new(voice, bot_credentials());
    let error = runtime
        .block_on(adapter.publish(&request(MediaKind::Text, "voice-channel")))
        .expect_err("voice channel rejected");
    assert!(matches!(error, PublishError::InvalidRequest(_)));
    assert!(error.to_string().contains("text or announcement"));

    let wrong_guild = FakeTransport::new(vec![json_response(
        200,
        channel_json(CHANNEL_ID, 0, "444444444444444444"),
    )]);
    let adapter = DiscordPublishAdapter::new(wrong_guild, bot_credentials());
    let error = runtime
        .block_on(adapter.publish(&request(MediaKind::Text, "wrong-guild")))
        .expect_err("wrong guild rejected");
    assert!(error.to_string().contains("selected guild"));
}

#[test]
fn image_publish_validates_size_type_and_sends_multipart_attachment() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let empty = FakeTransport::new(vec![]);
    let adapter = DiscordPublishAdapter::new(empty.clone(), bot_credentials());
    let mut oversized = request(MediaKind::Image, "img-big");
    oversized.asset_bytes = Some(vec![0; (MAX_IMAGE_BYTES + 1) as usize]);
    assert_eq!(
        runtime.block_on(adapter.publish(&oversized)),
        Err(PublishError::AssetTooLarge { limit: MAX_IMAGE_BYTES })
    );
    let mut not_image = request(MediaKind::Image, "img-bad");
    not_image.asset_bytes = Some(b"not an image".to_vec());
    let error = runtime.block_on(adapter.publish(&not_image)).expect_err("invalid image");
    assert!(error.to_string().contains("PNG, JPEG, GIF or WebP"));
    let mut mismatch = request(MediaKind::Image, "img-mismatch");
    mismatch.asset_bytes = Some(png_bytes());
    mismatch.metadata.insert("mime_type".to_string(), "image/gif".to_string());
    let error = runtime.block_on(adapter.publish(&mismatch)).expect_err("mime mismatch");
    assert!(error.to_string().contains("does not match"));
    assert!(empty.requests().is_empty(), "local validation happens before network");

    let transport = FakeTransport::new(vec![
        json_response(200, channel_json(CHANNEL_ID, 5, GUILD_ID)),
        json_response(200, message_json("900000000000000003", CHANNEL_ID, GUILD_ID)),
    ]);
    let adapter = DiscordPublishAdapter::new(transport.clone(), bot_credentials());
    let mut image = request(MediaKind::Image, "img-ok");
    image.caption = Some("Launch image".to_string());
    image.asset_bytes = Some(png_bytes());
    image.metadata.insert("alt".to_string(), "launch graphic".to_string());
    image.metadata.insert("filename".to_string(), "launch".to_string());
    let outcome = runtime.block_on(adapter.publish(&image)).expect("image published");
    assert_eq!(outcome.remote_id, "900000000000000003");
    let requests = transport.requests();
    assert_eq!(requests.len(), 2);
    let send = &requests[1];
    assert_eq!(send.files.len(), 1);
    assert_eq!(send.files[0].filename, "launch.png");
    assert_eq!(send.files[0].content_type, "image/png");
    assert_eq!(send.files[0].bytes, png_bytes());
    let payload = request_body(send);
    assert_eq!(payload["content"], "Launch image");
    assert_eq!(payload["attachments"][0]["filename"], "launch.png");
    assert_eq!(payload["attachments"][0]["description"], "launch graphic");
}

#[test]
fn video_publish_supports_mp4_and_webm_with_type_checks() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let empty = FakeTransport::new(vec![]);
    let adapter = DiscordPublishAdapter::new(empty.clone(), bot_credentials());
    let mut bad = request(MediaKind::Video, "video-bad");
    bad.asset_bytes = Some(b"not a video".to_vec());
    let error = runtime.block_on(adapter.publish(&bad)).expect_err("bad video");
    assert!(error.to_string().contains("MP4 or WebM"));
    let mut bad_declared = request(MediaKind::Video, "video-declared");
    bad_declared.asset_bytes = Some(mp4_bytes());
    bad_declared.metadata.insert("mime_type".to_string(), "video/webm".to_string());
    let error = runtime.block_on(adapter.publish(&bad_declared)).expect_err("mime mismatch");
    assert!(error.to_string().contains("does not match"));
    assert!(empty.requests().is_empty());

    for (bytes, mime, filename) in [
        (mp4_bytes(), "video/mp4", "clip.mp4"),
        (webm_bytes(), "video/webm", "clip.webm"),
    ] {
        let transport = FakeTransport::new(vec![
            json_response(200, channel_json(CHANNEL_ID, 0, GUILD_ID)),
            json_response(200, message_json("900000000000000004", CHANNEL_ID, GUILD_ID)),
        ]);
        let adapter = DiscordPublishAdapter::new(transport.clone(), bot_credentials());
        let mut video = request(MediaKind::Video, "video-ok");
        video.caption = Some("Clip".to_string());
        video.asset_bytes = Some(bytes.clone());
        video.metadata.insert("filename".to_string(), "clip".to_string());
        runtime.block_on(adapter.publish(&video)).expect("video published");
        let requests = transport.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[1].files.len(), 1);
        assert_eq!(requests[1].files[0].content_type, mime);
        assert_eq!(requests[1].files[0].filename, filename);
        assert_eq!(requests[1].files[0].bytes, bytes);
    }
}

#[test]
fn asset_download_is_unauthenticated_and_size_capped() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![
        raw_response(200, png_bytes()),
        json_response(200, channel_json(CHANNEL_ID, 0, GUILD_ID)),
        json_response(200, message_json("900000000000000005", CHANNEL_ID, GUILD_ID)),
    ]);
    let adapter = DiscordPublishAdapter::new(transport.clone(), bot_credentials());
    let mut image = request(MediaKind::Image, "img-url");
    image.asset_url = Some("https://cdn.invalid/image.png".to_string());
    runtime.block_on(adapter.publish(&image)).expect("image from url");
    let requests = transport.requests();
    assert_eq!(requests[0].url, "https://cdn.invalid/image.png");
    assert!(header(&requests[0], "authorization").is_none());

    let oversized = FakeTransport::new(vec![raw_response(
        200,
        vec![0; (MAX_IMAGE_BYTES + 1) as usize],
    )]);
    let adapter = DiscordPublishAdapter::new(oversized.clone(), bot_credentials());
    let mut big = request(MediaKind::Image, "img-url-big");
    big.asset_url = Some("https://cdn.invalid/big.png".to_string());
    assert_eq!(
        runtime.block_on(adapter.publish(&big)),
        Err(PublishError::AssetTooLarge { limit: MAX_IMAGE_BYTES })
    );
    assert_eq!(oversized.requests().len(), 1);
}

#[test]
fn rate_limit_errors_include_retry_after_and_never_echo_secrets() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![
        json_response(200, channel_json(CHANNEL_ID, 0, GUILD_ID)),
        retry_response(429, Some(7), json!({"message": "rate limited"})),
    ]);
    let adapter = DiscordPublishAdapter::new(transport, bot_credentials());
    let error = runtime
        .block_on(adapter.publish(&request(MediaKind::Text, "rate-limited")))
        .expect_err("rate limited");
    assert!(matches!(error, PublishError::ProviderFailure(_)));
    assert!(error.to_string().contains("retry after 7 seconds"));
    assert!(!error.to_string().contains(BOT_TOKEN));

    let webhook = FakeTransport::new(vec![retry_response(
        429,
        None,
        json!({"retry_after": 2.2, "echo": WEBHOOK_URL}),
    )]);
    let adapter = DiscordPublishAdapter::new(webhook, webhook_credentials());
    let error = runtime
        .block_on(adapter.publish(&request(MediaKind::Text, "rate-limited-webhook")))
        .expect_err("webhook rate limited");
    let rendered = error.to_string();
    assert!(rendered.contains("retry after 3 seconds"));
    assert!(!rendered.contains("synthetic-webhook-token"));
}

#[test]
fn discovery_lists_guilds_and_only_writable_channels() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let mut announcement = channel_json("9001", 5, GUILD_ID);
    announcement["position"] = json!(2);
    let mut voice = channel_json("9002", 2, GUILD_ID);
    voice["position"] = json!(0);
    let mut text = channel_json("9003", 0, GUILD_ID);
    text["position"] = json!(1);
    let mut category = channel_json("9004", 4, GUILD_ID);
    category["position"] = json!(0);
    let transport = FakeTransport::new(vec![
        json_response(
            200,
            json!([
                {"id": GUILD_ID, "name": "Community"},
                {"id": "333333333333333333", "name": "Announcements"}
            ]),
        ),
        json_response(200, json!([announcement, voice, text, category])),
        json_response(403, json!({"message": "Missing Access"})),
    ]);
    let provider = DiscordProvider::with_transport(transport.clone());
    let guilds = runtime
        .block_on(list_guilds(&provider, BOT_TOKEN))
        .expect("guilds listed");
    assert_eq!(guilds.len(), 2);
    assert_eq!(guilds[0].name, "Community");
    let channels = runtime
        .block_on(list_writable_channels(&provider, BOT_TOKEN, GUILD_ID))
        .expect("channels listed");
    let ids: Vec<&str> = channels.iter().map(|channel| channel.id.as_str()).collect();
    assert_eq!(ids, vec!["9003", "9001"], "text and announcement channels only");
    let error = runtime
        .block_on(list_guilds(&provider, BOT_TOKEN))
        .expect_err("forbidden guild discovery");
    assert!(error.contains("cannot access"));
}
