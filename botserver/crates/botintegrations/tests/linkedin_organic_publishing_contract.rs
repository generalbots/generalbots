//! External contract test pinning the public LinkedIn Organic destination
//! surface (#4578) on top of the shared #4577 publishing contract.

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use botintegrations::publishing::{
    built_in_publishing_matrix, MediaKind, ProviderId, PublishAdapter, PublishRequest,
    LinkedInClient, LinkedInOrganicCredentials, LinkedInOrganicPublishAdapter, LinkedInRequest,
    LinkedInResponse, LinkedInTransport, LINKEDIN_VERSION,
};
use uuid::Uuid;

struct FakeTransport {
    requests: Mutex<Vec<LinkedInRequest>>,
    responses: Mutex<VecDeque<Result<LinkedInResponse, String>>>,
}

impl LinkedInTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        request: LinkedInRequest,
    ) -> Pin<Box<dyn Future<Output = Result<LinkedInResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            if let Ok(mut requests) = self.requests.lock() {
                requests.push(request);
            }
            let mut responses = self
                .responses
                .lock()
                .map_err(|_| "fake transport lock poisoned".to_string())?;
            responses
                .pop_front()
                .unwrap_or_else(|| Err("unexpected request".to_string()))
        })
    }
}

#[test]
fn linkedin_organic_adapter_is_public_for_destination_authors() {
    let capability = built_in_publishing_matrix()
        .capability("linkedin_organic")
        .cloned()
        .expect("linkedin_organic capability");
    assert!(capability.supports_text && capability.supports_image && capability.supports_video);
    assert_eq!(capability.max_caption_chars, 3_000);
    assert_eq!(capability.max_video_duration_secs, 900);
    assert!(capability.scopes.contains(&"w_member_social".to_string()));

    let transport = Arc::new(FakeTransport {
        requests: Mutex::new(Vec::new()),
        responses: Mutex::new(
            vec![Ok(LinkedInResponse {
                status: 201,
                headers: vec![(
                    "x-restli-id".to_string(),
                    "urn:li:share:7400000000000000001".to_string(),
                )],
                body: Vec::new(),
            })]
            .into(),
        ),
    });
    let credentials = LinkedInOrganicCredentials::from_parts(
        "synthetic-contract-token",
        None,
        Some("member-42"),
        None,
        None,
    )
    .expect("synthetic credentials");
    let adapter = LinkedInOrganicPublishAdapter::with_client(
        LinkedInClient::new(transport.clone()),
        credentials,
    );
    assert_eq!(adapter.provider(), "linkedin_organic");
    let request = PublishRequest {
        source_id: Uuid::from_u128(0x4578),
        source_kind: "campaign".to_string(),
        destination: ProviderId::parse("linkedin_organic").expect("provider id"),
        media_kind: MediaKind::Text,
        asset_url: None,
        asset_bytes: None,
        caption: Some("contract commentary".to_string()),
        link: None,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata: BTreeMap::new(),
        idempotency_key: "contract-linkedin-organic".to_string(),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let outcome = runtime
        .block_on(adapter.publish(&request))
        .expect("linkedin publish");
    assert_eq!(outcome.remote_id, "urn:li:share:7400000000000000001");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://www.linkedin.com/feed/update/urn:li:share:7400000000000000001")
    );
    let requests = transport.requests.lock().expect("requests");
    assert_eq!(requests.len(), 1);
    assert!(requests[0]
        .headers
        .iter()
        .any(|(name, value)| *name == "LinkedIn-Version" && value == LINKEDIN_VERSION));
    assert_eq!(requests[0].url, "https://api.linkedin.com/rest/posts");
}
