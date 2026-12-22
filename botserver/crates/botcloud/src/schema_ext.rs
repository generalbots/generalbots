// Canonical definition lives in `botschema` (#1497).
pub use botschema::xrm_contacts;

// `billing_subscriptions` used to be declared here; no migration ever created
// it and no code referenced it (the live subscription table is
// `billing_recurring`, below), so the declaration was deleted (#1517).

pub use botschema::billing_recurring;

pub use botschema::billing_payments;

pub use botschema::cloud_workspaces;

pub use botschema::workspace_resources;

pub use botschema::cloud_vouchers;

pub use botschema::bot_domains;

pub use botschema::private_cloud_quote_requests;

pub use botschema::private_cloud_deployments;

pub use botschema::cloud_voucher_redemptions;

pub use botschema::billing_customers;

pub use botschema::billing_payment_methods;

pub use botschema::cloud_audit_log;

pub use botschema::{
    provider_audit_log, provider_commercial_events, provider_commercial_links, provider_offers,
    provider_review_items, provider_workspace_grants, provider_workspace_settings,
};

pub use botschema::cloud_auth_providers;
