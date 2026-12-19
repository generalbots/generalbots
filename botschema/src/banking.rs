//! Banking tables (canonical, #4380).
//!
//! The runtime `CREATE TABLE IF NOT EXISTS` in `botbanking::storage` mirrors
//! these definitions; migrations `6.10.3-banking-billing-integrity` and
//! `6.10.8-banking-sync-imported-rows` add the sync-outcome, booking, imported
//! row and verified-reconciliation columns to existing DBs.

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
        last_imported_rows -> BigInt,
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
        #[max_length = 24]
        provenance -> Varchar,
        provider_slug -> Nullable<Text>,
        environment -> Nullable<Text>,
        connection_id -> Nullable<Uuid>,
        source_account_id -> Nullable<Text>,
        external_transaction_id -> Nullable<Text>,
        revision -> BigInt,
        source_reference -> Nullable<Text>,
        value_date -> Nullable<Date>,
        reversal_of -> Nullable<Text>,
        import_run_id -> Nullable<Text>,
        allocation_linked -> Bool,
        correction_review_required -> Bool,
    }
}

diesel::table! {
    banking_feed_accounts (id) {
        id -> Uuid,
        connection_id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        bot_id -> Uuid,
        owner_user_id -> Uuid,
        provider_slug -> Text,
        environment -> Text,
        external_account_id -> Text,
        local_account_id -> Nullable<Uuid>,
        masked_label -> Text,
        #[max_length = 8]
        currency -> Varchar,
        account_type -> Text,
        available_balance -> Nullable<Numeric>,
        booked_balance -> Nullable<Numeric>,
        balance_as_of -> Nullable<Timestamptz>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    banking_feed_checkpoints (connection_id, source_account_id) {
        connection_id -> Uuid,
        branch_id -> Uuid,
        provider_slug -> Text,
        environment -> Text,
        source_account_id -> Text,
        cursor -> Nullable<Text>,
        window_end -> Nullable<Timestamptz>,
        last_success_run -> Nullable<Text>,
        last_success_at -> Nullable<Timestamptz>,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    banking_feed_import_runs (id) {
        id -> Uuid,
        connection_id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        bot_id -> Uuid,
        owner_user_id -> Uuid,
        provider_slug -> Text,
        environment -> Text,
        run_id -> Text,
        status -> Text,
        added -> Int4,
        updated -> Int4,
        skipped -> Int4,
        failed -> Int4,
        quarantined -> Int4,
        cursor_before -> Nullable<Text>,
        cursor_after -> Nullable<Text>,
        window_start -> Nullable<Timestamptz>,
        window_end -> Nullable<Timestamptz>,
        error_reason -> Nullable<Text>,
        started_at -> Timestamptz,
        finished_at -> Nullable<Timestamptz>,
    }
}

diesel::table! {
    banking_feed_quarantine (id) {
        id -> Uuid,
        connection_id -> Uuid,
        branch_id -> Uuid,
        provider_slug -> Text,
        environment -> Text,
        source_account_id -> Text,
        import_run_id -> Text,
        reason -> Text,
        amount -> Numeric,
        #[max_length = 8]
        currency -> Varchar,
        booking_date -> Text,
        payload_digest -> Nullable<Text>,
        resolved -> Bool,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    banking_feed_transaction_history (id) {
        id -> Uuid,
        banking_transaction_id -> Uuid,
        branch_id -> Uuid,
        provider_slug -> Text,
        environment -> Text,
        source_account_id -> Text,
        external_transaction_id -> Text,
        import_run_id -> Text,
        revision -> BigInt,
        #[max_length = 30]
        status -> Varchar,
        amount -> Numeric,
        #[max_length = 8]
        currency -> Varchar,
        booking_date -> Text,
        value_date -> Nullable<Date>,
        source_reference -> Nullable<Text>,
        reversal_of -> Nullable<Text>,
        recorded_at -> Timestamptz,
    }
}

diesel::table! {
    banking_feed_events (id) {
        id -> Uuid,
        provider_slug -> Text,
        event_id -> Text,
        connection_id -> Nullable<Uuid>,
        source_account_id -> Nullable<Text>,
        signature_verified -> Bool,
        payload_digest -> Nullable<Text>,
        status -> Text,
        coalesced_count -> Int4,
        received_at -> Timestamptz,
        processed_at -> Nullable<Timestamptz>,
    }
}

diesel::table! {
    banking_feed_job_locks (connection_id, source_account_id) {
        connection_id -> Uuid,
        source_account_id -> Text,
        lease_token -> Uuid,
        locked_until -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    banking_feed_migration_audit (id) {
        id -> Uuid,
        table_name -> Text,
        rows_before -> BigInt,
        rows_after -> BigInt,
        checked_at -> Timestamptz,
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
        last_imported_rows -> BigInt,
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
    banking_consents (id) {
        id -> Uuid,
        connection_id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        bot_id -> Uuid,
        owner_user_id -> Uuid,
        provider_slug -> Text,
        environment -> Text,
        institution_id -> Nullable<Text>,
        institution_name -> Nullable<Text>,
        allowed_accounts -> Jsonb,
        granted_scopes -> Jsonb,
        expires_at -> Nullable<Timestamptz>,
        consent_revision -> BigInt,
        status -> Text,
        revoked_at -> Nullable<Timestamptz>,
        provider_revocation_pending -> Bool,
        provider_item_id -> Nullable<Text>,
        provider_connector_id -> Nullable<Text>,
        provider_consent_id -> Nullable<Text>,
        pending_approval -> Bool,
        last_verified_statement_start -> Nullable<Text>,
        last_verified_statement_end -> Nullable<Text>,
        last_verified_statement_currency -> Nullable<Text>,
        last_verified_statement_at -> Nullable<Timestamptz>,
        last_statement_outcome -> Nullable<Text>,
        last_statement_error -> Nullable<Text>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    banking_authorization_requests (id) {
        id -> Uuid,
        connection_id -> Nullable<Uuid>,
        org_id -> Uuid,
        branch_id -> Uuid,
        bot_id -> Uuid,
        owner_user_id -> Uuid,
        provider_slug -> Text,
        environment -> Text,
        institution_id -> Nullable<Text>,
        institution_name -> Nullable<Text>,
        session_id -> Text,
        requested_accounts -> Jsonb,
        requested_scopes -> Jsonb,
        available_accounts -> Jsonb,
        pkce_verifier -> Text,
        renew_only -> Bool,
        reconnect -> Bool,
        consent_expires_at -> Nullable<Timestamptz>,
        base -> Text,
        return_to -> Text,
        status -> Text,
        reason -> Nullable<Text>,
        expires_at -> Timestamptz,
        used_at -> Nullable<Timestamptz>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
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
