//! Pluggy Open Finance REST client (#4388).
//!
//! Credentials are the provider application client id/secret loaded from the
//! connection vault. They are exchanged for a short-lived API key through the
//! official `POST /auth` endpoint and are never logged or echoed. Only the
//! read endpoints required by the pilot are exposed here: institutions,
//! items, accounts, balances and cursor-based transactions.

use serde_json::{json, Value};

use crate::providers::rest_client::{self, RestRequest, MAX_RESPONSE_BYTES};

const USER_AGENT: &str = "generalbots-botintegrations";
const MAX_CREDENTIAL_LEN: usize = 512;

#[derive(Debug, Clone)]
pub(crate) struct PluggyCreds {
    client_id: String,
    client_secret: String,
}

impl PluggyCreds {
    pub(crate) fn parse(credentials: &Value) -> Result<Self, String> {
        let object = match credentials {
            Value::Object(map) => map,
            _ => {
                return Err(rest_client::invalid(
                    "stored credential envelope must be an object".to_string(),
                ))
            }
        };
        let read = |key: &str| -> Result<String, String> {
            let value = object
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .ok_or_else(|| {
                    rest_client::invalid(format!("credential key {key} is missing or empty"))
                })?;
            if value.len() > MAX_CREDENTIAL_LEN {
                return Err(rest_client::invalid(format!(
                    "credential key {key} must be at most {MAX_CREDENTIAL_LEN} characters"
                )));
            }
            Ok(value.to_string())
        };
        Ok(Self {
            client_id: read("client_id")?,
            client_secret: read("client_secret")?,
        })
    }
}

pub(crate) struct PluggyClient {
    creds: PluggyCreds,
}

impl PluggyClient {
    pub(crate) fn new(creds: PluggyCreds) -> Self {
        Self { creds }
    }

    fn classify_status(status: u16, what: &str) -> String {
        log::warn!("Pluggy {what} failed with status {status}");
        match status {
            401 | 403 => "pluggy_unauthorized".to_string(),
            404 => "pluggy_not_found".to_string(),
            429 => "pluggy_rate_limited".to_string(),
            _ if status >= 500 => "pluggy_unavailable".to_string(),
            _ => "pluggy_request_failed".to_string(),
        }
    }

    async fn post_json(&self, url: &str, body: Value, what: &str) -> Result<Value, String> {
        let headers = vec![
            ("content-type", "application/json".to_string()),
            ("accept", "application/json".to_string()),
            ("user-agent", USER_AGENT.to_string()),
        ];
        let payload = serde_json::to_vec(&body)
            .map_err(|_| rest_client::invalid("Pluggy request body encode failed".to_string()))?;
        let response = rest_client::send(RestRequest {
            method: reqwest::Method::POST,
            url: url.to_string(),
            headers,
            body: Some(payload),
            response_cap: MAX_RESPONSE_BYTES,
        })
        .await?;
        if !(200..300).contains(&response.status) {
            return Err(Self::classify_status(response.status, what));
        }
        response.json(what)
    }

    async fn api_key(&self) -> Result<String, String> {
        let body = json!({
            "clientId": self.creds.client_id,
            "clientSecret": self.creds.client_secret,
        });
        let response = self
            .post_json(
                &format!("{}/auth", crate::banking_pluggy::PLUGGY_API_ORIGIN),
                body,
                "auth",
            )
            .await?;
        response
            .get("apiKey")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .ok_or_else(|| "pluggy_invalid_auth_response".to_string())
    }

    async fn get_json(&self, path_and_query: &str, what: &str) -> Result<Value, String> {
        let api_key = self.api_key().await?;
        let headers = vec![
            ("x-api-key", api_key),
            ("accept", "application/json".to_string()),
            ("user-agent", USER_AGENT.to_string()),
        ];
        let response = rest_client::send(RestRequest {
            method: reqwest::Method::GET,
            url: format!(
                "{}{}",
                crate::banking_pluggy::PLUGGY_API_ORIGIN,
                path_and_query
            ),
            headers,
            body: None,
            response_cap: MAX_RESPONSE_BYTES,
        })
        .await?;
        if !(200..300).contains(&response.status) {
            return Err(Self::classify_status(response.status, what));
        }
        response.json(what)
    }

    pub(crate) async fn list_institutions(&self) -> Result<Value, String> {
        self.get_json("/institutions?country=BR", "institutions list")
            .await
    }

    pub(crate) async fn get_item(&self, item_id: &str) -> Result<Value, String> {
        let path = format!("/items/{}", urlencoding::encode(item_id.trim()));
        self.get_json(&path, "item status").await
    }

    pub(crate) async fn list_accounts(&self, item_id: Option<&str>) -> Result<Value, String> {
        let mut query = String::new();
        if let Some(item_id) = item_id.map(str::trim).filter(|value| !value.is_empty()) {
            rest_client::push_query_pair(&mut query, "itemId", item_id);
        }
        let path = if query.is_empty() {
            "/accounts".to_string()
        } else {
            format!("/accounts?{query}")
        };
        self.get_json(&path, "accounts list").await
    }

    pub(crate) async fn get_balance(&self, account_id: &str) -> Result<Value, String> {
        let path = format!(
            "/accounts/{}/balance",
            urlencoding::encode(account_id.trim())
        );
        self.get_json(&path, "account balance").await
    }

    pub(crate) async fn list_transactions(
        &self,
        account_id: &str,
        cursor: Option<&str>,
        page_size: usize,
    ) -> Result<Value, String> {
        let mut query = String::new();
        rest_client::push_query_pair(&mut query, "pageSize", &page_size.clamp(1, 500).to_string());
        if let Some(cursor) = cursor.map(str::trim).filter(|value| !value.is_empty()) {
            rest_client::push_query_pair(&mut query, "cursor", cursor);
        }
        let path = format!(
            "/accounts/{}/transactions?{query}",
            urlencoding::encode(account_id.trim())
        );
        self.get_json(&path, "transactions list").await
    }
}
