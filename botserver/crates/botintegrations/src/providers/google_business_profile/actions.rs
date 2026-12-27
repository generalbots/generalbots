//! Integration action plane for Google Business Profile (#4583).
//!
//! Executes the catalog actions (accounts/locations discovery plus local post
//! list/create/delete) against the stored Vault token. Publishing surfaces use
//! the shared #4577 adapter instead; both share the same local validation and
//! client transport.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::{json, Value};
use uuid::Uuid;

use super::client::{GoogleBusinessProfileClient, GbpLocalPost, RestGbpTransport};
use super::connection::GoogleBusinessProfileCredentials;
use super::limits::{clean_id, MAX_TEXT_CHARS, MAX_URL_LEN, PROVIDER_ID};
use super::publish::{build_local_post_payload, map_client_error};
use crate::providers::rest_client;
use crate::providers::{ActionOutcome, LlmSafeAction, LlmSafeParam, ProviderAdapter};
use crate::publishing::{
    MediaKind, PublishError, PublishRequest, ProviderId,
};

pub const GOOGLE_BUSINESS_PROFILE_IMPLEMENTED_ACTIONS: &[&str] = &[
    "accounts.list",
    "locations.list",
    "local_posts.list",
    "local_posts.create",
    "local_posts.delete",
];

fn param(name: &str, required: bool) -> LlmSafeParam {
    LlmSafeParam {
        name: name.to_string(),
        kind: "string".to_string(),
        required,
    }
}

fn publish_error_to_action(error: PublishError) -> String {
    match error {
        PublishError::InvalidRequest(detail) => rest_client::invalid(detail),
        PublishError::AssetTooLarge { limit } => {
            rest_client::invalid(format!("asset exceeds the {limit} byte limit"))
        }
        PublishError::MissingAsset => {
            rest_client::invalid("required local post asset or link is missing".to_string())
        }
        PublishError::CaptionTooLong { limit } => {
            rest_client::invalid(format!("summary must be at most {limit} characters"))
        }
        PublishError::UnsupportedMedia { media_kind, .. } => rest_client::invalid(format!(
            "google_business_profile local posts do not support {media_kind:?} media"
        )),
        other => other.to_string(),
    }
}

fn client_error_to_action(error: String) -> String {
    publish_error_to_action(map_client_error(error))
}

fn target_ids(
    credentials: &GoogleBusinessProfileCredentials,
    params: &Value,
) -> Result<(String, String), String> {
    let account_raw = rest_client::optional_text(params, "account_id", 80)?
        .or_else(|| credentials.account_id.clone())
        .ok_or_else(|| {
            rest_client::invalid(
                "account_id is required or select an account in Integrations".to_string(),
            )
        })?;
    let location_raw = rest_client::optional_text(params, "location_id", 80)?
        .or_else(|| credentials.location_id.clone())
        .ok_or_else(|| {
            rest_client::invalid(
                "location_id is required or select a location in Integrations".to_string(),
            )
        })?;
    let account_id =
        clean_id(&account_raw, "accounts/", "account_id").map_err(rest_client::invalid)?;
    let location_id =
        clean_id(&location_raw, "locations/", "location_id").map_err(rest_client::invalid)?;
    Ok((account_id, location_id))
}

fn post_json(post: &GbpLocalPost) -> Value {
    json!({
        "post_id": post.post_id.clone(),
        "name": post.name.clone(),
        "state": post.state.clone(),
        "search_url": post.search_url.clone(),
    })
}

fn create_request(params: &Value) -> Result<PublishRequest, String> {
    let summary = rest_client::required_text(params, "summary", MAX_TEXT_CHARS)?;
    let cta_type = rest_client::optional_text(params, "call_to_action_type", 40)?;
    let cta_url = rest_client::optional_text(params, "call_to_action_url", MAX_URL_LEN)?;
    let photo_url = rest_client::optional_text(params, "photo_url", MAX_URL_LEN)?;
    if cta_type.is_some() && cta_url.is_none() {
        return Err(rest_client::invalid(
            "call_to_action_type requires call_to_action_url".to_string(),
        ));
    }
    let mut metadata = BTreeMap::new();
    if let Some(value) = cta_type {
        metadata.insert("call_to_action_type".to_string(), value);
    }
    if let Some(value) = cta_url.as_ref() {
        metadata.insert("call_to_action_url".to_string(), value.clone());
    }
    if let Some(value) = rest_client::optional_text(params, "language_code", 35)? {
        metadata.insert("language_code".to_string(), value);
    }
    let media_kind = if photo_url.is_some() {
        MediaKind::Image
    } else if cta_url.is_some() {
        MediaKind::Link
    } else {
        MediaKind::Text
    };
    Ok(PublishRequest {
        source_id: Uuid::nil(),
        source_kind: "integration_action".to_string(),
        destination: ProviderId::builtin(PROVIDER_ID),
        media_kind,
        asset_url: photo_url,
        asset_bytes: None,
        caption: Some(summary),
        link: cta_url,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata,
        idempotency_key: "action".to_string(),
    })
}

pub struct GoogleBusinessProfileAdapter {
    client: GoogleBusinessProfileClient,
}

impl GoogleBusinessProfileAdapter {
    pub fn new() -> Self {
        Self {
            client: GoogleBusinessProfileClient::new(Arc::new(RestGbpTransport)),
        }
    }

    pub fn with_client(client: GoogleBusinessProfileClient) -> Self {
        Self { client }
    }
}

impl Default for GoogleBusinessProfileAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl ProviderAdapter for GoogleBusinessProfileAdapter {
    fn provider(&self) -> &'static str {
        PROVIDER_ID
    }

    fn implemented_actions(&self) -> &'static [&'static str] {
        GOOGLE_BUSINESS_PROFILE_IMPLEMENTED_ACTIONS
    }

    fn safe_action_catalog(&self) -> Vec<LlmSafeAction> {
        vec![
            LlmSafeAction {
                name: "accounts.list".to_string(),
                summary: "Listed Google Business Profile accounts.".to_string(),
                params: vec![param("limit", false)],
                risk: "low".to_string(),
                requires_approval: false,
            },
            LlmSafeAction {
                name: "locations.list".to_string(),
                summary: "Listed Business Profile locations for an account.".to_string(),
                params: vec![param("account_id", true)],
                risk: "low".to_string(),
                requires_approval: false,
            },
            LlmSafeAction {
                name: "local_posts.list".to_string(),
                summary: "Listed local posts for the selected location.".to_string(),
                params: vec![param("account_id", true), param("location_id", true)],
                risk: "low".to_string(),
                requires_approval: false,
            },
            LlmSafeAction {
                name: "local_posts.create".to_string(),
                summary: "Published a text, call-to-action or photo local post.".to_string(),
                params: vec![
                    param("summary", true),
                    param("call_to_action_type", false),
                    param("call_to_action_url", false),
                    param("photo_url", false),
                    param("account_id", true),
                    param("location_id", true),
                ],
                risk: "high".to_string(),
                requires_approval: true,
            },
            LlmSafeAction {
                name: "local_posts.delete".to_string(),
                summary: "Deleted a local post from the selected location.".to_string(),
                params: vec![
                    param("post_id", true),
                    param("account_id", true),
                    param("location_id", true),
                ],
                risk: "high".to_string(),
                requires_approval: true,
            },
        ]
    }

    fn invoke<'a>(
        &'a self,
        action_key: &'a str,
        credentials: &'a Value,
        params: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Result<ActionOutcome, String>> + Send + 'a>> {
        Box::pin(async move {
            let credentials =
                GoogleBusinessProfileCredentials::from_stored(credentials, &Value::Null)
                    .map_err(|_| {
                        rest_client::invalid(
                            "credential key token is required and stored in Vault".to_string(),
                        )
                    })?;
            let action = action_key
                .strip_prefix("google_business_profile.")
                .unwrap_or(action_key);
            match action {
                "accounts.list" => {
                    let accounts = self
                        .client
                        .list_accounts(&credentials.access_token)
                        .await
                        .map_err(client_error_to_action)?;
                    let items: Vec<Value> = accounts
                        .iter()
                        .map(|account| {
                            json!({
                                "account_id": account.account_id.clone(),
                                "account_name": account.account_name.clone(),
                                "display_name": account.display_name.clone(),
                            })
                        })
                        .collect();
                    Ok(ActionOutcome {
                        summary: format!(
                            "accounts.list completed: {} account(s)",
                            items.len()
                        ),
                        data: json!({ "accounts": items }),
                        truncated: false,
                    })
                }
                "locations.list" => {
                    let account_raw = rest_client::optional_text(params, "account_id", 80)?
                        .or_else(|| credentials.account_id.clone())
                        .ok_or_else(|| {
                            rest_client::invalid(
                                "account_id is required or select an account in Integrations"
                                    .to_string(),
                            )
                        })?;
                    let account_id = clean_id(&account_raw, "accounts/", "account_id")
                        .map_err(rest_client::invalid)?;
                    let locations = self
                        .client
                        .list_locations(&credentials.access_token, &account_id)
                        .await
                        .map_err(client_error_to_action)?;
                    let items: Vec<Value> = locations
                        .iter()
                        .map(|location| {
                            json!({
                                "account_id": location.account_id.clone(),
                                "location_id": location.location_id.clone(),
                                "title": location.title.clone(),
                                "address": location.address.clone(),
                            })
                        })
                        .collect();
                    Ok(ActionOutcome {
                        summary: format!(
                            "locations.list completed: {} location(s)",
                            items.len()
                        ),
                        data: json!({ "account_id": account_id, "locations": items }),
                        truncated: false,
                    })
                }
                "local_posts.list" => {
                    let (account_id, location_id) = target_ids(&credentials, params)?;
                    let posts = self
                        .client
                        .list_local_posts(
                            &credentials.access_token,
                            &account_id,
                            &location_id,
                        )
                        .await
                        .map_err(client_error_to_action)?;
                    let items: Vec<Value> = posts.iter().map(post_json).collect();
                    Ok(ActionOutcome {
                        summary: format!("local_posts.list completed: {} post(s)", items.len()),
                        data: json!({
                            "account_id": account_id,
                            "location_id": location_id,
                            "local_posts": items,
                        }),
                        truncated: false,
                    })
                }
                "local_posts.create" => {
                    let (account_id, location_id) = target_ids(&credentials, params)?;
                    let request = create_request(params)?;
                    let payload =
                        build_local_post_payload(&request).map_err(publish_error_to_action)?;
                    let post = self
                        .client
                        .create_local_post(
                            &credentials.access_token,
                            &account_id,
                            &location_id,
                            &payload,
                        )
                        .await
                        .map_err(client_error_to_action)?;
                    Ok(ActionOutcome {
                        summary: format!("local_posts.create completed: {}", post.post_id),
                        data: json!({
                            "account_id": account_id,
                            "location_id": location_id,
                            "local_post": post_json(&post),
                        }),
                        truncated: false,
                    })
                }
                "local_posts.delete" => {
                    let (account_id, location_id) = target_ids(&credentials, params)?;
                    let post_id = rest_client::required_text(params, "post_id", 80)?;
                    let post_id = clean_id(&post_id, "localPosts/", "post_id")
                        .map_err(rest_client::invalid)?;
                    self.client
                        .delete_local_post(
                            &credentials.access_token,
                            &account_id,
                            &location_id,
                            &post_id,
                        )
                        .await
                        .map_err(client_error_to_action)?;
                    Ok(ActionOutcome {
                        summary: format!("local_posts.delete completed: {post_id}"),
                        data: json!({
                            "account_id": account_id,
                            "location_id": location_id,
                            "post_id": post_id,
                            "deleted": true,
                        }),
                        truncated: false,
                    })
                }
                _ => Err(crate::providers::ERR_ACTION_NOT_AVAILABLE.to_string()),
            }
        })
    }
}
