//! #3328 — the company business plan, versioned per org + language and shown
//! inside the Goals app. Split out of `goals.rs` (450-line budget); column
//! order follows migration `6.9.39-xrm-categories-intel`.

diesel::table! {
    business_plans (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        legacy_id -> Nullable<Text>,
        version -> Int4,
        #[max_length = 10]
        language -> Varchar,
        #[max_length = 255]
        title -> Varchar,
        body -> Text,
        is_current -> Bool,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}
