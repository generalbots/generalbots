//! Canonical durable device pairing schema (#4638).
//!
//! Physical order follows migrations `7.2.6-auth-device-pairings` and
//! `7.2.6-auth-device-pairings-tokens`; never reorder columns without a
//! migration and canonical repair.

diesel::table! {
    auth_device_pairings (id) {
        id -> Uuid,
        user_id -> Uuid,
        #[max_length = 16]
        purpose -> Varchar,
        #[max_length = 64]
        code_hash -> Varchar,
        #[max_length = 16]
        status -> Varchar,
        expires_at -> Timestamptz,
        #[max_length = 120]
        device_label -> Nullable<Varchar>,
        attempts -> Integer,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
        approved_at -> Nullable<Timestamptz>,
        denied_at -> Nullable<Timestamptz>,
        consumed_at -> Nullable<Timestamptz>,
        cancelled_at -> Nullable<Timestamptz>,
        #[max_length = 16]
        source -> Varchar,
        #[max_length = 120]
        device_platform -> Varchar,
        user_agent -> Text,
        #[max_length = 64]
        ip_address -> Varchar,
        approver_user_agent -> Nullable<Text>,
        #[max_length = 64]
        approver_ip -> Nullable<Varchar>,
    }
}

diesel::table! {
    auth_device_grants (id) {
        id -> Uuid,
        user_id -> Uuid,
        pairing_id -> Nullable<Uuid>,
        #[max_length = 16]
        purpose -> Varchar,
        #[max_length = 120]
        device_label -> Nullable<Varchar>,
        #[max_length = 64]
        token_hash -> Varchar,
        scopes -> Jsonb,
        created_at -> Timestamptz,
        last_seen_at -> Nullable<Timestamptz>,
        revoked_at -> Nullable<Timestamptz>,
        expires_at -> Nullable<Timestamptz>,
        #[max_length = 64]
        refresh_token_hash -> Nullable<Varchar>,
        refresh_expires_at -> Nullable<Timestamptz>,
        #[max_length = 120]
        platform -> Varchar,
        user_agent -> Text,
        #[max_length = 64]
        ip_address -> Varchar,
    }
}

diesel::allow_tables_to_appear_in_same_query!(auth_device_pairings, auth_device_grants);
