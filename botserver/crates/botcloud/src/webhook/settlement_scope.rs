use super::super::processor_mapping::find_invoice_marker;
use botbilling::api_models::{BillingInvoice, BillingRecurring};
use botbilling::schema::billing_recurring;
use diesel::prelude::*;

/// Both success and failure deliveries must observe any invoice created by a retry.
pub(super) fn lock_subscription(
    tx: &mut PgConnection,
    recurring: &BillingRecurring,
) -> QueryResult<BillingRecurring> {
    billing_recurring::table
        .filter(billing_recurring::id.eq(recurring.id))
        .filter(billing_recurring::branch_id.eq(recurring.branch_id))
        .filter(billing_recurring::org_id.eq(recurring.org_id))
        .for_update()
        .first(tx)
}

pub(super) fn bound_to_subscription(
    invoice: &BillingInvoice,
    recurring: &BillingRecurring,
) -> bool {
    crate::api::checkout_binding::invoice_subscription_scope_failure(
        invoice.org_id,
        invoice.branch_id,
        recurring.org_id,
        recurring.branch_id,
    )
    .is_none()
        && invoice
            .notes
            .as_deref()
            .and_then(find_invoice_marker)
            .is_some_and(|marker| marker.local_subscription_id == recurring.id)
}

pub(super) fn closed_to_settlement(status: &str) -> bool {
    matches!(
        status,
        "refunded" | "partially_refunded" | "void" | "voided"
    )
}
