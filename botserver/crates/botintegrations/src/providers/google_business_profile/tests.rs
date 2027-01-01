//! Offline tests for the Google Business Profile connector (#4583).
//! Network calls are replaced by `FakeTransport`; no live credentials are used.

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use uuid::Uuid;

use super::client::{
    GbpHttpRequest, GbpHttpResponse, GbpTransport, GoogleBusinessProfileClient,
};
use super::connection::{
    merge_rotation, verify_with_client, GoogleBusinessProfileCredentials,
};
use super::limits::{BUSINESS_MANAGE_SCOPE, MAX_IMAGE_BYTES, PROVIDER_ID};
use super::publish::build_local_post_payload;
use crate::publishing::{
    built_in_publishing_matrix, validate_request, MediaKind, PublishError, PublishRequest,
    ProviderId,
};

pub(super) const FIXTURE: &str = include_str!("../../../tests/fixtures/google_business_profile_fixture.json");
pub(super) const TOKEN: &str = "synthetic-gbp-access-token-4583";
pub(super) const REFRESH: &str = "synthetic-gbp-refresh-token-4583";
pub(super) const ACCOUNT_ID: &str = "111222333";
pub(super) const LOCATION_ID: &str = "444555666";

pub(super) fn fixture() -> Value {
    match serde_json::from_str(FIXTURE) {
        Ok(value) => value,
        Err(error) => panic!("fixture JSON invalid: {error}"),
    }
}

pub(super) struct FakeTransport {
    requests: Mutex<Vec<GbpHttpRequest>>,
    responses: Mutex<VecDeque<Result<GbpHttpResponse, String>>>,
}

impl FakeTransport {
    pub(super) fn new(responses: Vec<Result<GbpHttpResponse, String>>) -> Arc<Self> {
        Arc::new(Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into()),
        })
    }

    pub(super) fn requests(&self) -> Vec<GbpHttpRequest> {
        match self.requests.lock() {
            Ok(requests) => requests.clone(),
            Err(_) => Vec::new(),
        }
    }

    pub(super) fn push(&self, response: Result<GbpHttpResponse, String>) {
        if let Ok(mut responses) = self.responses.lock() {
            responses.push_back(response);
        }
    }
}

impl GbpTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        request: GbpHttpRequest,
    ) -> Pin<Box<dyn Future<Output = Result<GbpHttpResponse, String>> + Send + 'a>> {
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
                .unwrap_or_else(|| Err("unexpected google business profile request".to_string()))
        })
    }
}

pub(super) fn json_response(status: u16, value: Value) -> Result<GbpHttpResponse, String> {
    Ok(GbpHttpResponse {
        status,
        body: value.to_string().into_bytes(),
    })
}

pub(super) fn credentials() -> GoogleBusinessProfileCredentials {
    match GoogleBusinessProfileCredentials::from_parts(
        TOKEN,
        Some(REFRESH),
        Some(ACCOUNT_ID),
        Some(LOCATION_ID),
    ) {
        Ok(value) => value,
        Err(error) => panic!("credentials fixture invalid: {error}"),
    }
}

pub(super) fn publish_request(kind: MediaKind, key: &str) -> PublishRequest {
    PublishRequest {
        source_id: Uuid::from_u128(0x4583),
        source_kind: "campaign".to_string(),
        destination: ProviderId::builtin(PROVIDER_ID),
        media_kind: kind,
        asset_url: if kind == MediaKind::Image {
            Some("https://assets.invalid/fixture-photo.png".to_string())
        } else {
            None
        },
        asset_bytes: None,
        caption: Some("Fixture local post summary".to_string()),
        link: None,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata: BTreeMap::new(),
        idempotency_key: key.to_string(),
    }
}

pub(super) fn client(transport: Arc<FakeTransport>) -> GoogleBusinessProfileClient {
    GoogleBusinessProfileClient::new(transport)
}

#[test]
fn capability_and_oauth_metadata_declare_business_manage_and_video_rejection() {
    let matrix = built_in_publishing_matrix();
    let capability = match matrix.capability(PROVIDER_ID) {
        Some(value) => value,
        None => panic!("google_business_profile capability missing"),
    };
    assert!(capability.supports_text);
    assert!(capability.supports_image);
    assert!(!capability.supports_video);
    assert!(capability.supports_link);
    assert_eq!(capability.max_caption_chars, 1_500);
    assert_eq!(capability.max_image_bytes, MAX_IMAGE_BYTES);
    assert_eq!(capability.max_attachments, 1);
    assert!(capability
        .scopes
        .contains(&BUSINESS_MANAGE_SCOPE.to_string()));
    assert!(capability.account_selection.contains(&"account".to_string()));
    assert!(capability.account_selection.contains(&"location".to_string()));

    let config = match crate::oauth::provider_config(PROVIDER_ID) {
        Some(value) => value,
        None => panic!("google_business_profile oauth config missing"),
    };
    assert_eq!(config.scopes, BUSINESS_MANAGE_SCOPE);
    let url = crate::oauth::build_authorize_url(
        &config,
        "client-id",
        "https://bot.example/api/integrations/oauth/google_business_profile/callback",
        "state",
        "sig",
        PROVIDER_ID,
        "challenge",
    );
    assert!(url.contains("accounts.google.com/o/oauth2/v2/auth"));
    assert!(url.contains("business.manage"));
    assert!(url.contains("access_type=offline"));
    assert!(url.contains("prompt=consent"));
    assert!(!url.contains("gmail"));
    assert!(!url.contains("drive"));
}

#[test]
fn video_media_is_rejected_explicitly_by_capability_and_adapter() {
    let matrix = built_in_publishing_matrix();
    let mut request = publish_request(MediaKind::Video, "video-4583");
    request.asset_url = Some("https://assets.invalid/fixture.mp4".to_string());
    let error = validate_request(&matrix, &request).expect_err("video must be rejected");
    assert!(matches!(error, PublishError::UnsupportedMedia { .. }));
    assert_eq!(error.code(), "unsupported_media");
    assert!(error.to_string().contains("Video"));

    let error = build_local_post_payload(&request).expect_err("adapter rejects video too");
    assert!(matches!(error, PublishError::UnsupportedMedia { .. }));
}

#[test]
fn connection_normalization_keeps_tokens_in_vault_and_selectors_in_configuration() {
    let parsed = crate::request::split_request(&json!({
        "provider_slug": PROVIDER_ID,
        "display_name": "Google Business Profile fixture",
        "auth_kind": "oauth2",
        "access_token": TOKEN,
        "refresh_token": REFRESH,
        "account_id": "accounts/111222333",
        "location_id": "locations/444555666"
    }))
    .expect("valid connection");
    assert_eq!(
        parsed.secrets,
        json!({ "token": TOKEN, "refresh_token": REFRESH })
    );
    assert!(parsed.configuration.get("token").is_none());
    assert!(parsed.configuration.get("access_token").is_none());
    assert_eq!(parsed.configuration["account_id"], json!(ACCOUNT_ID));
    assert_eq!(parsed.configuration["location_id"], json!(LOCATION_ID));

    let leaked = GoogleBusinessProfileCredentials::from_stored(
        &json!({}),
        &json!({ "access_token": TOKEN }),
    )
    .err().expect("configuration cannot carry a token");
    assert!(leaked.contains("Vault"));

    let stored = GoogleBusinessProfileCredentials::from_stored(
        &json!({ "token": TOKEN, "refresh_token": REFRESH }),
        &json!({ "account_id": ACCOUNT_ID, "location_id": LOCATION_ID }),
    )
    .expect("stored credentials");
    assert_eq!(stored.access_token, TOKEN);
    assert_eq!(stored.account_id.as_deref(), Some(ACCOUNT_ID));
    assert_eq!(stored.location_id.as_deref(), Some(LOCATION_ID));

    let mut rotated = json!({ "token": "rotated-token-4583" });
    merge_rotation(PROVIDER_ID, &mut rotated, &json!({ "refresh_token": REFRESH }))
        .expect("rotation preserves refresh token");
    assert_eq!(rotated["token"], json!("rotated-token-4583"));
    assert_eq!(rotated["refresh_token"], json!(REFRESH));
}

#[test]
fn account_and_location_discovery_validate_tenant_selected_location() {
    let data = fixture();
    let transport = FakeTransport::new(vec![
        json_response(200, json!({ "accounts": [data["account"]] })),
        json_response(200, json!({ "locations": [data["location"]] })),
    ]);
    let matching_client = client(transport.clone());
    let credentials = credentials();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    runtime.block_on(async {
        verify_with_client(&matching_client, &credentials)
            .await
            .expect("matching account/location verifies");
    });
    let requests = transport.requests();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].url.contains("/v1/accounts"));
    assert!(requests[1].url.contains(&format!("/v1/accounts/{ACCOUNT_ID}/locations")));
    let authorization = requests[0]
        .headers
        .iter()
        .find(|(key, _)| *key == "authorization")
        .map(|(_, value)| value.as_str());
    let expected_authorization = format!("Bearer {TOKEN}");
    assert_eq!(authorization, Some(expected_authorization.as_str()));

    let mismatch = FakeTransport::new(vec![
        json_response(200, json!({ "accounts": [data["account"]] })),
        json_response(200, json!({ "locations": [data["location"]] })),
    ]);
    let mismatch_client = client(mismatch);
    let wrong_location = match GoogleBusinessProfileCredentials::from_parts(
        TOKEN,
        None,
        Some(ACCOUNT_ID),
        Some("999999999"),
    ) {
        Ok(value) => value,
        Err(error) => panic!("fixture credentials invalid: {error}"),
    };
    let error = runtime
        .block_on(verify_with_client(&mismatch_client, &wrong_location))
        .expect_err("location must belong to the selected account");
    assert!(error.to_string().contains("does not belong"));
}

mod publish_tests;
