//! #4380 P0 billing integrity tables (invoice operations, payment allocations,
//! payment reversals). Added by migration `6.10.3-banking-billing-integrity`.

diesel::table! {
    billing_invoice_operations (branch_id, operation_id) {
        branch_id -> Uuid,
        operation_id -> Text,
        invoice_id -> Uuid,
        request_fingerprint -> Text,
        actor -> Nullable<Text>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    billing_payment_allocations (id) {
        id -> Uuid,
        branch_id -> Uuid,
        invoice_id -> Nullable<Uuid>,
        payment_id -> Uuid,
        allocation_identity -> Text,
        #[max_length = 30]
        source_type -> Varchar,
        source_transaction_id -> Nullable<Text>,
        amount -> Numeric,
        #[max_length = 3]
        currency -> Varchar,
        #[max_length = 20]
        status -> Varchar,
        actor -> Nullable<Text>,
        reason -> Nullable<Text>,
        old_amount_paid -> Numeric,
        new_amount_paid -> Numeric,
        old_amount_due -> Numeric,
        new_amount_due -> Numeric,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    billing_payment_reversals (id) {
        id -> Uuid,
        branch_id -> Uuid,
        payment_id -> Uuid,
        allocation_id -> Nullable<Uuid>,
        invoice_id -> Nullable<Uuid>,
        operation_key -> Nullable<Text>,
        amount -> Numeric,
        #[max_length = 3]
        currency -> Varchar,
        reason -> Nullable<Text>,
        actor -> Nullable<Text>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    billing_credit_reviews (id) {
        id -> Uuid,
        branch_id -> Uuid,
        invoice_id -> Uuid,
        credit_id -> Uuid,
        #[max_length = 30]
        action -> Varchar,
        reviewer -> Text,
        reason -> Nullable<Text>,
        idempotency_key -> Text,
        request_fingerprint -> Text,
        before_due -> Numeric,
        after_due -> Numeric,
        allocation_id -> Nullable<Uuid>,
        payment_id -> Nullable<Uuid>,
        response -> Nullable<Jsonb>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    billing_credit_discrepancies (id) {
        id -> Uuid,
        branch_id -> Uuid,
        allocation_id -> Uuid,
        credit_id -> Uuid,
        invoice_id -> Nullable<Uuid>,
        reason -> Text,
        original_amount -> Numeric,
        corrected_amount -> Nullable<Numeric>,
        #[max_length = 20]
        corrected_status -> Nullable<Varchar>,
        raised_at -> Timestamptz,
        resolved -> Bool,
        resolution -> Nullable<Text>,
        resolved_by -> Nullable<Text>,
        resolved_at -> Nullable<Timestamptz>,
    }
}
