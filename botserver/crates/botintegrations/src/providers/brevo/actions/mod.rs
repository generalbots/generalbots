//! Typed Brevo action metadata and request dispatch (#4793).
//!
//! The five cataloged verbs map to the official Brevo REST endpoints:
//! `/smtp/emails` (list/send), `/smtp/emails/{uuid}` (get) and
//! `/senders/domains` (list/delete). Validation happens before any network
//! call and outcomes are capped and redacted before returning.

use serde_json::Value;

use super::client::BrevoRequest;
use crate::providers::{LlmSafeAction, LlmSafeParam};

mod messages;
mod validate;

pub(crate) use messages::shape_outcome as outcome;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BrevoAction {
    MessagesList,
    MessagesGet,
    DomainsList,
    MessagesSend,
    DomainsDelete,
}

impl BrevoAction {
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "brevo.messages.list" | "messages.list" => Some(Self::MessagesList),
            "brevo.messages.get" | "messages.get" => Some(Self::MessagesGet),
            "brevo.domains.list" | "domains.list" => Some(Self::DomainsList),
            "brevo.messages.send" | "messages.send" => Some(Self::MessagesSend),
            "brevo.domains.delete" | "domains.delete" => Some(Self::DomainsDelete),
            _ => None,
        }
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::MessagesList => "brevo.messages.list",
            Self::MessagesGet => "brevo.messages.get",
            Self::DomainsList => "brevo.domains.list",
            Self::MessagesSend => "brevo.messages.send",
            Self::DomainsDelete => "brevo.domains.delete",
        }
    }

    pub(crate) fn summary(self) -> &'static str {
        match self {
            Self::MessagesList => "Listed Brevo transactional email messages.",
            Self::MessagesGet => "Read a Brevo transactional email message.",
            Self::DomainsList => "Listed Brevo sender domains.",
            Self::MessagesSend => "Sent a transactional email via Brevo.",
            Self::DomainsDelete => "Deleted a Brevo sender domain.",
        }
    }

    pub(crate) fn what(self) -> &'static str {
        match self {
            Self::MessagesList => "Brevo message list",
            Self::MessagesGet => "Brevo message read",
            Self::DomainsList => "Brevo domain list",
            Self::MessagesSend => "Brevo message send",
            Self::DomainsDelete => "Brevo domain delete",
        }
    }

    fn safe_action(self) -> LlmSafeAction {
        let (params, risk, requires_approval) = match self {
            Self::MessagesList => (
                vec![
                    param("limit", "integer", false),
                    param("offset", "integer", false),
                    param("email", "string", false),
                    param("message_id", "string", false),
                    param("template_id", "integer", false),
                    param("date_from", "string", false),
                    param("date_to", "string", false),
                    param("sort", "string", false),
                ],
                "low",
                false,
            ),
            Self::MessagesGet => (vec![param("resource_id", "string", true)], "low", false),
            Self::DomainsList => (Vec::new(), "low", false),
            Self::MessagesSend => (
                vec![
                    param("to", "string", true),
                    param("subject", "string", true),
                    param("body", "string", true),
                    param("sender", "string", true),
                    param("sender_name", "string", false),
                    param("html", "string", false),
                ],
                "medium",
                true,
            ),
            Self::DomainsDelete => (vec![param("domain_name", "string", true)], "high", true),
        };
        LlmSafeAction {
            name: self.key().to_string(),
            summary: self.summary().to_string(),
            params,
            risk: risk.to_string(),
            requires_approval,
        }
    }
}

fn param(name: &str, kind: &str, required: bool) -> LlmSafeParam {
    LlmSafeParam {
        name: name.to_string(),
        kind: kind.to_string(),
        required,
    }
}

pub(crate) fn safe_actions() -> Vec<LlmSafeAction> {
    [
        BrevoAction::MessagesList,
        BrevoAction::MessagesGet,
        BrevoAction::DomainsList,
        BrevoAction::MessagesSend,
        BrevoAction::DomainsDelete,
    ]
    .into_iter()
    .map(BrevoAction::safe_action)
    .collect()
}

pub(crate) fn build_request(
    action: BrevoAction,
    api_key: &str,
    params: &Value,
) -> Result<BrevoRequest, String> {
    match action {
        BrevoAction::MessagesList => messages::messages_list(api_key, params),
        BrevoAction::MessagesGet => messages::messages_get(api_key, params),
        BrevoAction::DomainsList => Ok(messages::domains_list(api_key)),
        BrevoAction::MessagesSend => messages::messages_send(api_key, params),
        BrevoAction::DomainsDelete => messages::domains_delete(api_key, params),
    }
}
