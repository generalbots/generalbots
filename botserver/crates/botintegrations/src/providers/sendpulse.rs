//! SendPulse integration adapter and cataloged LLM verbs (#4795).
//!
//! Connects with SendPulse OAuth 2.0 client credentials stored exclusively in
//! the Vault connection envelope and executes the five cataloged email verbs
//! (`messages.list`, `messages.get`, `domains.list`, `messages.send` and
//! `domains.delete`) against the official REST API. Responses are capped and
//! secrets pass through the shared credential-redaction layer before chat or
//! API delivery.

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
#[cfg(test)]
mod tests_lifecycle;

pub use client::{
    RestSendPulseTransport, SendPulseRequest, SendPulseResponse, SendPulseTransport,
};
pub use connection::{
    merge_rotation, normalize_request_secrets, verify_connection, verify_with_transport,
    SendPulseCredentials,
};

pub const SENDPULSE_IMPLEMENTED_ACTIONS: &[&str] = &[
    "sendpulse.messages.list",
    "sendpulse.messages.get",
    "sendpulse.domains.list",
    "sendpulse.messages.send",
    "sendpulse.domains.delete",
];

/// SendPulse adapter backed by the official REST API.
pub struct SendPulseAdapter {
    transport: Arc<dyn SendPulseTransport>,
}

impl SendPulseAdapter {
    pub fn new(transport: Arc<dyn SendPulseTransport>) -> Self {
        Self { transport }
    }

    pub fn with_transport(transport: Arc<dyn SendPulseTransport>) -> Self {
        Self::new(transport)
    }
}

impl Default for SendPulseAdapter {
    fn default() -> Self {
        Self::new(Arc::new(RestSendPulseTransport))
    }
}

impl ProviderAdapter for SendPulseAdapter {
    fn provider(&self) -> &'static str {
        "sendpulse"
    }

    fn implemented_actions(&self) -> &'static [&'static str] {
        SENDPULSE_IMPLEMENTED_ACTIONS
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
            let action = actions::SendPulseAction::parse(action_key)
                .ok_or_else(|| crate::providers::ERR_ACTION_NOT_AVAILABLE.to_string())?;
            if !params.is_object() {
                return Err(format!(
                    "{}: params must be a JSON object",
                    crate::providers::ERR_INVALID_REQUEST
                ));
            }
            let request = actions::build_request(action, "", params)?;
            let credentials = SendPulseCredentials::from_envelope(credentials)
                .map_err(|_| connection::missing_credentials_error())?;
            let token = client::resolve_access_token(&credentials, self.transport.as_ref()).await?;
            let request = client::authorize_request(request, &token);
            let response = self.transport.send(request).await?;
            response.require_success(action.what())?;
            Ok(actions::outcome(action, response.status, &response.body))
        })
    }
}
