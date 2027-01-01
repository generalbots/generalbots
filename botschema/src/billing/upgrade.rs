//! Durable Standard upgrade quotes, activation evidence and idempotency
//! receipts (#4235). Quotes are server-priced snapshots bound to one customer
//! account branch, seller branch and published offer revision.

diesel::table! {
    billing_subscription_quotes (id) {
        id -> Uuid,
        quote_revision -> Int4,
        customer_account_branch_id -> Uuid,
        customer_account_org_id -> Uuid,
        seller_branch_id -> Uuid,
        offer_id -> Uuid,
        offer_revision -> Int8,
        #[max_length = 255]
        offer_code -> Varchar,
        #[max_length = 255]
        sku -> Varchar,
        #[max_length = 64]
        entitlement_plan -> Varchar,
        #[max_length = 16]
        period -> Varchar,
        quantity -> Int8,
        #[max_length = 3]
        currency -> Varchar,
        unit_amount_minor -> Int8,
        subtotal_minor -> Int8,
        discount_minor -> Int8,
        tax_minor -> Int8,
        total_minor -> Int8,
        due_now_minor -> Int8,
        recurring_amount_minor -> Int8,
        trial_days -> Int4,
        #[max_length = 64]
        terms_version -> Varchar,
        #[max_length = 32]
        status -> Varchar,
        issued_at -> Timestamptz,
        valid_until -> Timestamptz,
        accepted_at -> Nullable<Timestamptz>,
        idempotency_key -> Nullable<Text>,
        payload -> Jsonb,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    billing_subscription_quote_evidence (id) {
        id -> Uuid,
        quote_id -> Uuid,
        branch_id -> Uuid,
        #[max_length = 32]
        kind -> Varchar,
        #[max_length = 255]
        reference -> Varchar,
        amount_minor -> Int8,
        #[max_length = 3]
        currency -> Nullable<Varchar>,
        trial_days -> Nullable<Int4>,
        recorded_at -> Timestamptz,
        payload -> Jsonb,
    }
}

diesel::table! {
    billing_subscription_upgrade_receipts (branch_id, idempotency_key) {
        branch_id -> Uuid,
        #[max_length = 255]
        idempotency_key -> Varchar,
        subscription_id -> Uuid,
        quote_id -> Nullable<Uuid>,
        #[max_length = 32]
        outcome -> Varchar,
        response -> Jsonb,
        created_at -> Timestamptz,
    }
}
