//! Wise provider adapter (#4393).
//!
//! Wise keeps its stable `wise` slug and legacy action surface, while the
//! balance-statement read path is handled by a dedicated read-only adapter.
//! The statement action only ever issues a bounded GET to Wise Balance
//! Statements and normalizes the response for the common banking importer. It
//! never exposes `wise.transfers.create` through the assistant-safe catalog,
//! and server dispatch additionally refuses non-read actions for any banking
//! feed connection.

use std::future::Future;
use std::pin::Pin;

use serde_json::Value;

use crate::providers::generic::{GenericAdapter, ProviderSpec};
use crate::providers::rest_client::{self, RestRequest, ERR_RESPONSE_CAP, MAX_RESPONSE_BYTES};
use crate::providers::{
    ActionOutcome, LlmSafeAction, ProviderAdapter, ERR_ACTION_NOT_AVAILABLE,
};
use crate::wise_statements::{
    adapt_statement, classify_http_failure, plan_from_params, WiseStatementError,
    WISE_STATEMENT_ORIGIN,
};

pub const WISE_IMPLEMENTED_ACTIONS: &[&str] = &[
    "wise.accounts.list",
    "wise.balances.get",
    "wise.statements.list",
    "wise.transfers.create",
];

const MAX_LIST_ITEMS: usize = 25;

pub struct WiseAdapter {
    legacy: GenericAdapter,
}

impl WiseAdapter {
    pub const fn new(spec: &'static ProviderSpec) -> Self {
        Self {
            legacy: GenericAdapter::new(spec),
        }
    }

    fn token(credentials: &Value) -> Result<String, String> {
        credentials
            .get("token")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .ok_or_else(|| rest_client::invalid("credential key token is missing".to_string()))
    }

    fn headers(token: String) -> Vec<(&'static str, String)> {
        vec![
            ("authorization", format!("Bearer {token}")),
            ("accept", "application/json".to_string()),
            ("user-agent", "generalbots-botintegrations".to_string()),
        ]
    }

    async fn invoke_profiles(
        &self,
        credentials: &Value,
    ) -> Result<ActionOutcome, String> {
        let token = Self::token(credentials)?;
        let response = rest_client::send(RestRequest {
            method: reqwest::Method::GET,
            url: format!("{WISE_STATEMENT_ORIGIN}/v1/profiles"),
            headers: Self::headers(token),
            body: None,
            response_cap: MAX_RESPONSE_BYTES,
        })
        .await?;
        if !(200..300).contains(&response.status) {
            log::warn!("listed Wise profiles failed with status {}", response.status);
            return Err(format!(
                "provider_request_failed: listed Wise profiles returned status {}",
                response.status
            ));
        }
        let value = response.json("listed Wise profiles")?;
        let (data, truncated) = match value {
            Value::Array(items) if items.len() > MAX_LIST_ITEMS => {
                (Value::Array(items[..MAX_LIST_ITEMS].to_vec()), true)
            }
            other => (other, false),
        };
        Ok(ActionOutcome {
            summary: format!("Listed Wise profiles. (status {})", response.status),
            data,
            truncated,
        })
    }

    async fn invoke_statement(
        &self,
        credentials: &Value,
        params: &Value,
    ) -> Result<ActionOutcome, String> {
        if !params.is_object() {
            return Err(format!(
                "{ERR_ACTION_NOT_AVAILABLE}: statement parameters must be a JSON object"
            ));
        }
        let plan = plan_from_params(params).map_err(|error| error.as_code().to_string())?;
        let token = Self::token(credentials)?;
        let mut url = format!("{}{}", WISE_STATEMENT_ORIGIN, plan.path);
        let mut query = String::new();
        for (name, value) in &plan.query {
            rest_client::push_query_pair(&mut query, name, value);
        }
        if !query.is_empty() {
            url.push('?');
            url.push_str(&query);
        }
        let response = rest_client::send(RestRequest {
            method: reqwest::Method::GET,
            url,
            headers: Self::headers(token),
            body: None,
            response_cap: MAX_RESPONSE_BYTES,
        })
        .await
        .map_err(|error| {
            if error.starts_with(ERR_RESPONSE_CAP) {
                WiseStatementError::PartialResponse.as_code().to_string()
            } else {
                WiseStatementError::ProviderUnavailable
                    .as_code()
                    .to_string()
            }
        })?;
        if !(200..300).contains(&response.status) {
            let provider_code = serde_json::from_slice::<Value>(&response.body)
                .ok()
                .and_then(|body| {
                    body.get("code")
                        .or_else(|| body.get("errorCode"))
                        .or_else(|| body.get("error"))
                        .and_then(Value::as_str)
                        .map(str::to_string)
                });
            log::warn!(
                "Wise balance statement failed with status {} code {:?}",
                response.status,
                provider_code
            );
            return Err(
                classify_http_failure(response.status, provider_code.as_deref())
                    .as_code()
                    .to_string(),
            );
        }
        let value = serde_json::from_slice::<Value>(&response.body).map_err(|error| {
            log::warn!("Wise balance statement returned malformed JSON: {error}");
            WiseStatementError::InvalidResponse.as_code().to_string()
        })?;
        let page = adapt_statement(
            &plan.profile_id,
            &plan.balance_id,
            &plan.currency,
            &plan.interval_start,
            &plan.interval_end,
            &value,
        )
        .map_err(|error| error.as_code().to_string())?;
        let row_count = page.rows.len();
        let data = serde_json::to_value(&page)
            .map_err(|_| WiseStatementError::InvalidResponse.as_code().to_string())?;
        Ok(ActionOutcome {
            summary: format!(
                "Read Wise balance statement: {row_count} transaction(s) in {}. (status {})",
                page.currency, response.status
            ),
            data,
            truncated: false,
        })
    }
}

impl ProviderAdapter for WiseAdapter {
    fn provider(&self) -> &'static str {
        "wise"
    }

    fn implemented_actions(&self) -> &'static [&'static str] {
        WISE_IMPLEMENTED_ACTIONS
    }

    fn safe_action_catalog(&self) -> Vec<LlmSafeAction> {
        let mut actions = self.legacy.safe_action_catalog();
        actions.retain(|action| action.name != "wise.transfers.create");
        let provider_flag = std::env::var(
            crate::banking_capability::WISE_STATEMENT_CAPABILITY_ENV,
        )
        .ok();
        let capability = crate::banking_capability::effective_statement_capability(
            "wise",
            provider_flag.as_deref(),
            None,
        );
        if capability.is_enabled()
            && !actions
                .iter()
                .any(|action| action.name == "wise.statements.list")
        {
            actions.push(LlmSafeAction {
                name: "wise.statements.list".to_string(),
                summary: "List read-only balance statements for a selected account and period."
                    .to_string(),
                params: vec![
                    crate::providers::LlmSafeParam {
                        name: "profile_id".to_string(),
                        kind: "string".to_string(),
                        required: true,
                    },
                    crate::providers::LlmSafeParam {
                        name: "balance_id".to_string(),
                        kind: "string".to_string(),
                        required: true,
                    },
                    crate::providers::LlmSafeParam {
                        name: "currency".to_string(),
                        kind: "string".to_string(),
                        required: true,
                    },
                    crate::providers::LlmSafeParam {
                        name: "interval_start".to_string(),
                        kind: "string".to_string(),
                        required: true,
                    },
                    crate::providers::LlmSafeParam {
                        name: "interval_end".to_string(),
                        kind: "string".to_string(),
                        required: true,
                    },
                ],
                risk: "low".to_string(),
                requires_approval: false,
            });
        }
        actions
    }

    fn invoke<'a>(
        &'a self,
        action: &'a str,
        credentials: &'a Value,
        params: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Result<ActionOutcome, String>> + Send + 'a>> {
        Box::pin(async move {
            if !WISE_IMPLEMENTED_ACTIONS.contains(&action) {
                return Err(ERR_ACTION_NOT_AVAILABLE.to_string());
            }
            match action {
                "wise.statements.list" => self.invoke_statement(credentials, params).await,
                "wise.accounts.list" => {
                    let has_profile = params
                        .get("profile_id")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .map(|value| !value.is_empty())
                        .unwrap_or(false);
                    if has_profile {
                        self.legacy.invoke(action, credentials, params).await
                    } else {
                        self.invoke_profiles(credentials).await
                    }
                }
                _ => self.legacy.invoke(action, credentials, params).await,
            }
        })
    }
}
