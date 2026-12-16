//! Banking tables (canonical, #4380).
//!
//! The runtime `CREATE TABLE IF NOT EXISTS` in `botbanking::storage` mirrors
//! these definitions; migration `6.10.3-banking-billing-integrity` adds the
//! sync-outcome, booking and verified-reconciliation columns to existing DBs.

diesel::table! {
    banking_accounts (id) {
        id -> Uuid,
        branch_id -> Uuid,
        bank -> Text,
        agency -> Text,
        account_number -> Text,
        account_type -> Text,
        balance -> Numeric,
        #[max_length = 8]
        currency -> Varchar,
        last_sync -> Nullable<Timestamptz>,
        #[max_length = 30]
        status -> Varchar,
        provider_id -> Nullable<Text>,
        timezone -> Text,
        last_sync_attempt_at -> Nullable<Timestamptz>,
        #[max_length = 30]
        last_sync_outcome -> Varchar,
        last_sync_error -> Nullable<Text>,
        last_verified_sync_at -> Nullable<Timestamptz>,
    }
}

diesel::table! {
    banking_transactions (id) {
        id -> Uuid,
        account_id -> Uuid,
        #[max_length = 30]
        kind -> Varchar,
        amount -> Numeric,
        #[max_length = 8]
        currency -> Varchar,
        description -> Text,
        #[max_length = 30]
        status -> Varchar,
        created_at -> Timestamptz,
        branch_id -> Uuid,
        #[max_length = 16]
        side -> Varchar,
        external_reference -> Nullable<Text>,
        counterparty -> Nullable<Text>,
        booked_at -> Timestamptz,
    }
}

diesel::table! {
    banking_platforms (id) {
        id -> Uuid,
        name -> Text,
        kind -> Text,
        #[max_length = 30]
        status -> Varchar,
        last_sync -> Nullable<Timestamptz>,
        branch_id -> Uuid,
        last_sync_attempt_at -> Nullable<Timestamptz>,
        #[max_length = 30]
        last_sync_outcome -> Varchar,
        last_sync_error -> Nullable<Text>,
        last_verified_sync_at -> Nullable<Timestamptz>,
    }
}

diesel::table! {
    banking_reconcile_results (id) {
        id -> Uuid,
        period -> Text,
        matched -> BigInt,
        unmatched -> BigInt,
        total_amount -> Numeric,
        #[max_length = 30]
        status -> Varchar,
        created_at -> Timestamptz,
        branch_id -> Uuid,
        verified -> Bool,
        synthetic -> Bool,
        #[max_length = 30]
        run_kind -> Varchar,
        account_id -> Nullable<Uuid>,
        #[max_length = 8]
        currency -> Nullable<Varchar>,
        window_start -> Nullable<Timestamptz>,
        window_end -> Nullable<Timestamptz>,
        confirmed_amount -> Numeric,
        suggested_amount -> Numeric,
        unmatched_amount -> Numeric,
        error_reason -> Nullable<Text>,
    }
}

diesel::table! {
    banking_reconcile_matches (id) {
        id -> Uuid,
        bank_id -> Uuid,
        platform_id -> Uuid,
        matched_by -> Nullable<Uuid>,
        created_at -> Timestamptz,
        branch_id -> Uuid,
        #[max_length = 8]
        currency -> Nullable<Varchar>,
        amount -> Nullable<Numeric>,
        #[max_length = 20]
        status -> Varchar,
        reason -> Nullable<Text>,
    }
}
