// Canonical definition lives in `botschema` (#1497).
pub use botschema::billing_invoices;

pub use botschema::billing_invoice_items;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::billing_payments;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::billing_quotes;

pub use botschema::billing_quote_items;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::billing_recurring;

pub use botschema::billing_subscription_quotes;
pub use botschema::billing_subscription_quote_evidence;
pub use botschema::billing_subscription_upgrade_receipts;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::billing_tax_rates;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::services;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::product_categories;

pub use botschema::price_lists;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::price_list_items;

pub use botschema::inventory_movements;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::product_variants;

pub use botschema::billing_usage_alerts;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::billing_alert_history;

// Canonical definition lives in `botschema` (#1497).
pub use botschema::billing_notification_preferences;

pub use botschema::billing_grace_periods;
// #4380 P0 integrity tables (operations, allocations, reversals) and
// #4389 credit review decisions/discrepancies.
pub use botschema::{
    billing_credit_discrepancies, billing_credit_reviews, billing_invoice_operations,
    billing_payment_allocations, billing_payment_duplicate_audit, billing_payment_operations,
    billing_payment_reversals, billing_receipt_traces,
};

// The `allow_tables_to_appear_in_same_query!` list moved to `botschema::billing`:
// both sides of every pair are foreign types here, so the orphan rule blocks it.

// Canonical definition lives in `botschema` (#1497).
pub use botschema::bots;
