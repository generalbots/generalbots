use super::*;
use crate::providers::mastodon::action::{
    media_request_from_action_params, request_from_action_params,
};
use crate::providers::mastodon::limits::{
    MAX_IMAGE_BYTES, MAX_TEXT_CHARS, MAX_VIDEO_BYTES,
};
use crate::providers::mastodon::publish::MastodonPublishAdapter;
use crate::publishing::{
    built_in_publishing_matrix, validate_request, PublishAdapter, PublishError, PublishOutbox,
};

#[test]
fn mastodon_capability_matrix_and_validation_reflect_media_limits() {
    let matrix = built_in_publishing_matrix();
    let capability = matrix
        .capability("mastodon")
        .expect("mastodon capability");
    assert!(capability.supports_text && capability.supports_image);
    assert!(capability.supports_video && capability.supports_link);
    assert_eq!(capability.max_caption_chars, MAX_TEXT_CHARS);
    assert_eq!(capability.max_image_bytes, MAX_IMAGE_BYTES);
    assert_eq!(capability.max_video_bytes, MAX_VIDEO_BYTES);
    assert_eq!(capability.max_attachments, 1);
    assert!(capability.async_publish);
    assert!(capability.requires_connection);
    assert!(!capability.token_refresh);
    assert_eq!(capability.auth_kind, "token");
    assert!(capability.account_selection.contains(&"account".to_string()));
    assert!(capability.image_mime_types.contains(&"image/png".to_string()));
    assert!(capability.image_mime_types.contains(&"image/webp".to_string()));
    assert!(capability.video_mime_types.contains(&"video/mp4".to_string()));
    assert!(capability.video_mime_types.contains(&"video/webm".to_string()));

    let mut text = request(MediaKind::Text, "cap-text");
    assert!(validate_request(&matrix, &text).is_ok());
    text.caption = Some("x".repeat(MAX_TEXT_CHARS + 1));
    assert_eq!(
        validate_request(&matrix, &text),
        Err(PublishError::CaptionTooLong { limit: 500 })
    );
    let mut image = request(MediaKind::Image, "cap-image");
    image.asset_bytes = Some(vec![0; (MAX_IMAGE_BYTES + 1) as usize]);
    assert_eq!(
        validate_request(&matrix, &image),
        Err(PublishError::AssetTooLarge {
            limit: MAX_IMAGE_BYTES
        })
    );
    let mut video = request(MediaKind::Video, "cap-video");
    video.asset_bytes = Some(vec![0; (MAX_VIDEO_BYTES + 1) as usize]);
    assert_eq!(
        validate_request(&matrix, &video),
        Err(PublishError::AssetTooLarge {
            limit: MAX_VIDEO_BYTES
        })
    );
}

#[test]
fn mastodon_registry_and_safe_actions_cover_implemented_surface() {
    let implemented = crate::providers::implemented_action_names("mastodon");
    assert_eq!(
        implemented,
        crate::providers::mastodon::MASTODON_IMPLEMENTED_ACTIONS
    );
    assert_eq!(
        implemented,
        crate::providers::generic::social_platforms::MASTODON_SPEC.action_keys
    );
    let actions = crate::providers::llm_safe_actions("mastodon");
    let names: Vec<&str> = actions.iter().map(|action| action.name.as_str()).collect();
    for key in implemented {
        assert!(names.contains(key), "missing safe action metadata for {key}");
    }
    let rendered = serde_json::to_string(&actions).expect("serialize safe actions");
    for banned in [
        "secret",
        "token",
        "vault",
        "access_key",
        "api_key",
        "password",
        "authorization",
    ] {
        assert!(
            !rendered.to_lowercase().contains(banned),
            "safe metadata leaked {banned}"
        );
    }
}

#[test]
fn mastodon_text_publish_sets_visibility_spoiler_and_permalink() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![json_response(
        200,
        created_status_json("5001"),
    )]);
    let adapter = MastodonPublishAdapter::new(transport.clone(), credentials())
        .expect("mastodon adapter");
    let mut text = request(MediaKind::Text, "text-ok");
    text.metadata.insert("visibility".to_string(), "unlisted".to_string());
    text.metadata.insert("spoiler_text".to_string(), "content warning".to_string());
    text.metadata.insert("sensitive".to_string(), "true".to_string());
    text.metadata.insert("language".to_string(), "EN".to_string());
    let outcome = runtime
        .block_on(adapter.publish(&text))
        .expect("status published");
    assert_eq!(outcome.remote_id, "5001");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://mastodon.example/@alice/5001")
    );
    assert_eq!(adapter.provider(), "mastodon");
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, reqwest::Method::POST);
    assert_eq!(requests[0].url, format!("{BASE_URL}/api/v1/statuses"));
    let body = parse_body(&requests[0]);
    assert_eq!(body["status"], json!("Hello https://example.com/a"));
    assert_eq!(body["visibility"], json!("unlisted"));
    assert_eq!(body["spoiler_text"], json!("content warning"));
    assert_eq!(body["sensitive"], json!(true));
    assert_eq!(body["language"], json!("en"));
    assert!(body.get("media_ids").is_none());
}

#[test]
fn mastodon_image_publish_uploads_polls_and_attaches_media_id() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![
        media_pending("media1", 202),
        media_pending("media1", 206),
        media_ready("media1"),
        json_response(200, created_status_json("5002")),
    ]);
    let polling = client(transport.clone()).with_poll_policy(3, 0);
    let adapter = MastodonPublishAdapter::with_client(polling, credentials());
    let mut image = request(MediaKind::Image, "image-ok");
    image.asset_bytes = Some(png_bytes(800, 600));
    image.metadata.insert("alt".to_string(), "alt text".to_string());
    image.metadata.insert("filename".to_string(), "photo.png".to_string());
    image.metadata.insert("mime_type".to_string(), "image/png".to_string());
    let outcome = runtime.block_on(adapter.publish(&image)).expect("image published");
    assert_eq!(outcome.remote_id, "5002");
    let requests = transport.requests();
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[0].method, reqwest::Method::POST);
    assert_eq!(requests[0].url, format!("{BASE_URL}/api/v2/media"));
    let content_type = requests[0]
        .headers
        .iter()
        .find(|(name, _)| *name == "content-type")
        .map(|(_, value)| value.as_str())
        .unwrap_or("");
    assert!(content_type.starts_with("multipart/form-data; boundary="));
    let upload_body = request_body_text(&requests[0]);
    assert!(upload_body.contains("name=\"description\""));
    assert!(upload_body.contains("alt text"));
    assert!(upload_body.contains("name=\"file\"; filename=\"photo.png\""));
    assert!(upload_body.contains("Content-Type: image/png"));
    assert_eq!(requests[1].url, format!("{BASE_URL}/api/v1/media/media1"));
    assert_eq!(requests[2].url, format!("{BASE_URL}/api/v1/media/media1"));
    let body = parse_body(&requests[3]);
    assert_eq!(body["media_ids"], json!(["media1"]));
    assert_eq!(body["visibility"], json!("public"));
}

#[test]
fn mastodon_video_publish_accepts_webm_and_polls_processing() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![
        media_pending("media9", 202),
        media_ready("media9"),
        json_response(200, created_status_json("5009")),
    ]);
    let polling = client(transport.clone()).with_poll_policy(3, 0);
    let adapter = MastodonPublishAdapter::with_client(polling, credentials());
    let mut video = request(MediaKind::Video, "video-ok");
    video.caption = Some(String::new());
    video.asset_bytes = Some(webm_bytes());
    video.metadata.insert("alt".to_string(), "clip".to_string());
    video.metadata.insert("filename".to_string(), "clip.webm".to_string());
    video.metadata.insert("mime_type".to_string(), "video/webm".to_string());
    let outcome = runtime.block_on(adapter.publish(&video)).expect("video published");
    assert_eq!(outcome.remote_id, "5009");
    let requests = transport.requests();
    assert_eq!(requests.len(), 3);
    let content_type = requests[0]
        .headers
        .iter()
        .find(|(name, _)| *name == "content-type")
        .map(|(_, value)| value.as_str())
        .unwrap_or("");
    assert!(content_type.starts_with("multipart/form-data; boundary="));
    let upload_body = request_body_text(&requests[0]);
    assert!(upload_body.contains("Content-Type: video/webm"));
    assert!(upload_body.contains("filename=\"clip.webm\""));
    let payload = parse_body(&requests[2]);
    assert_eq!(payload["media_ids"], json!(["media9"]));
    assert!(payload.get("status").is_none(), "empty media-only caption omitted");
}

#[test]
fn mastodon_media_validation_and_pending_errors_are_explicit() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let no_network = FakeTransport::new(vec![]);
    let adapter = MastodonPublishAdapter::new(no_network.clone(), credentials())
        .expect("adapter");
    let mut too_long = request(MediaKind::Text, "too-long");
    too_long.caption = Some("x".repeat(MAX_TEXT_CHARS + 1));
    let error = runtime
        .block_on(adapter.publish(&too_long))
        .expect_err("overlong text rejected");
    assert!(error.to_string().contains("500"));

    let mut bad_visibility = request(MediaKind::Text, "bad-visibility");
    bad_visibility
        .metadata
        .insert("visibility".to_string(), "secret".to_string());
    let error = runtime
        .block_on(adapter.publish(&bad_visibility))
        .expect_err("invalid visibility rejected");
    assert!(error.to_string().contains("visibility"));

    let mut bad_spoiler = request(MediaKind::Text, "bad-spoiler");
    bad_spoiler
        .metadata
        .insert("spoiler_text".to_string(), "x".repeat(501));
    let error = runtime
        .block_on(adapter.publish(&bad_spoiler))
        .expect_err("overlong spoiler rejected");
    assert!(error.to_string().contains("spoiler"));

    let mut huge = request(MediaKind::Image, "huge-image");
    huge.asset_bytes = Some(vec![0; (MAX_IMAGE_BYTES + 1) as usize]);
    let error = runtime
        .block_on(adapter.publish(&huge))
        .expect_err("oversized image rejected");
    assert!(matches!(error, PublishError::AssetTooLarge { .. }));

    let mut not_image = request(MediaKind::Image, "not-image");
    not_image.asset_bytes = Some(b"plain text".to_vec());
    let error = runtime
        .block_on(adapter.publish(&not_image))
        .expect_err("invalid image rejected");
    assert!(error.to_string().contains("PNG"));

    let mut mismatch = request(MediaKind::Video, "mismatch");
    mismatch.asset_bytes = Some(mp4_bytes());
    mismatch
        .metadata
        .insert("mime_type".to_string(), "video/webm".to_string());
    let error = runtime
        .block_on(adapter.publish(&mismatch))
        .expect_err("declared MIME mismatch rejected");
    assert!(error.to_string().contains("MIME"));

    let mut bad_alt = request(MediaKind::Image, "bad-alt");
    bad_alt.asset_bytes = Some(png_bytes(10, 10));
    bad_alt
        .metadata
        .insert("alt".to_string(), "x".repeat(513));
    let error = runtime
        .block_on(adapter.publish(&bad_alt))
        .expect_err("overlong alt rejected");
    assert!(error.to_string().contains("description"));
    assert!(no_network.requests().is_empty(), "local validation never calls the network");

    let pending_transport = FakeTransport::new(vec![
        media_pending("mediap", 202),
        media_pending("mediap", 206),
    ]);
    let pending_client = MastodonClient::new(pending_transport.clone(), BASE_URL)
        .expect("client")
        .with_poll_policy(1, 0);
    let adapter = MastodonPublishAdapter::with_client(pending_client, credentials());
    let mut pending = request(MediaKind::Image, "pending");
    pending.asset_bytes = Some(png_bytes(10, 10));
    let error = runtime
        .block_on(adapter.publish(&pending))
        .expect_err("pending media fails explicitly");
    assert!(error.to_string().contains("pending"));
    assert!(!error.to_string().contains(ACCESS_TOKEN));
}

#[test]
fn mastodon_provider_errors_are_static_and_never_leak_tokens() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let cases = [
        (401, "credentials were rejected"),
        (403, "credentials were rejected"),
        (422, "character and media limits"),
        (429, "rate limited"),
        (500, "provider request failed"),
    ];
    for (status, expected) in cases {
        let transport = FakeTransport::new(vec![json_response(
            status,
            json!({ "error": format!("raw body {ACCESS_TOKEN}") }),
        )]);
        let adapter = MastodonPublishAdapter::new(transport, credentials())
            .expect("adapter");
        let error = runtime
            .block_on(adapter.publish(&request(MediaKind::Text, "error-case")))
            .expect_err("provider error surfaced");
        let rendered = error.to_string();
        assert!(rendered.contains(expected), "{status}: {rendered}");
        assert!(!rendered.contains(ACCESS_TOKEN));
        assert!(!rendered.contains("raw body"));
    }
    let failed_media = FakeTransport::new(vec![
        media_pending("mediax", 202),
        json_response(422, json!({ "error": "unsupported media" })),
    ]);
    let client = MastodonClient::new(failed_media, BASE_URL)
        .expect("client")
        .with_poll_policy(2, 0);
    let adapter = MastodonPublishAdapter::with_client(client, credentials());
    let mut image = request(MediaKind::Image, "failed-media");
    image.asset_bytes = Some(png_bytes(10, 10));
    let error = runtime
        .block_on(adapter.publish(&image))
        .expect_err("failed media rejected");
    assert!(error.to_string().contains("rejected the uploaded media"));
}

#[test]
fn mastodon_action_parameters_build_publish_and_media_requests() {
    let created = request_from_action_params(&json!({
        "data": {
            "text": "Hello",
            "image_url": "https://cdn.example/photo.png",
            "alt": "description",
            "visibility": "private",
            "spoiler_text": "cw",
            "sensitive": true,
            "language": "pt-BR"
        }
    }))
    .expect("create request built");
    assert_eq!(created.destination.as_str(), "mastodon");
    assert_eq!(created.media_kind, MediaKind::Image);
    assert_eq!(created.caption.as_deref(), Some("Hello"));
    assert_eq!(created.asset_url.as_deref(), Some("https://cdn.example/photo.png"));
    assert_eq!(created.metadata.get("visibility").map(String::as_str), Some("private"));
    assert_eq!(created.metadata.get("spoiler_text").map(String::as_str), Some("cw"));
    assert_eq!(created.metadata.get("sensitive").map(String::as_str), Some("true"));
    assert_eq!(created.metadata.get("language").map(String::as_str), Some("pt-BR"));

    let both = request_from_action_params(&json!({
        "image_url": "https://cdn.example/photo.png",
        "video_url": "https://cdn.example/clip.mp4"
    }));
    assert!(both.is_err());

    let upload = media_request_from_action_params(&json!({
        "asset_url": "https://cdn.example/clip.mp4",
        "alt": "clip description",
        "filename": "clip.mp4"
    }))
    .expect("media request built");
    assert_eq!(upload.media_kind, MediaKind::Video);
    assert_eq!(upload.metadata.get("alt").map(String::as_str), Some("clip description"));
    let missing = media_request_from_action_params(&json!({ "alt": "none" }));
    assert!(matches!(missing, Err(PublishError::MissingAsset)));
}

#[test]
fn deterministic_mastodon_fixture_is_idempotent() {
    let now = chrono::Utc::now();
    let mut outbox = PublishOutbox::new();
    let fixture = request(MediaKind::Text, "fixture-repeat");
    let first = outbox.enqueue(fixture.clone(), now).expect("first enqueue");
    let second = outbox.enqueue(fixture.clone(), now).expect("idempotent replay");
    assert_eq!(first.receipt.id, second.receipt.id);
    assert_eq!(outbox.entries().len(), 1);
    assert_eq!(first.receipt.content_fingerprint, fixture.content_fingerprint());

    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let mut outcomes = Vec::new();
    for _ in 0..2 {
        let transport = FakeTransport::new(vec![json_response(
            200,
            created_status_json("7777"),
        )]);
        let adapter = MastodonPublishAdapter::new(transport, credentials())
            .expect("adapter");
        outcomes.push(runtime.block_on(adapter.publish(&fixture)).expect("fixture publish"));
    }
    assert_eq!(outcomes[0], outcomes[1]);
    assert_eq!(outcomes[0].remote_id, "7777");
    assert_eq!(
        outcomes[0].permalink.as_deref(),
        Some("https://mastodon.example/@alice/7777")
    );
}
