use super::super::actions::BANKING_FEED_ACTIONS;
use super::super::auth::{BANKING_CONSENT, BANKING_READ_TOKEN, PLUGGY_CONSENT};
use super::super::types::{Category, Priority, ProviderSeed, Strategy};
use super::{provider, ProviderSpec};

/// Banking category providers (#4385/#4388/#4391/#4392/#4393).
///
/// Every entry advertises only read actions from `BANKING_FEED_ACTIONS`.
/// Provider-managed consent entries collect no online banking password; the
/// client-side banking UI renders the hosted-consent state honestly and keeps
/// Wise under one stable id even though it moved out of Finance.
pub(super) const PROVIDERS: &[ProviderSeed] = &[
    provider(
        "wise",
        "Wise",
        ProviderSpec {
            category: Category::Banking,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Nice,
            module: None,
            official_docs: Some("https://docs.wise.com/api-docs/api-reference"),
            auth: &BANKING_READ_TOKEN,
            actions: BANKING_FEED_ACTIONS,
        },
    ),
    provider(
        "pluggy",
        "Pluggy",
        ProviderSpec {
            category: Category::Banking,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Nice,
            module: None,
            official_docs: Some("https://docs.pluggy.ai/en/docs/open-finance/overview"),
            auth: &PLUGGY_CONSENT,
            actions: BANKING_FEED_ACTIONS,
        },
    ),
    provider(
        "plaid",
        "Plaid",
        ProviderSpec {
            category: Category::Banking,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Nice,
            module: None,
            official_docs: Some("https://plaid.com/docs/institutions/"),
            auth: &BANKING_CONSENT,
            actions: BANKING_FEED_ACTIONS,
        },
    ),
    provider(
        "truelayer",
        "TrueLayer",
        ProviderSpec {
            category: Category::Banking,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Nice,
            module: None,
            official_docs: Some("https://docs.truelayer.com/docs/data-api-basics"),
            auth: &BANKING_CONSENT,
            actions: BANKING_FEED_ACTIONS,
        },
    ),
];
