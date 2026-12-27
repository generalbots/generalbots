//! Mailjet catalog seed (#4794).
//!
//! Category Developer, module `botemail`, official docs at
//! <https://dev.mailjet.com/email/guides/>. The five cataloged verbs match
//! [`EMAIL_DELIVERY_ACTIONS`] exactly and are answered by
//! `botintegrations::providers::mailjet::MailjetAdapter`.

use super::super::actions::EMAIL_DELIVERY_ACTIONS;
use super::super::auth_mailjet::MAILJET;
use super::super::types::{Category, Priority, ProviderSeed, Strategy};
use super::{provider, ProviderSpec};

pub(super) const PROVIDERS: &[ProviderSeed] = &[provider(
    "mailjet",
    "Mailjet",
    ProviderSpec {
        category: Category::Developer,
        strategy: Strategy::Integrate,
        planned: false,
        priority: Priority::Nice,
        module: Some("botemail"),
        official_docs: Some("https://dev.mailjet.com/email/guides/"),
        auth: &MAILJET,
        actions: EMAIL_DELIVERY_ACTIONS,
    },
)];
