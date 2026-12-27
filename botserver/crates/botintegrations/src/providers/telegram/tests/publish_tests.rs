use super::*;
use crate::providers::telegram::{
    TelegramCredentials, TelegramPublishAdapter, MAX_CAPTION_CHARS, MAX_IMAGE_BYTES, MAX_TEXT_CHARS,
    MAX_VIDEO_BYTES,
};
use crate::publishing::{
    built_in_publishing_matrix, validate_request, PublishAdapter, PublishError,
};

fn credentials() -> TelegramCredentials {
    TelegramCredentials::from_parts(Some(BOT_TOKEN), Some(CHAT_ID)).expect("credentials")
}

fn chat_credentials() -> TelegramCredentials {
    TelegramCredentials::from_parts(Some(BOT_TOKEN), None).expect("credentials")
}

#[test]
fn capability_matrix_has_explicit_telegram_limits() {
    let matrix = built_in_publishing_matrix();
    let capability = matrix.capability("telegram").expect("telegram capability");
    assert!(capability.supports_text && capability.supports_image);
    assert!(capability.supports_video && capability.supports_link);
    assert_eq!(capability.max_caption_chars, MAX_CAPTION_CHARS);
    assert_eq!(capability.max_caption_chars, 1_024);
    assert_eq!(capability.max_text_chars, MAX_TEXT_CHARS);
    assert_eq!(capability.max_text_chars, 4_096);
    assert_eq!(capability.max_image_bytes, MAX_IMAGE_BYTES);
    assert_eq!(capability.max_video_bytes, MAX_VIDEO_BYTES);
    assert_eq!(capability.max_image_bytes, 10 * 1024 * 1024);
    assert_eq!(capability.max_video_bytes, 50 * 1024 * 1024);
    assert!(capability.image_mime_types.contains(&"image/png".to_string()));
    assert!(capability.image_mime_types.contains(&"image/jpeg".to_string()));
    assert!(capability.video_mime_types.contains(&"video/mp4".to_string()));
    assert_eq!(capability.max_attachments, 1);
    assert!(!capability.async_publish);
    assert!(capability.requires_connection);
    assert_eq!(capability.auth_kind, "token");
    assert!(capability.account_selection.contains(&"channel".to_string()));
    assert!(capability.account_selection.contains(&"group".to_string()));

    let text = request(MediaKind::Text, "cap-text-ok");
    assert!(validate_request(&matrix, &text).is_ok());
    let mut long_text = request(MediaKind::Text, "cap-text-long");
    long_text.caption = Some("x".repeat(4_097));
    assert_eq!(
        validate_request(&matrix, &long_text),
        Err(PublishError::CaptionTooLong { limit: 4_096 })
    );
    let mut long_caption = request(MediaKind::Image, "cap-caption");
    long_caption.asset_bytes = Some(png_bytes());
    long_caption.caption = Some("x".repeat(1_025));
    assert_eq!(
        validate_request(&matrix, &long_caption),
        Err(PublishError::CaptionTooLong { limit: 1_024 })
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
fn text_publish_returns_message_id_and_channel_link() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![json_response(
        200,
        message_json(42, -1001234567890, None),
    )]);
    let adapter = TelegramPublishAdapter::new(transport.clone(), credentials());
    assert_eq!(adapter.provider(), "telegram");
    let outcome = runtime
        .block_on(adapter.publish(&request(MediaKind::Text, "text-ok")))
        .expect("text published");
    assert_eq!(outcome.remote_id, "42");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://t.me/c/1234567890/42")
    );
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].url.ends_with("/sendMessage"));
    let body = request_body(&requests[0]);
    assert_eq!(body["chat_id"], json!(CHAT_ID));
    assert_eq!(body["text"], json!("Hello Telegram"));
}

#[test]
fn link_publish_composes_link_and_public_channel_link() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![json_response(
        200,
        message_json(43, -1001234567890, Some("updates")),
    )]);
    let adapter = TelegramPublishAdapter::new(transport.clone(), credentials());
    let mut link = request(MediaKind::Link, "link-ok");
    link.caption = Some("Read more".to_string());
    link.link = Some("https://example.com".to_string());
    let outcome = runtime.block_on(adapter.publish(&link)).expect("link published");
    assert_eq!(outcome.remote_id, "43");
    assert_eq!(outcome.permalink.as_deref(), Some("https://t.me/updates/43"));
    let body = request_body(&transport.requests()[0]);
    assert_eq!(body["text"], json!("Read more\nhttps://example.com"));
}

#[test]
fn target_chat_mismatch_and_missing_chat_fail_before_network() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let empty = FakeTransport::new(vec![]);
    let adapter = TelegramPublishAdapter::new(empty.clone(), credentials());
    let mut mismatched = request(MediaKind::Text, "text-mismatch");
    mismatched.target_channel = Some(SECOND_CHAT_ID.to_string());
    let error = runtime
        .block_on(adapter.publish(&mismatched))
        .expect_err("target mismatch rejected");
    assert!(matches!(error, PublishError::InvalidRequest(_)));
    assert!(error.to_string().contains("does not match"));
    assert!(empty.requests().is_empty());

    let adapter = TelegramPublishAdapter::new(empty.clone(), chat_credentials());
    let error = runtime
        .block_on(adapter.publish(&request(MediaKind::Text, "text-no-chat")))
        .expect_err("missing chat rejected");
    assert!(error.to_string().contains("chat_id is required"));
    assert!(empty.requests().is_empty());

    let mut invalid = request(MediaKind::Text, "text-invalid-chat");
    invalid.target_channel = Some("bad chat".to_string());
    let adapter = TelegramPublishAdapter::new(empty.clone(), chat_credentials());
    let error = runtime
        .block_on(adapter.publish(&invalid))
        .expect_err("invalid chat id rejected");
    assert!(matches!(error, PublishError::InvalidRequest(_)));
    assert!(empty.requests().is_empty());
}

#[test]
fn image_publish_validates_size_type_and_caption_then_uploads_photo() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let empty = FakeTransport::new(vec![]);
    let adapter = TelegramPublishAdapter::new(empty.clone(), credentials());
    let mut oversized = request(MediaKind::Image, "img-big");
    oversized.asset_bytes = Some(vec![0; (MAX_IMAGE_BYTES + 1) as usize]);
    assert_eq!(
        runtime.block_on(adapter.publish(&oversized)),
        Err(PublishError::AssetTooLarge { limit: MAX_IMAGE_BYTES })
    );
    let mut bad = request(MediaKind::Image, "img-bad");
    bad.asset_bytes = Some(b"not an image".to_vec());
    let error = runtime.block_on(adapter.publish(&bad)).expect_err("bad image");
    assert!(error.to_string().contains("PNG or JPEG"));
    let mut mismatch = request(MediaKind::Image, "img-mismatch");
    mismatch.asset_bytes = Some(png_bytes());
    mismatch.metadata.insert("mime_type".to_string(), "image/gif".to_string());
    let error = runtime.block_on(adapter.publish(&mismatch)).expect_err("mime mismatch");
    assert!(error.to_string().contains("does not match"));
    let mut long_caption = request(MediaKind::Image, "img-caption");
    long_caption.asset_bytes = Some(png_bytes());
    long_caption.caption = Some("x".repeat(MAX_CAPTION_CHARS + 1));
    assert_eq!(
        runtime.block_on(adapter.publish(&long_caption)),
        Err(PublishError::CaptionTooLong { limit: MAX_CAPTION_CHARS })
    );
    assert!(empty.requests().is_empty(), "local validation happens before network");

    let transport = FakeTransport::new(vec![json_response(
        200,
        message_json(44, -1001234567890, None),
    )]);
    let adapter = TelegramPublishAdapter::new(transport.clone(), credentials());
    let mut image = request(MediaKind::Image, "img-ok");
    image.caption = Some("Launch image".to_string());
    image.asset_bytes = Some(png_bytes());
    image.metadata.insert("filename".to_string(), "launch".to_string());
    let outcome = runtime.block_on(adapter.publish(&image)).expect("image published");
    assert_eq!(outcome.remote_id, "44");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://t.me/c/1234567890/44")
    );
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    let send = &requests[0];
    assert!(send.url.ends_with("/sendPhoto"));
    assert_eq!(form_value(send, "chat_id"), Some(CHAT_ID));
    assert_eq!(form_value(send, "caption"), Some("Launch image"));
    let file = send.file.as_ref().expect("photo upload");
    assert_eq!(file.field_name, "photo");
    assert_eq!(file.filename, "launch.png");
    assert_eq!(file.content_type, "image/png");
    assert_eq!(file.bytes, png_bytes());
}

#[test]
fn video_publish_validates_mp4_and_uploads_with_streaming() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let empty = FakeTransport::new(vec![]);
    let adapter = TelegramPublishAdapter::new(empty.clone(), credentials());
    let mut bad = request(MediaKind::Video, "video-bad");
    bad.asset_bytes = Some(b"not a video".to_vec());
    let error = runtime.block_on(adapter.publish(&bad)).expect_err("bad video");
    assert!(error.to_string().contains("MP4"));
    let mut mismatch = request(MediaKind::Video, "video-mismatch");
    mismatch.asset_bytes = Some(mp4_bytes());
    mismatch.metadata.insert("mime_type".to_string(), "video/webm".to_string());
    let error = runtime.block_on(adapter.publish(&mismatch)).expect_err("mime mismatch");
    assert!(error.to_string().contains("does not match"));
    assert!(empty.requests().is_empty());

    let transport = FakeTransport::new(vec![json_response(
        200,
        message_json(45, -1001234567890, None),
    )]);
    let adapter = TelegramPublishAdapter::new(transport.clone(), credentials());
    let mut video = request(MediaKind::Video, "video-ok");
    video.caption = Some("Clip".to_string());
    video.asset_bytes = Some(mp4_bytes());
    video.metadata.insert("filename".to_string(), "clip".to_string());
    let outcome = runtime.block_on(adapter.publish(&video)).expect("video published");
    assert_eq!(outcome.remote_id, "45");
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    let send = &requests[0];
    assert!(send.url.ends_with("/sendVideo"));
    assert_eq!(form_value(send, "supports_streaming"), Some("true"));
    let file = send.file.as_ref().expect("video upload");
    assert_eq!(file.field_name, "video");
    assert_eq!(file.filename, "clip.mp4");
    assert_eq!(file.content_type, "video/mp4");
    assert_eq!(file.bytes, mp4_bytes());
}

#[test]
fn asset_download_is_unauthenticated_and_size_capped() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![
        raw_response(200, png_bytes()),
        json_response(200, message_json(46, -1001234567890, None)),
    ]);
    let adapter = TelegramPublishAdapter::new(transport.clone(), credentials());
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
    let adapter = TelegramPublishAdapter::new(oversized.clone(), credentials());
    let mut big = request(MediaKind::Image, "img-url-big");
    big.asset_url = Some("https://cdn.invalid/big.png".to_string());
    assert_eq!(
        runtime.block_on(adapter.publish(&big)),
        Err(PublishError::AssetTooLarge { limit: MAX_IMAGE_BYTES })
    );
    assert_eq!(oversized.requests().len(), 1);
}

#[test]
fn rate_limit_and_provider_errors_are_explicit_without_echoing_secrets() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let limited = FakeTransport::new(vec![retry_response(
        429,
        Some(7),
        json!({
            "ok": false,
            "error_code": 429,
            "description": "Too Many Requests: retry after 7",
            "parameters": {"retry_after": 7},
            "echo": BOT_TOKEN
        }),
    )]);
    let adapter = TelegramPublishAdapter::new(limited, credentials());
    let error = runtime
        .block_on(adapter.publish(&request(MediaKind::Text, "rate-limited")))
        .expect_err("rate limited");
    assert!(matches!(error, PublishError::ProviderFailure(_)));
    assert!(error.to_string().contains("retry after 7 seconds"));
    assert!(!error.to_string().contains(BOT_TOKEN));

    let forbidden = FakeTransport::new(vec![json_response(
        403,
        json!({"ok": false, "error_code": 403, "description": "Forbidden: not enough rights"}),
    )]);
    let adapter = TelegramPublishAdapter::new(forbidden.clone(), credentials());
    let error = runtime
        .block_on(adapter.publish(&request(MediaKind::Text, "forbidden")))
        .expect_err("403 rejected");
    assert!(matches!(error, PublishError::ProviderFailure(_)));
    assert!(error.to_string().contains("permission denied"));
    assert!(!error.to_string().contains(BOT_TOKEN));
    assert_eq!(forbidden.requests().len(), 1, "no fallback after permission error");

    let not_found = FakeTransport::new(vec![json_response(
        400,
        json!({"ok": false, "error_code": 400, "description": "Bad Request: chat not found"}),
    )]);
    let adapter = TelegramPublishAdapter::new(not_found, credentials());
    let error = runtime
        .block_on(adapter.publish(&request(MediaKind::Text, "missing-chat")))
        .expect_err("chat not found rejected");
    assert!(error.to_string().contains("not found"));

    let too_big = FakeTransport::new(vec![json_response(
        400,
        json!({"ok": false, "error_code": 400, "description": "Bad Request: file is too big"}),
    )]);
    let adapter = TelegramPublishAdapter::new(too_big, credentials());
    let mut image = request(MediaKind::Image, "img-too-big");
    image.asset_bytes = Some(png_bytes());
    assert_eq!(
        runtime.block_on(adapter.publish(&image)),
        Err(PublishError::AssetTooLarge { limit: MAX_IMAGE_BYTES })
    );
}
