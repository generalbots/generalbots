use super::*;

use crate::providers::linkedin_organic::client::LinkedInClient;
use crate::providers::linkedin_organic::connection::LinkedInOrganicCredentials;
use crate::providers::linkedin_organic::limits::{
    MAX_IMAGE_BYTES, MAX_TEXT_CHARS, MAX_VIDEO_DURATION_SECS,
};
use crate::providers::linkedin_organic::publish::publish_linkedin_request;
use crate::publishing::built_in_publishing_matrix;

fn member_credentials() -> LinkedInOrganicCredentials {
    LinkedInOrganicCredentials::from_parts(ACCESS_TOKEN, None, Some(MEMBER_ID), None, None)
        .expect("synthetic member credentials")
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime")
}

#[test]
fn capability_matrix_exposes_linkedin_organic_separately_from_ads() {
    let matrix = built_in_publishing_matrix();
    let capability = matrix
        .capability("linkedin_organic")
        .expect("linkedin_organic capability");
    assert_eq!(capability.display_name, "LinkedIn Organic");
    assert!(capability.supports_text && capability.supports_link);
    assert!(capability.supports_image && capability.supports_video);
    assert_eq!(capability.max_caption_chars, 3_000);
    assert_eq!(capability.max_image_bytes, 10 * 1024 * 1024);
    assert_eq!(capability.max_video_bytes, 5 * 1024 * 1024 * 1024);
    assert_eq!(capability.max_video_duration_secs, 900);
    assert_eq!(capability.auth_kind, "oauth2");
    assert!(capability.token_refresh && capability.requires_connection);
    assert!(capability.scopes.contains(&"w_member_social".to_string()));
    assert!(capability.scopes.contains(&"w_organization_social".to_string()));
    assert!(capability.account_selection.contains(&"member".to_string()));
    assert!(capability.account_selection.contains(&"page".to_string()));
    // Ads has a separate action catalog and cannot publish organic posts.
    assert!(!matrix.contains("linkedin_ads"));
    let ads = crate::providers::implemented_action_names("linkedin_ads");
    assert!(ads.contains(&"linkedin_ads.analytics.fetch"));
    assert!(ads.iter().all(|action| action.starts_with("linkedin_ads.")));
}

#[test]
fn text_post_uses_versioned_rest_posts_and_member_author() {
    let transport = FakeTransport::new(vec![created_post_response()]);
    let client = LinkedInClient::new(transport.clone());
    let mut req = request(MediaKind::Link, "linkedin-text-1");
    req.caption = Some("Fixture commentary".to_string());
    req.link = Some("https://example.invalid/article".to_string());
    let outcome = runtime()
        .block_on(publish_linkedin_request(&client, &member_credentials(), &req))
        .expect("text post published");
    assert_eq!(outcome.remote_id, "urn:li:share:7400000000000000001");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://www.linkedin.com/feed/update/urn:li:share:7400000000000000001")
    );
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url, "https://api.linkedin.com/rest/posts");
    assert_eq!(header(&requests[0], "LinkedIn-Version"), Some("202601"));
    assert_eq!(header(&requests[0], "X-Restli-Protocol-Version"), Some("2.0.0"));
    let body = request_body(&requests[0]);
    assert_eq!(body["author"], "urn:li:person:member-42");
    assert_eq!(
        body["commentary"],
        "Fixture commentary\nhttps://example.invalid/article"
    );
    assert_eq!(body["visibility"], "PUBLIC");
    assert_eq!(body["distribution"]["feedDistribution"], "MAIN_FEED");
    assert_eq!(body["lifecycleState"], "PUBLISHED");
    assert!(body.get("content").is_none());
}

#[test]
fn organization_page_post_selects_page_author_and_visibility() {
    let transport = FakeTransport::new(vec![created_post_response()]);
    let client = LinkedInClient::new(transport.clone());
    let credentials =
        LinkedInOrganicCredentials::from_parts(ACCESS_TOKEN, None, None, None, None)
            .expect("token credentials");
    let mut req = request(MediaKind::Text, "linkedin-page-1");
    req.target_page = Some("urn:li:organization:900123".to_string());
    req.metadata
        .insert("visibility".to_string(), "connections".to_string());
    runtime()
        .block_on(publish_linkedin_request(&client, &credentials, &req))
        .expect("page post published");
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    let body = request_body(&requests[0]);
    assert_eq!(body["author"], "urn:li:organization:900123");
    assert_eq!(body["visibility"], "CONNECTIONS");
}

#[test]
fn missing_author_falls_back_to_token_userinfo_member() {
    let transport = FakeTransport::new(vec![userinfo_response(), created_post_response()]);
    let client = LinkedInClient::new(transport.clone());
    let credentials =
        LinkedInOrganicCredentials::from_parts(ACCESS_TOKEN, None, None, None, None)
            .expect("token credentials");
    let req = request(MediaKind::Text, "linkedin-member-discover");
    runtime()
        .block_on(publish_linkedin_request(&client, &credentials, &req))
        .expect("member discovered and published");
    let requests = transport.requests();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].url.ends_with("/v2/userinfo"));
    let body = request_body(&requests[1]);
    assert_eq!(body["author"], "urn:li:person:member-42");
}

#[test]
fn image_post_initializes_upload_then_creates_media_post() {
    let transport = FakeTransport::new(vec![
        image_upload_response(),
        raw_response(201, Vec::new()),
        created_post_response(),
    ]);
    let client = LinkedInClient::new(transport.clone());
    let mut req = request(MediaKind::Image, "linkedin-image-1");
    req.asset_bytes = Some(png_bytes());
    req.metadata
        .insert("alt".to_string(), "Fixture image alt".to_string());
    let outcome = runtime()
        .block_on(publish_linkedin_request(&client, &member_credentials(), &req))
        .expect("image post published");
    assert_eq!(outcome.remote_id, "urn:li:share:7400000000000000001");
    let requests = transport.requests();
    assert_eq!(requests.len(), 3);
    assert_eq!(
        requests[0].url,
        "https://api.linkedin.com/rest/images?action=initializeUpload"
    );
    assert_eq!(header(&requests[0], "LinkedIn-Version"), Some("202601"));
    assert_eq!(
        request_body(&requests[0])["initializeUploadRequest"]["owner"],
        "urn:li:person:member-42"
    );
    assert_eq!(requests[1].url, "https://upload.invalid/linkedin/image-part");
    assert_eq!(header(&requests[1], "content-type"), Some("image/png"));
    assert_eq!(header(&requests[1], "authorization"), None);
    assert_eq!(requests[2].url, "https://api.linkedin.com/rest/posts");
    let body = request_body(&requests[2]);
    assert_eq!(body["content"]["media"]["id"], "urn:li:image:C4E22AQH");
    assert_eq!(body["content"]["media"]["altText"], "Fixture image alt");
}

#[test]
fn video_post_initializes_uploads_finalizes_and_references_video_urn() {
    let video = mp4_bytes();
    let transport = FakeTransport::new(vec![
        video_upload_response(video.len()),
        header_response(200, &[("etag", "\"part-1\"")], None),
        json_response(200, json!({})),
        created_post_response(),
    ]);
    let client = LinkedInClient::new(transport.clone());
    let mut req = request(MediaKind::Video, "linkedin-video-1");
    req.asset_bytes = Some(video.clone());
    req.metadata
        .insert("duration_secs".to_string(), "120".to_string());
    runtime()
        .block_on(publish_linkedin_request(&client, &member_credentials(), &req))
        .expect("video post published");
    let requests = transport.requests();
    assert_eq!(requests.len(), 4);
    assert_eq!(
        requests[0].url,
        "https://api.linkedin.com/rest/videos?action=initializeUpload"
    );
    let init = request_body(&requests[0]);
    assert_eq!(
        init["initializeUploadRequest"]["owner"],
        "urn:li:person:member-42"
    );
    assert_eq!(
        init["initializeUploadRequest"]["fileSizeBytes"],
        video.len() as u64
    );
    assert_eq!(requests[1].url, "https://upload.invalid/linkedin/video-part");
    assert_eq!(header(&requests[1], "content-type"), Some("video/mp4"));
    assert_eq!(requests[1].body.as_deref(), Some(&video[..]));
    assert_eq!(
        requests[2].url,
        "https://api.linkedin.com/rest/videos?action=finalizeUpload"
    );
    let finalize = request_body(&requests[2]);
    assert_eq!(
        finalize["finalizeUploadRequest"]["video"],
        "urn:li:video:C4E22AQV"
    );
    assert_eq!(
        finalize["finalizeUploadRequest"]["uploadToken"],
        "synthetic-upload-token"
    );
    assert_eq!(
        finalize["finalizeUploadRequest"]["uploadedPartIds"][0],
        "part-1"
    );
    let post = request_body(&requests[3]);
    assert_eq!(post["content"]["media"]["id"], "urn:li:video:C4E22AQV");
}

#[test]
fn invalid_media_and_limits_fail_before_network_calls() {
    let runtime = runtime();
    let too_long = FakeTransport::new(vec![]);
    let client = LinkedInClient::new(too_long.clone());
    let mut req = request(MediaKind::Text, "linkedin-too-long");
    req.caption = Some("x".repeat(MAX_TEXT_CHARS + 1));
    let error = runtime
        .block_on(publish_linkedin_request(&client, &member_credentials(), &req))
        .expect_err("overlong commentary rejected");
    assert!(matches!(error, crate::publishing::PublishError::InvalidRequest(_)));
    assert!(too_long.requests().is_empty());

    let bad_image = FakeTransport::new(vec![]);
    let client = LinkedInClient::new(bad_image.clone());
    let mut req = request(MediaKind::Image, "linkedin-bad-image");
    req.asset_bytes = Some(b"not-an-image".to_vec());
    let error = runtime
        .block_on(publish_linkedin_request(&client, &member_credentials(), &req))
        .expect_err("invalid image rejected");
    assert!(error.to_string().contains("PNG, JPEG or GIF"));
    assert!(bad_image.requests().is_empty());

    let big_image = FakeTransport::new(vec![]);
    let client = LinkedInClient::new(big_image.clone());
    let mut req = request(MediaKind::Image, "linkedin-big-image");
    req.asset_bytes = Some(vec![0u8; (MAX_IMAGE_BYTES + 1) as usize]);
    let error = runtime
        .block_on(publish_linkedin_request(&client, &member_credentials(), &req))
        .expect_err("oversized image rejected");
    assert_eq!(
        error,
        crate::publishing::PublishError::AssetTooLarge { limit: MAX_IMAGE_BYTES }
    );
    assert!(big_image.requests().is_empty());

    let long_video = FakeTransport::new(vec![]);
    let client = LinkedInClient::new(long_video.clone());
    let mut req = request(MediaKind::Video, "linkedin-long-video");
    req.asset_bytes = Some(mp4_bytes());
    req.metadata.insert(
        "duration_secs".to_string(),
        (MAX_VIDEO_DURATION_SECS + 1).to_string(),
    );
    let error = runtime
        .block_on(publish_linkedin_request(&client, &member_credentials(), &req))
        .expect_err("overlong video rejected");
    assert!(error.to_string().contains("duration"));
    assert!(long_video.requests().is_empty());

    let bad_visibility = FakeTransport::new(vec![]);
    let client = LinkedInClient::new(bad_visibility.clone());
    let mut req = request(MediaKind::Text, "linkedin-bad-visibility");
    req.metadata
        .insert("visibility".to_string(), "secret".to_string());
    let error = runtime
        .block_on(publish_linkedin_request(&client, &member_credentials(), &req))
        .expect_err("invalid visibility rejected");
    assert!(error.to_string().contains("visibility"));
    assert!(bad_visibility.requests().is_empty());
}
