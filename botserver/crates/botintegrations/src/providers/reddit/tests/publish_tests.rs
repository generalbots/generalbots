use std::collections::BTreeMap;
use std::error::Error;
use std::sync::Arc;

use chrono::{TimeZone, Utc};
use serde_json::json;

use super::{
    body_text, credentials, fixture, header_value, json_response, request, status_response,
    FakeTransport,
};
use super::super::client::RedditClient;
use super::super::connection::{verify_with_client, RedditCredentials};
use super::super::limits::DEFAULT_USER_AGENT;
use super::super::publish::{
    publish_reddit_detailed, publish_reddit_request, RedditPublishAdapter,
};
use crate::publishing::{
    built_in_publishing_matrix, process_due_entries, validate_request, MediaKind,
    PublishAdapter, PublishError, PublishOutbox, PublishStatus,
};

#[test]
fn subreddit_discovery_is_deterministic_and_validation_checks_access() -> Result<(), Box<dyn Error>> {
    let credentials = credentials()?;
    let transport = FakeTransport::new(vec![
        json_response(fixture("subreddit_list.json")),
        json_response(fixture("subreddit_about.json")),
        json_response(fixture("me.json")),
        json_response(fixture("subreddit_about.json")),
        json_response(fixture("me.json")),
        json_response(Ok(json!({
            "kind": "t5",
            "data": {
                "name": "t5_rust",
                "display_name": "rust",
                "title": "The Rust Programming Language",
                "user_is_banned": true
            }
        }))),
    ]);
    let client = RedditClient::new(transport.clone());
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    let listed = runtime.block_on(async {
        client.list_subscribed_subreddits(&credentials, 100).await
    })?;
    let names: Vec<&str> = listed.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(names, vec!["Alpha_Dev", "rust", "zebra"]);
    let about = runtime.block_on(async {
        client.get_subreddit_about(&credentials, "r/rust").await
    })?;
    assert_eq!(about.display_name, "rust");
    assert_eq!(about.submission_type.as_deref(), Some("any"));
    assert_eq!(about.allow_images, Some(true));
    runtime.block_on(async { verify_with_client(&client, &credentials).await })?;
    let banned_credentials = RedditCredentials::from_parts(
        "fixture-reddit-access-token",
        None,
        Some(DEFAULT_USER_AGENT),
        Some("rust"),
    )
    .map_err(|error| std::io::Error::new(std::io::ErrorKind::Other, error))?;
    let banned = runtime.block_on(async {
        verify_with_client(&client, &banned_credentials).await
    });
    assert!(banned.is_err());
    let requests = transport.requests();
    assert!(requests[0].url.contains("/subreddits/mine/subscriber?limit=100"));
    assert!(requests[1].url.contains("/r/rust/about"));
    let auth = header_value(&requests[0].headers, "authorization").unwrap_or("");
    assert_eq!(auth, "Bearer fixture-reddit-access-token");
    let ua = header_value(&requests[0].headers, "user-agent").unwrap_or("");
    assert!(ua.contains("generalbots-reddit-test"));
    Ok(())
}

#[test]
fn text_link_and_image_publish_return_receipt_fields() -> Result<(), Box<dyn Error>> {
    let credentials = credentials()?;
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;

    let text_transport = FakeTransport::new(vec![
        json_response(fixture("subreddit_about.json")),
        json_response(fixture("submit_self.json")),
    ]);
    let text_client = RedditClient::new(text_transport.clone());
    let text_request = request(MediaKind::Text, "reddit-text")?;
    let text_outcome = runtime.block_on(publish_reddit_detailed(
        &text_client,
        &credentials,
        &text_request,
    ))?;
    assert_eq!(text_outcome.remote_id, "abc123");
    assert_eq!(text_outcome.kind, "self");
    assert_eq!(
        text_outcome.permalink.as_deref(),
        Some("https://www.reddit.com/r/rust/comments/abc123/fixture_title/")
    );
    let text_requests = text_transport.requests();
    assert_eq!(text_requests.len(), 2);
    assert!(text_requests[0].url.contains("/r/rust/about"));
    assert!(text_requests[1].url.ends_with("/api/submit"));
    let text_form = body_text(&text_requests[1]);
    assert!(text_form.contains("kind=self"));
    assert!(text_form.contains("sr=rust"));
    assert!(text_form.contains("api_type=json"));

    let link_transport = FakeTransport::new(vec![
        json_response(fixture("subreddit_about.json")),
        json_response(fixture("submit_link.json")),
    ]);
    let link_client = RedditClient::new(link_transport.clone());
    let link_request = request(MediaKind::Link, "reddit-link")?;
    let link_outcome = runtime.block_on(publish_reddit_request(
        &link_client,
        &credentials,
        &link_request,
    ))?;
    assert_eq!(link_outcome.remote_id, "link123");
    assert_eq!(
        link_outcome.permalink.as_deref(),
        Some("https://www.reddit.com/r/rust/comments/link123/fixture_link/")
    );
    let link_form = body_text(&link_transport.requests()[1]);
    assert!(link_form.contains("kind=link"));
    assert!(link_form.contains("url=https%3A%2F%2Fexample.com%2Farticle"));

    let image_transport = FakeTransport::new(vec![
        json_response(fixture("subreddit_about.json")),
        json_response(fixture("asset.json")),
        status_response(200, json!({}), Vec::new()),
        json_response(fixture("submit_image.json")),
    ]);
    let image_client = RedditClient::new(image_transport.clone());
    let mut image_request = request(MediaKind::Image, "reddit-image")?;
    image_request
        .metadata
        .insert("filename".to_string(), "fixture.png".to_string());
    image_request
        .metadata
        .insert("mime_type".to_string(), "image/png".to_string());
    let image_outcome = runtime.block_on(publish_reddit_detailed(
        &image_client,
        &credentials,
        &image_request,
    ))?;
    assert_eq!(image_outcome.remote_id, "img123");
    assert_eq!(image_outcome.kind, "image");
    assert_eq!(image_outcome.url, "https://i.redd.it/fixture.png");
    let image_requests = image_transport.requests();
    assert_eq!(image_requests.len(), 4);
    assert!(image_requests[1].url.ends_with("/api/media/asset.json"));
    assert_eq!(
        image_requests[2].url,
        "https://reddit-uploaded-media.s3-accelerate.amazonaws.com"
    );
    let upload = image_requests[2].multipart_file.as_ref().ok_or("upload file")?;
    assert_eq!(upload.field, "file");
    assert_eq!(upload.filename, "fixture.png");
    assert_eq!(upload.content_type, "image/png");
    assert!(image_requests[2]
        .multipart_fields
        .iter()
        .any(|(key, value)| key == "key" && value == "u_generalbots/fixture.png"));
    let image_form = body_text(&image_requests[3]);
    assert!(image_form.contains("kind=image"));
    assert!(image_form.contains("url=https%3A%2F%2Fi.redd.it%2Ffixture.png"));
    Ok(())
}

#[test]
fn video_rules_rate_limits_and_target_mismatch_fail_explicitly() -> Result<(), Box<dyn Error>> {
    let credentials = credentials()?;
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;

    let empty_transport = FakeTransport::new(Vec::new());
    let empty_client = RedditClient::new(empty_transport.clone());
    let video_request = request(MediaKind::Video, "reddit-video")?;
    let video_error = runtime
        .block_on(publish_reddit_detailed(&empty_client, &credentials, &video_request))
        .err()
        .ok_or("video must be rejected")?;
    assert!(matches!(video_error, PublishError::UnsupportedMedia { .. }));
    assert_eq!(video_error.code(), "unsupported_media");
    assert!(empty_transport.requests().is_empty());

    let no_image_transport = FakeTransport::new(vec![json_response(fixture(
        "subreddit_about_no_images.json",
    ))]);
    let no_image_client = RedditClient::new(no_image_transport);
    let image_error = runtime
        .block_on(publish_reddit_detailed(
            &no_image_client,
            &credentials,
            &request(MediaKind::Image, "reddit-no-image")?,
        ))
        .err()
        .ok_or("no-image rule must fail")?;
    assert!(matches!(image_error, PublishError::InvalidRequest(_)));
    assert!(image_error.to_string().contains("does not allow image posts"));

    let self_only_transport = FakeTransport::new(vec![json_response(fixture(
        "subreddit_about_self_only.json",
    ))]);
    let self_only_client = RedditClient::new(self_only_transport);
    let link_error = runtime
        .block_on(publish_reddit_detailed(
            &self_only_client,
            &credentials,
            &request(MediaKind::Link, "reddit-self-only")?,
        ))
        .err()
        .ok_or("self-only rule must fail")?;
    assert!(link_error.to_string().contains("only allows text posts"));

    let rule_transport = FakeTransport::new(vec![
        json_response(fixture("subreddit_about.json")),
        json_response(fixture("submit_rule_error.json")),
    ]);
    let rule_client = RedditClient::new(rule_transport);
    let rule_error = runtime
        .block_on(publish_reddit_detailed(
            &rule_client,
            &credentials,
            &request(MediaKind::Link, "reddit-rule-error")?,
        ))
        .err()
        .ok_or("rule submit error must fail")?;
    assert!(rule_error.to_string().contains("does not allow link posts"));

    let rate_transport = FakeTransport::new(vec![
        json_response(fixture("subreddit_about.json")),
        json_response(fixture("submit_rate_error.json")),
    ]);
    let rate_client = RedditClient::new(rate_transport);
    let rate_error = runtime
        .block_on(publish_reddit_detailed(
            &rate_client,
            &credentials,
            &request(MediaKind::Text, "reddit-rate-error")?,
        ))
        .err()
        .ok_or("rate error must fail")?;
    assert!(matches!(rate_error, PublishError::ProviderFailure(_)));
    assert!(rate_error.to_string().contains("rate limited"));

    let http_rate_transport = FakeTransport::new(vec![
        json_response(fixture("subreddit_about.json")),
        status_response(
            429,
            json!({ "message": "Too Many Requests" }),
            vec![("retry-after".to_string(), "7".to_string())],
        ),
    ]);
    let http_rate_client = RedditClient::new(http_rate_transport);
    let http_rate_error = runtime
        .block_on(publish_reddit_detailed(
            &http_rate_client,
            &credentials,
            &request(MediaKind::Text, "reddit-http-rate")?,
        ))
        .err()
        .ok_or("HTTP 429 must fail")?;
    assert!(http_rate_error.to_string().contains("retry after 7 seconds"));

    let mismatch_transport = FakeTransport::new(Vec::new());
    let mismatch_client = RedditClient::new(mismatch_transport);
    let mut mismatch = request(MediaKind::Text, "reddit-mismatch")?;
    mismatch.target_channel = Some("other".to_string());
    let mismatch_error = runtime
        .block_on(publish_reddit_detailed(
            &mismatch_client,
            &credentials,
            &mismatch,
        ))
        .err()
        .ok_or("target mismatch must fail")?;
    assert!(mismatch_error.to_string().contains("does not match the selected Reddit subreddit"));
    Ok(())
}

#[test]
fn outbox_is_idempotent_and_publishes_reddit_receipts() -> Result<(), Box<dyn Error>> {
    let matrix = built_in_publishing_matrix();
    let capability = matrix.capability("reddit").ok_or("reddit capability registered")?;
    assert!(capability.supports_text && capability.supports_link && capability.supports_image);
    assert!(!capability.supports_video);
    let text = request(MediaKind::Text, "reddit-outbox")?;
    validate_request(&matrix, &text)?;
    let link = request(MediaKind::Link, "reddit-link-outbox")?;
    validate_request(&matrix, &link)?;
    let image = request(MediaKind::Image, "reddit-image-outbox")?;
    validate_request(&matrix, &image)?;
    let video = request(MediaKind::Video, "reddit-video-outbox")?;
    assert!(matches!(
        validate_request(&matrix, &video),
        Err(PublishError::UnsupportedMedia { .. })
    ));

    let now = Utc.with_ymd_and_hms(2026, 12, 27, 12, 0, 0).single().ok_or("fixed time")?;
    let mut outbox = PublishOutbox::new();
    let first = outbox.enqueue(text.clone(), now)?;
    let replay = outbox.enqueue(text.clone(), now)?;
    assert_eq!(first.receipt.id, replay.receipt.id);
    assert_eq!(outbox.entries().len(), 1);
    let mut changed = text.clone();
    changed.caption = Some("Different title".to_string());
    assert_eq!(outbox.enqueue(changed, now), Err(PublishError::IdempotencyConflict));

    let transport = FakeTransport::new(vec![
        json_response(fixture("subreddit_about.json")),
        json_response(fixture("submit_self.json")),
    ]);
    let adapter: Arc<dyn PublishAdapter> = Arc::new(RedditPublishAdapter::new(
        transport,
        credentials()?,
    ));
    let mut adapters = BTreeMap::new();
    adapters.insert("reddit".to_string(), adapter);
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    runtime.block_on(async {
        let processed = process_due_entries(&mut outbox, &adapters, now).await;
        assert_eq!(processed, vec![first.receipt.id]);
        Ok::<(), String>(())
    })?;
    let receipt = outbox.get(first.receipt.id).ok_or("receipt persisted")?.receipt.clone();
    assert_eq!(receipt.status, PublishStatus::Published);
    assert_eq!(receipt.remote_id.as_deref(), Some("abc123"));
    assert_eq!(
        receipt.permalink.as_deref(),
        Some("https://www.reddit.com/r/rust/comments/abc123/fixture_title/")
    );
    assert_eq!(receipt.attempts, 1);
    Ok(())
}

