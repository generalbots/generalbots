//! #3330 / #3331 — XRM form introspection, learned form tricks, fill runs,
//! the task queue, discovered programme forms, profile facts and versioned
//! prompts. Column order follows migration `6.9.40-xrm-form-tricks`; this is
//! the single `table!` source (AGENTS.md, Diesel schema ownership).

diesel::table! {
    xrm_form_tricks (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        #[max_length = 60]
        vendor -> Varchar,
        url_pattern -> Text,
        #[max_length = 64]
        page_fingerprint -> Varchar,
        field_selector -> Text,
        field_label -> Nullable<Text>,
        #[max_length = 120]
        canonical_key -> Nullable<Varchar>,
        #[max_length = 20]
        action -> Varchar,
        value_template -> Nullable<Text>,
        confidence -> Numeric,
        successes -> Int4,
        failures -> Int4,
        last_used_at -> Nullable<Timestamptz>,
        #[max_length = 20]
        source -> Varchar,
        notes -> Nullable<Text>,
        metadata -> Jsonb,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_form_fill_runs (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        task_id -> Nullable<Uuid>,
        programme_form_id -> Nullable<Uuid>,
        browser_session_id -> Nullable<Text>,
        url -> Text,
        #[max_length = 20]
        status -> Varchar,
        handoff_reason -> Nullable<Text>,
        field_map -> Jsonb,
        missing_facts -> Jsonb,
        evidence -> Jsonb,
        screenshot -> Nullable<Bytea>,
        screenshot_url -> Nullable<Text>,
        created_at -> Timestamptz,
    }
}

// #3344 — one confirmed hunt apply. Stores the reviewed proposal and the
// evidence behind the write (see migration `6.9.47-xrm-harvest-runs`).
diesel::table! {
    xrm_harvest_runs (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        url -> Text,
        #[max_length = 20]
        status -> Varchar,
        #[max_length = 60]
        lane -> Nullable<Varchar>,
        #[max_length = 64]
        fingerprint -> Varchar,
        proposal -> Jsonb,
        evidence -> Jsonb,
        programme_form_id -> Nullable<Uuid>,
        contact_id -> Nullable<Uuid>,
        task_id -> Nullable<Uuid>,
        actor -> Nullable<Text>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_tasks (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        task_key -> Text,
        #[max_length = 20]
        task_type -> Varchar,
        title -> Text,
        #[max_length = 60]
        lane -> Nullable<Varchar>,
        priority -> Int4,
        #[max_length = 20]
        status -> Varchar,
        owner_id -> Nullable<Uuid>,
        blocker -> Nullable<Text>,
        reason -> Nullable<Text>,
        payload -> Jsonb,
        evidence -> Jsonb,
        form_id -> Nullable<Uuid>,
        browser_session_id -> Nullable<Text>,
        due_at -> Nullable<Timestamptz>,
        scheduled_for -> Nullable<Timestamptz>,
        last_run_at -> Nullable<Timestamptz>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_programme_forms (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        name -> Text,
        funder -> Nullable<Text>,
        url -> Text,
        #[max_length = 60]
        lane -> Nullable<Varchar>,
        #[max_length = 60]
        form_vendor -> Nullable<Varchar>,
        criteria -> Jsonb,
        #[max_length = 40]
        status -> Varchar,
        contact_id -> Nullable<Uuid>,
        discovered_at -> Timestamptz,
        metadata -> Jsonb,
    }
}

diesel::table! {
    xrm_profile_fields (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        #[max_length = 120]
        canonical_key -> Varchar,
        label -> Nullable<Text>,
        value -> Nullable<Text>,
        sensitive -> Bool,
        #[max_length = 40]
        source -> Nullable<Varchar>,
        metadata -> Jsonb,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_profile_form_data (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        #[max_length = 60]
        vendor -> Varchar,
        field_selector -> Text,
        #[max_length = 120]
        canonical_key -> Nullable<Varchar>,
        value_template -> Nullable<Text>,
        metadata -> Jsonb,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_prompts (id) {
        id -> Uuid,
        #[max_length = 80]
        slug -> Varchar,
        version -> Int4,
        body -> Text,
        is_active -> Bool,
        metadata -> Jsonb,
        created_at -> Timestamptz,
    }
}
