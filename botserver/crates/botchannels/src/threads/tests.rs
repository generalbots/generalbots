//! Offline transport tests for the Threads client (#4579).

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::{ThreadsClient, ThreadsPublishInput, ThreadsRequest, ThreadsResponse, ThreadsTransport};

struct FakeTransport {
    calls: Mutex<usize>,
    requests: Mutex<Vec<ThreadsRequest>>,
    responses: Mutex<VecDeque<Result<ThreadsResponse, String>>>,
}

impl ThreadsTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        request: ThreadsRequest,
    ) -> Pin<Box<dyn Future<Output = Result<ThreadsResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            if let Ok(mut calls) = self.calls.lock() {
                *calls += 1;
            }
            if let Ok(mut requests) = self.requests.lock() {
                requests.push(request);
            }
            let mut responses = self
                .responses
                .lock()
                .map_err(|_| "fake transport lock poisoned".to_string())?;
            responses
                .pop_front()
                .unwrap_or_else(|| Err("unexpected Threads request".to_string()))
        })
    }
}

fn json_response(status: u16, value: Value) -> Result<ThreadsResponse, String> {
    Ok(ThreadsResponse {
        status,
        body: value.to_string().into_bytes(),
    })
}

#[test]
fn publish_flow_polls_async_media_then_publishes() {
    let transport = Arc::new(FakeTransport {
        calls: Mutex::new(0),
        requests: Mutex::new(Vec::new()),
        responses: Mutex::new(VecDeque::from([
            json_response(200, serde_json::json!({ "id": "container-1" })),
            json_response(
                200,
                serde_json::json!({ "id": "container-1", "status": "IN_PROGRESS" }),
            ),
            json_response(
                200,
                serde_json::json!({ "id": "container-1", "status": "FINISHED" }),
            ),
            json_response(200, serde_json::json!({ "id": "post-1" })),
        ])),
    });
    let client = ThreadsClient::new(transport.clone()).with_poll_policy(3, 0);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime");
    let post = runtime
        .block_on(client.publish_flow(ThreadsPublishInput {
            access_token: "synthetic-token",
            user_id: "123456",
            username: "alice",
            media_type: "IMAGE",
            text: Some("hello"),
            image_url: Some("https://assets.invalid/image.png"),
            video_url: None,
            alt_text: Some("alt text"),
        }))
        .expect("publish flow");
    assert_eq!(post.post_id, "post-1");
    assert_eq!(post.permalink, "https://www.threads.net/@alice/post/post-1");
    let requests = transport.requests.lock().expect("requests");
    assert_eq!(requests.len(), 4);
    assert!(requests[0].url.ends_with("/123456/threads"));
    assert!(requests[0]
        .form
        .iter()
        .any(|(key, value)| key == "image_url" && value == "https://assets.invalid/image.png"));
    assert!(requests[1].url.ends_with("/container-1"));
    assert!(requests[1].query.iter().any(|(key, _)| key == "fields"));
    assert!(requests[3].url.ends_with("/123456/threads_publish"));
    assert!(!requests[0].url.contains("synthetic-token"));
}

#[test]
fn failed_container_status_is_explicit_and_redacts_provider_text() {
    let transport = Arc::new(FakeTransport {
        calls: Mutex::new(0),
        requests: Mutex::new(Vec::new()),
        responses: Mutex::new(VecDeque::from([
            json_response(200, serde_json::json!({ "id": "container-1" })),
            json_response(
                200,
                serde_json::json!({
                    "id": "container-1",
                    "status": "ERROR",
                    "error_message": "synthetic-token was echoed"
                }),
            ),
        ])),
    });
    let client = ThreadsClient::new(transport).with_poll_policy(2, 0);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime");
    let error = runtime
        .block_on(client.publish_flow(ThreadsPublishInput {
            access_token: "synthetic-token",
            user_id: "123456",
            username: "alice",
            media_type: "VIDEO",
            text: None,
            image_url: None,
            video_url: Some("https://assets.invalid/reel.mp4"),
            alt_text: None,
        }))
        .expect_err("container error");
    assert!(error.starts_with("container_error:"));
    assert!(!error.contains("synthetic-token"));
}

#[test]
fn refresh_uses_documented_graph_endpoint() {
    let transport = Arc::new(FakeTransport {
        calls: Mutex::new(0),
        requests: Mutex::new(Vec::new()),
        responses: Mutex::new(VecDeque::from([json_response(
            200,
            serde_json::json!({ "access_token": "fresh-token", "expires_in": 5184000 }),
        )])),
    });
    let client = ThreadsClient::new(transport.clone());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime");
    let refreshed = runtime
        .block_on(client.refresh_access_token("old-token"))
        .expect("refresh");
    assert_eq!(refreshed, ("fresh-token".to_string(), Some(5_184_000)));
    let requests = transport.requests.lock().expect("requests");
    assert_eq!(
        requests[0].url,
        "https://graph.threads.net/refresh_access_token"
    );
    assert!(requests[0]
        .query
        .iter()
        .any(|(key, value)| key == "grant_type" && value == "th_refresh_token"));
}
