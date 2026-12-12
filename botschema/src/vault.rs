//! Vault credentials metadata (#3321).
//!
//! Secret values never live in these tables: `vault_path` addresses the
//! HashiCorp Vault KV object, and `secret_present` only says whether one was
//! written. Every reveal/rotate/share/delete writes `vault_item_events`.

diesel::table! {
    vault_items (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Nullable<Uuid>,
        owner_user_id -> Uuid,
        #[max_length = 200]
        name -> Varchar,
        #[max_length = 40]
        category -> Varchar,
        #[max_length = 20]
        environment -> Varchar,
        #[max_length = 200]
        username -> Nullable<Varchar>,
        #[max_length = 700]
        url -> Nullable<Varchar>,
        notes -> Nullable<Text>,
        #[max_length = 20]
        status -> Varchar,
        expires_at -> Nullable<Timestamptz>,
        last_rotated_at -> Nullable<Timestamptz>,
        credential_version -> BigInt,
        tags -> Nullable<Array<Nullable<Text>>>,
        metadata -> Jsonb,
        #[max_length = 700]
        vault_path -> Varchar,
        secret_present -> Bool,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    vault_item_shares (item_id, user_id) {
        item_id -> Uuid,
        user_id -> Uuid,
        #[max_length = 20]
        role -> Varchar,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    vault_item_events (id) {
        id -> BigInt,
        item_id -> Nullable<Uuid>,
        org_id -> Uuid,
        actor_user_id -> Nullable<Uuid>,
        actor_email -> Nullable<Text>,
        #[max_length = 40]
        action -> Varchar,
        allowed -> Bool,
        #[max_length = 120]
        reason -> Nullable<Varchar>,
        ip -> Nullable<Text>,
        metadata -> Jsonb,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    vault_stepups (token_sha256) {
        token_sha256 -> Text,
        user_id -> Uuid,
        org_id -> Uuid,
        expires_at -> Timestamptz,
        created_at -> Timestamptz,
    }
}

diesel::joinable!(vault_item_shares -> vault_items (item_id));
diesel::allow_tables_to_appear_in_same_query!(
    vault_items,
    vault_item_shares,
    vault_item_events,
    vault_stepups,
);
