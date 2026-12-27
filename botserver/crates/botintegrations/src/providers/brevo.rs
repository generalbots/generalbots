//! Brevo integration adapter and cataloged LLM verbs (#4793).
//!
//! Connects with a Brevo API key stored exclusively in the Vault connection
//! envelope and executes the five cataloged transactional email verbs
//! (`messages.list`, `messages.get`, `domains.list`, `messages.send` and
//! `domains.delete`) against the official REST API. Requests are validated
//! before any network call, responses are capped, and secrets pass through
//! the shared credential-redaction layer before chat or API delivery.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::Value;

use crate::providers::{ActionOutcome, LlmSafeAction, ProviderAdapter};

pub mod actions;
pub mod client;
pub mod connection;

#[cfg(test)]
mod tests;

pub use client::{BrevoRequest, BrevoResponse, BrevoTransport, RestBrevoTransport};
pub use connection::{
    merge_rotation, normalize_request_secrets, verify_connection, verify_with_transport,
    BrevoCredentials,
};

pub const BREVO_IMPLEMENTED_ACTIONS: &[&str] = &[
    "brevo.messages.list",
    "brevo.messages.get",
    "brevo.domains.list",
    "brevo.messages.send",
    "brevo.domains.delete",
];

/// Brevo adapter backed by the official REST API.
pub struct BrevoAdapter {
    transport: Arc<dyn BrevoTransport>,
}

impl BrevoAdapter {
    pub fn new(transport: Arc<dyn BrevoTransport>) -> Self {
        Self { transport }
    }

    pub fn with_transport(transport: Arc<dyn BrevoTransport>) -> Self {
        Self::new(transport)
    }
}

impl Default for BrevoAdapter {
    fn default() -> Self {
        Self::new(Arc::new(RestBrevoTransport))
    }
}

impl ProviderAdapter for BrevoAdapter {
    fn provider(&self) -> &'static str {
        "brevo"
    }

    fn implemented_actions(&self) -> &'static [&'static str] {
        BREVO_IMPLEMENTED_ACTIONS
    }

    fn safe_action_catalog(&self) -> Vec<LlmSafeAction> {
        actions::safe_actions()
    }

    fn invoke<'a>(
        &'a self,
        action_key: &'a str,
        credentials: &'a Value,
        params: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Result<ActionOutcome, String>> + Send + 'a>> {
        Box::pin(async move {
            let action = actions::BrevoAction::parse(action_key)
                .ok_or_else(|| crate::providers::ERR_ACTION_NOT_AVAILABLE.to_string())?;
            if !params.is_object() {
                return Err(format!(
                    "{}: params must be a JSON object",
                    crate::providers::ERR_INVALID_REQUEST
                ));
            }
            let credentials = BrevoCredentials::from_envelope(credentials)
                .map_err(|_| connection::missing_credentials_error())?;
            let request = actions::build_request(action, &credentials.api_key, params)?;
            let response = self.transport.send(request).await?;
            response.require_success(action.what())?;
            Ok(actions::outcome(action, response.status, &response.body))
        })
    }
}
