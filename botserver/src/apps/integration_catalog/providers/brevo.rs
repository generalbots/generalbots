//! Brevo transactional email provider (#4793).
//!
//! Official API documentation: <https://developers.brevo.com/reference>. The
//! five cataloged verbs match [`BREVO_ACTIONS`] and are answered by
//! `botintegrations::providers::brevo::BrevoAdapter`.

use super::super::actions::BREVO_ACTIONS;
use super::super::auth::API_KEY;
use super::super::types::{Category, Priority, ProviderSeed, Strategy};
use super::{provider, ProviderSpec};

pub(super) const PROVIDERS: &[ProviderSeed] = &[provider(
    "brevo",
    "Brevo",
    ProviderSpec {
        category: Category::Developer,
        strategy: Strategy::Integrate,
        planned: false,
        priority: Priority::Nice,
        module: Some("botemail"),
        official_docs: Some("https://developers.brevo.com/reference"),
        auth: &API_KEY,
        actions: BREVO_ACTIONS,
    },
)];
