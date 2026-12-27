use super::*;
use crate::providers::threads::limits::{
    MAX_IMAGE_BYTES, MAX_VIDEO_DURATION_SECS, MIN_ASPECT_RATIO_MILLI,
    MAX_ASPECT_RATIO_MILLI,
};
use crate::providers::threads::publish::ThreadsPublishAdapter;
use crate::providers::threads::ThreadsCredentials;
use crate::publishing::{
    built_in_publishing_matrix, validate_request, MediaKind, PublishAdapter, PublishError,
};

fn credentials() -> ThreadsCredentials {
    ThreadsCredentials::from_parts(
        Some(ACCESS_TOKEN),
        None,
        Some(ACCOUNT_ID),
        Some(USERNAME),
    )
    .expect("synthetic threads credentials")
}

#[test]
fn capability_matrix_has_explicit_threads_limits_and_scopes() {
    let matrix = built_in_publishing_matrix();
    let capability = matrix.capability("threads").cloned().expect("threads capability");
    assert!(capability.supports_text && capability.supports_image);
    assert!(capability.supports_video && capability.supports_link);
    assert_eq!(capability.max_caption_chars, 500);
    assert_eq!(capability.max_image_bytes, MAX_IMAGE_BYTES);
    assert_eq!(capability.max_image_bytes, 8 * 1024 * 1024);
    assert_eq!(capability.max_video_bytes, 1024 * 1024 * 1024);
    assert_eq!(capability.max_video_duration_secs, MAX_VIDEO_DURATION_SECS);
    assert_eq!(capability.min_image_aspect_ratio_milli, MIN_ASPECT_RATIO_MILLI);
    assert_eq!(capability.max_image_aspect_ratio_milli, MAX_ASPECT_RATIO_MILLI);
    assert_eq!(capability.image_mime_types.len(), 2);
    assert!(capability.image_mime_types.contains(&"image/jpeg".to_string()));
    assert!(capability.image_mime_types.contains(&"image/png".to_string()));
    assert_eq!(capability.video_mime_types.len(), 2);
    assert!(capability.video_mime_types.contains(&"video/mp4".to_string()));
    assert!(capability
        .video_mime_types
        .contains(&"video/quicktime".to_string()));
    assert_eq!(capability.max_attachments, 1);
    assert!(capability.async_publish);
    assert!(capability.token_refresh);
    assert!(capability.requires_connection);
    assert_eq!(capability.auth_kind, "oauth2");
    assert!(capability.scopes.iter().any(|scope| scope == "threads_basic"));
    assert!(capability
        .scopes
        .iter()
        .any(|scope| scope == "threads_content_publish"));
    assert!(capability.account_selection.contains(&"account".to_string()));

    let mut too_long = request(MediaKind::Text, "cap-text");
    too_long.caption = Some("x".repeat(501));
    assert_eq!(
        validate_request(&matrix, &too_long),
        Err(PublishError::CaptionTooLong { limit: 500 })
    );
    let mut oversized = request(MediaKind::Image, "cap-image");
    oversized.asset_url = Some("https://assets.invalid/photo.jpg".to_string());
    oversized.asset_bytes = Some(vec![0; (MAX_IMAGE_BYTES + 1) as usize]);
    assert_eq!(
        validate_request(&matrix, &oversized),
        Err(PublishError::AssetTooLarge {
            limit: MAX_IMAGE_BYTES
        })
    );
}

#[test]
fn text_publish_creates_container_publishes_and_returns_permalink() {
    let (provider, transport) = fixture_provider(vec![
        profile_response(),
        json_response(200, json!({ "id": "container-text" })),
        json_response(200, json!({ "id": "post-text" })),
    ]);
    let adapter = ThreadsPublishAdapter::with_provider(provider, credentials());
    let outcome = runtime()
        .block_on(adapter.publish(&request(MediaKind::Text, "threads-text")))
        .expect("text publish");
    assert_eq!(outcome.remote_id, "post-text");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://www.threads.net/@alice.threads/post/post-text")
    );
    let requests = transport.requests();
    assert_eq!(requests.len(), 3, "profile, container create and publish");
    assert_eq!(requests[0].method, reqwest::Method::GET);
    assert!(requests[0].url.ends_with("/v1.0/me"));
    assert!(!requests[0].url.contains(ACCESS_TOKEN));
    assert_eq!(
        query_value(&requests[0], "access_token").as_deref(),
        Some(ACCESS_TOKEN)
    );
    assert!(query_value(&requests[0], "fields")
        .unwrap_or_default()
        .contains("username"));
    assert_eq!(requests[1].method, reqwest::Method::POST);
    assert!(requests[1].url.ends_with(&format!("/{ACCOUNT_ID}/threads")));
    assert_eq!(form_value(&requests[1], "media_type").as_deref(), Some("TEXT"));
    assert_eq!(form_value(&requests[1], "text").as_deref(), Some("Hello Threads"));
    assert_eq!(
        form_value(&requests[1], "access_token").as_deref(),
        Some(ACCESS_TOKEN)
    );
    assert_eq!(
        requests[2].url,
        format!("https://graph.threads.net/v1.0/{ACCOUNT_ID}/threads_publish")
    );
    assert_eq!(
        form_value(&requests[2], "creation_id").as_deref(),
        Some("container-text")
    );
}

#[test]
fn link_publish_appends_link_to_caption_text() {
    let (provider, transport) = fixture_provider(vec![
        profile_response(),
        json_response(200, json!({ "id": "container-link" })),
        json_response(200, json!({ "id": "post-link" })),
    ]);
    let adapter = ThreadsPublishAdapter::with_provider(provider, credentials());
    let mut link = request(MediaKind::Link, "threads-link");
    link.caption = Some("Read this".to_string());
    link.link = Some("https://example.com/launch".to_string());
    runtime()
        .block_on(adapter.publish(&link))
        .expect("link publish");
    let requests = transport.requests();
    let text = form_value(&requests[1], "text").unwrap_or_default();
    assert_eq!(text, "Read this\nhttps://example.com/launch");
    assert_eq!(form_value(&requests[1], "media_type").as_deref(), Some("TEXT"));
}

#[test]
fn image_publish_polls_ready_container_and_passes_image_url() {
    let (provider, transport) = fixture_provider(vec![
        profile_response(),
        json_response(200, json!({ "id": "container-img" })),
        json_response(200, json!({ "status": "FINISHED" })),
        json_response(200, json!({ "id": "post-img" })),
    ]);
    let adapter = ThreadsPublishAdapter::with_provider(provider, credentials());
    let mut image = request(MediaKind::Image, "threads-image");
    image.caption = Some("Photo caption".to_string());
    image.asset_url = Some("https://assets.invalid/photo.jpg".to_string());
    image.asset_bytes = Some(jpeg_bytes(1080, 1350));
    let outcome = runtime().block_on(adapter.publish(&image)).expect("image publish");
    assert_eq!(outcome.remote_id, "post-img");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://www.threads.net/@alice.threads/post/post-img")
    );
    let requests = transport.requests();
    assert_eq!(requests.len(), 4, "profile, create, status, publish");
    assert_eq!(form_value(&requests[1], "media_type").as_deref(), Some("IMAGE"));
    assert_eq!(
        form_value(&requests[1], "image_url").as_deref(),
        Some("https://assets.invalid/photo.jpg")
    );
    assert!(form_value(&requests[1], "video_url").is_none());
    assert_eq!(requests[2].method, reqwest::Method::GET);
    assert!(requests[2].url.ends_with("/container-img"));
    assert!(query_value(&requests[2], "fields")
        .unwrap_or_default()
        .contains("status"));
    assert_eq!(
        form_value(&requests[3], "creation_id").as_deref(),
        Some("container-img")
    );
}

#[test]
fn image_asset_url_is_downloaded_and_validated_before_provider_calls() {
    let (provider, transport) = fixture_provider(vec![
        raw_response(200, png_bytes(1080, 1080)),
        profile_response(),
        json_response(200, json!({ "id": "container-png" })),
        json_response(200, json!({ "status": "FINISHED" })),
        json_response(200, json!({ "id": "post-png" })),
    ]);
    let adapter = ThreadsPublishAdapter::with_provider(provider, credentials());
    let mut image = request(MediaKind::Image, "threads-png-url");
    image.asset_url = Some("https://assets.invalid/photo.png".to_string());
    let outcome = runtime().block_on(adapter.publish(&image)).expect("png publish");
    assert_eq!(outcome.remote_id, "post-png");
    let requests = transport.requests();
    assert_eq!(requests.len(), 5);
    assert_eq!(requests[0].url, "https://assets.invalid/photo.png");
    assert_eq!(requests[0].method, reqwest::Method::GET);
    assert_eq!(
        form_value(&requests[2], "image_url").as_deref(),
        Some("https://assets.invalid/photo.png")
    );
}

#[test]
fn video_publish_polls_in_progress_until_finished_then_publishes() {
    let (provider, transport) = fixture_provider(vec![
        profile_response(),
        json_response(200, json!({ "id": "container-video" })),
        json_response(200, json!({ "status": "IN_PROGRESS" })),
        json_response(200, json!({ "status": "IN_PROGRESS" })),
        json_response(200, json!({ "status": "FINISHED" })),
        json_response(200, json!({ "id": "post-video" })),
    ]);
    let adapter = ThreadsPublishAdapter::with_provider(provider, credentials());
    let mut video = request(MediaKind::Video, "threads-video");
    video.asset_url = Some("https://assets.invalid/clip.mp4".to_string());
    video.asset_bytes = Some(mp4_bytes(15, b"mp4 "));
    video.metadata.insert("mime_type".to_string(), "video/mp4".to_string());
    let outcome = runtime().block_on(adapter.publish(&video)).expect("video publish");
    assert_eq!(outcome.remote_id, "post-video");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://www.threads.net/@alice.threads/post/post-video")
    );
    let requests = transport.requests();
    assert_eq!(requests.len(), 6, "profile, create, 3 status polls, publish");
    assert_eq!(form_value(&requests[1], "media_type").as_deref(), Some("VIDEO"));
    assert_eq!(
        form_value(&requests[1], "video_url").as_deref(),
        Some("https://assets.invalid/clip.mp4")
    );
    assert!(form_value(&requests[1], "image_url").is_none());
    assert_eq!(requests[2].method, reqwest::Method::GET);
    assert!(requests[2].url.ends_with("/container-video"));
    assert_eq!(
        form_value(&requests[5], "creation_id").as_deref(),
        Some("container-video")
    );
}

#[test]
fn video_mov_is_accepted_with_quicktime_mime() {
    let (provider, transport) = fixture_provider(vec![
        profile_response(),
        json_response(200, json!({ "id": "container-mov" })),
        json_response(200, json!({ "status": "FINISHED" })),
        json_response(200, json!({ "id": "post-mov" })),
    ]);
    let adapter = ThreadsPublishAdapter::with_provider(provider, credentials());
    let mut video = request(MediaKind::Video, "threads-mov");
    video.asset_url = Some("https://assets.invalid/clip.mov".to_string());
    video.asset_bytes = Some(mp4_bytes(30, b"qt  "));
    video
        .metadata
        .insert("mime_type".to_string(), "video/quicktime".to_string());
    let outcome = runtime().block_on(adapter.publish(&video)).expect("mov publish");
    assert_eq!(outcome.remote_id, "post-mov");
    assert_eq!(transport.requests().len(), 4);
}

#[test]
fn unsupported_media_sizes_aspect_and_durations_are_rejected_before_network() {
    let (provider, transport) = fixture_provider(vec![]);
    let adapter = ThreadsPublishAdapter::with_provider(provider, credentials());

    let mut long_text = request(MediaKind::Text, "long-text");
    long_text.caption = Some("x".repeat(501));
    assert_eq!(
        runtime().block_on(adapter.publish(&long_text)),
        Err(PublishError::CaptionTooLong { limit: 500 })
    );

    let mut gif = request(MediaKind::Image, "gif");
    gif.asset_url = Some("https://assets.invalid/photo.gif".to_string());
    gif.asset_bytes = Some(b"GIF89a".to_vec());
    let error = runtime().block_on(adapter.publish(&gif)).expect_err("gif rejected");
    assert!(matches!(error, PublishError::InvalidRequest(_)));
    assert!(error.to_string().contains("JPEG or PNG"));

    let mut small = request(MediaKind::Image, "small");
    small.asset_url = Some("https://assets.invalid/photo.png".to_string());
    small.asset_bytes = Some(png_bytes(100, 100));
    let error = runtime().block_on(adapter.publish(&small)).expect_err("small image rejected");
    assert!(error.to_string().contains("320x320"));

    let mut wide = request(MediaKind::Image, "wide");
    wide.asset_url = Some("https://assets.invalid/photo.png".to_string());
    wide.asset_bytes = Some(png_bytes(1441, 320));
    let error = runtime().block_on(adapter.publish(&wide)).expect_err("wide image rejected");
    assert!(error.to_string().contains("1440x1800"));

    let mut bytes_only = request(MediaKind::Image, "bytes-only");
    bytes_only.asset_bytes = Some(png_bytes(1080, 1080));
    let error = runtime()
        .block_on(adapter.publish(&bytes_only))
        .expect_err("bytes-only image rejected");
    assert!(error.to_string().contains("public asset_url"));

    let mut webm = request(MediaKind::Video, "webm");
    webm.asset_url = Some("https://assets.invalid/clip.webm".to_string());
    webm.asset_bytes = Some(vec![0x1A, 0x45, 0xDF, 0xA3, 0, 0, 0, 0]);
    let error = runtime().block_on(adapter.publish(&webm)).expect_err("webm rejected");
    assert!(error.to_string().contains("MP4 or MOV"));

    let mut too_long_video = request(MediaKind::Video, "long-video");
    too_long_video.asset_url = Some("https://assets.invalid/clip.mp4".to_string());
    too_long_video.asset_bytes = Some(mp4_bytes(301, b"mp4 "));
    let error = runtime()
        .block_on(adapter.publish(&too_long_video))
        .expect_err("overlong video rejected");
    assert!(error.to_string().contains("300 second limit"));

    assert!(
        transport.requests().is_empty(),
        "local validation must reject before any provider request"
    );
}

#[test]
fn container_errors_and_timeouts_are_reported_honestly() {
    let (provider, transport) = fixture_provider(vec![
        profile_response(),
        json_response(200, json!({ "id": "container-fail" })),
        json_response(
            200,
            json!({ "status": "ERROR", "error_message": "Video processing failed" }),
        ),
    ]);
    let adapter = ThreadsPublishAdapter::with_provider(provider, credentials());
    let mut video = request(MediaKind::Video, "threads-video-error");
    video.asset_url = Some("https://assets.invalid/clip.mp4".to_string());
    video.asset_bytes = Some(mp4_bytes(15, b"mp4 "));
    let error = runtime().block_on(adapter.publish(&video)).expect_err("container failed");
    assert!(matches!(error, PublishError::ProviderFailure(_)));
    assert!(error.to_string().contains("container processing failed"));
    assert!(error.to_string().contains("Video processing failed"));
    assert!(!error.to_string().contains(ACCESS_TOKEN));
    assert_eq!(
        transport.requests().len(),
        3,
        "failed container is never published"
    );

    let (provider, _) = fixture_provider(vec![
        profile_response(),
        json_response(200, json!({ "id": "container-slow" })),
        json_response(200, json!({ "status": "IN_PROGRESS" })),
        json_response(200, json!({ "status": "IN_PROGRESS" })),
        json_response(200, json!({ "status": "IN_PROGRESS" })),
        json_response(200, json!({ "status": "IN_PROGRESS" })),
    ]);
    let adapter = ThreadsPublishAdapter::with_provider(provider, credentials());
    let mut slow = request(MediaKind::Image, "threads-slow");
    slow.asset_url = Some("https://assets.invalid/photo.png".to_string());
    slow.asset_bytes = Some(png_bytes(1080, 1080));
    let error = runtime().block_on(adapter.publish(&slow)).expect_err("poll timeout");
    assert!(error.to_string().contains("did not finish processing"));
}

#[test]
fn provider_rejections_are_sanitized_and_target_mismatch_stops_before_network() {
    let (provider, transport) = fixture_provider(vec![json_response(
        401,
        json!({ "error": { "message": "Invalid OAuth access token" } }),
    )]);
    let adapter = ThreadsPublishAdapter::with_provider(provider, credentials());
    let error = runtime()
        .block_on(adapter.publish(&request(MediaKind::Text, "threads-401")))
        .expect_err("401 rejected");
    assert!(matches!(error, PublishError::ProviderFailure(_)));
    assert!(error.to_string().contains("credentials were rejected"));
    assert!(!error.to_string().contains(ACCESS_TOKEN));
    assert_eq!(transport.requests().len(), 1);

    let (provider, transport) = fixture_provider(vec![]);
    let adapter = ThreadsPublishAdapter::with_provider(provider, credentials());
    let mut mismatch = request(MediaKind::Text, "threads-target");
    mismatch.target_account = Some("999999".to_string());
    let error = runtime()
        .block_on(adapter.publish(&mismatch))
        .expect_err("target mismatch rejected");
    assert!(matches!(error, PublishError::InvalidRequest(_)));
    assert!(error.to_string().contains("does not match"));
    assert!(transport.requests().is_empty());
}
