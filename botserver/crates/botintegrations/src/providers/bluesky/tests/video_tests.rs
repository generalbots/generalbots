use super::*;

#[test]
fn video_publish_polls_processing_status_until_blob_ready() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![
        session_response(),
        json_response(json!({"token": "svc-upload"})),
        json_response(json!({"jobStatus": {
            "jobId": "job-1", "did": "did:plc:test", "state": "JOB_STATE_CREATED"
        }})),
        json_response(json!({"token": "svc-status-1"})),
        json_response(json!({"jobStatus": {
            "jobId": "job-1", "did": "did:plc:test", "state": "JOB_STATE_ENCODING", "progress": 50
        }})),
        json_response(json!({"token": "svc-status-2"})),
        json_response(json!({"jobStatus": {
            "jobId": "job-1", "did": "did:plc:test", "state": "JOB_STATE_COMPLETED",
            "blob": {"$type": "blob", "ref": {"$link": "bafyvideo"}, "mimeType": "video/mp4"}
        }})),
        created_response(),
    ]);
    let client = BlueskyClient::new(transport.clone()).with_poll_policy(5, 0);
    let adapter = BlueskyPublishAdapter::with_client(client, credentials());
    let mut ok = request(MediaKind::Video, "video-ok");
    ok.asset_bytes = Some(mp4_bytes(30));
    ok.metadata.insert("alt".to_string(), "clip".to_string());
    let outcome = runtime.block_on(adapter.publish(&ok)).expect("video published");
    assert_eq!(outcome.remote_id, "at://did:plc:test/app.bsky.feed.post/rkey1");
    assert!(outcome.permalink.is_some());
    let requests = transport.requests();
    assert_eq!(requests.len(), 8);
    let polls = requests
        .iter()
        .filter(|item| item.url.contains("/xrpc/app.bsky.video.getJobStatus"))
        .count();
    assert_eq!(polls, 2, "video processing must be polled, not reported instantly");
    let upload = requests
        .iter()
        .find(|item| item.url.contains("/xrpc/app.bsky.video.uploadVideo"))
        .expect("upload request");
    assert!(upload.url.contains("did=did%3Aplc%3Atest"));
    assert!(upload.url.contains("name=video.mp4"));
    let record = parse_body(requests.last().expect("createRecord request"));
    assert_eq!(record["record"]["embed"]["$type"], "app.bsky.embed.video");
    assert_eq!(record["record"]["embed"]["video"]["ref"]["$link"], "bafyvideo");
    assert_eq!(record["record"]["embed"]["alt"], "clip");
}

#[test]
fn video_pending_and_failed_jobs_return_explicit_errors() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let pending = FakeTransport::new(vec![
        session_response(),
        json_response(json!({"token": "svc-upload"})),
        json_response(json!({"jobStatus": {
            "jobId": "job-p", "did": "did:plc:test", "state": "JOB_STATE_CREATED"
        }})),
        json_response(json!({"token": "svc-status"})),
        json_response(json!({"jobStatus": {
            "jobId": "job-p", "did": "did:plc:test", "state": "JOB_STATE_ENCODING"
        }})),
    ]);
    let client = BlueskyClient::new(pending).with_poll_policy(1, 0);
    let adapter = BlueskyPublishAdapter::with_client(client, credentials());
    let mut ok = request(MediaKind::Video, "video-pending");
    ok.asset_bytes = Some(mp4_bytes(30));
    let error = runtime.block_on(adapter.publish(&ok)).expect_err("pending job");
    assert!(matches!(error, PublishError::ProviderFailure(_)));
    assert!(error.to_string().contains("pending"));
    assert!(!error.to_string().contains("app-password-123"));

    let failed = FakeTransport::new(vec![
        session_response(),
        json_response(json!({"token": "svc-upload"})),
        json_response(json!({"jobStatus": {
            "jobId": "job-f", "did": "did:plc:test", "state": "JOB_STATE_CREATED"
        }})),
        json_response(json!({"token": "svc-status"})),
        json_response(json!({"jobStatus": {
            "jobId": "job-f", "did": "did:plc:test", "state": "JOB_STATE_FAILED", "error": "bad codec"
        }})),
    ]);
    let client = BlueskyClient::new(failed).with_poll_policy(1, 0);
    let adapter = BlueskyPublishAdapter::with_client(client, credentials());
    let mut bad = request(MediaKind::Video, "video-failed");
    bad.asset_bytes = Some(mp4_bytes(30));
    let error = runtime.block_on(adapter.publish(&bad)).expect_err("failed job");
    assert!(error.to_string().contains("video_processing_failed: bad codec"));

    let no_network = FakeTransport::new(vec![]);
    let adapter = BlueskyPublishAdapter::new(no_network.clone(), credentials());
    let mut too_long = request(MediaKind::Video, "video-long");
    too_long.asset_bytes = Some(mp4_bytes(181));
    let error = runtime.block_on(adapter.publish(&too_long)).expect_err("duration rejected");
    assert!(error.to_string().contains("180 second"));
    assert!(no_network.requests().is_empty());
    let mut not_mp4 = request(MediaKind::Video, "video-not-mp4");
    not_mp4.asset_bytes = Some(b"not an mp4 file".to_vec());
    assert!(runtime.block_on(adapter.publish(&not_mp4)).is_err());
    assert!(no_network.requests().is_empty());
    assert!(validate_video_size(MAX_VIDEO_BYTES + 1).is_err());
    assert!(validate_image_size(MAX_IMAGE_BYTES + 1).is_err());
}
