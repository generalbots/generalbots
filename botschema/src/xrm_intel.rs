//! #3328 — XRM Intel tables (competitors, keywords, tools, sources, signals and
//! the links between intel rows and XRM records). Column order follows
//! migration `6.9.39-xrm-categories-intel`.

diesel::table! {
    xrm_competitors (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        #[max_length = 255]
        name -> Varchar,
        url -> Nullable<Text>,
        description -> Nullable<Text>,
        strengths -> Nullable<Text>,
        weaknesses -> Nullable<Text>,
        metadata -> Jsonb,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_keywords (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        #[max_length = 255]
        term -> Varchar,
        #[max_length = 60]
        intent -> Nullable<Varchar>,
        volume -> Nullable<Int4>,
        difficulty -> Nullable<Int4>,
        notes -> Nullable<Text>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_tools (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        #[max_length = 255]
        name -> Varchar,
        url -> Nullable<Text>,
        #[max_length = 120]
        category -> Nullable<Varchar>,
        notes -> Nullable<Text>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_intel_sources (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        #[max_length = 255]
        name -> Varchar,
        url -> Nullable<Text>,
        #[max_length = 60]
        kind -> Nullable<Varchar>,
        #[max_length = 60]
        cadence -> Nullable<Varchar>,
        notes -> Nullable<Text>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_signals (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        source_id -> Nullable<Uuid>,
        #[max_length = 60]
        kind -> Nullable<Varchar>,
        #[max_length = 500]
        title -> Varchar,
        summary -> Nullable<Text>,
        url -> Nullable<Text>,
        observed_at -> Nullable<Timestamptz>,
        score -> Nullable<Int4>,
        metadata -> Jsonb,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_intel_links (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        #[max_length = 40]
        from_type -> Varchar,
        from_id -> Uuid,
        #[max_length = 40]
        to_type -> Varchar,
        to_id -> Uuid,
        #[max_length = 60]
        relation -> Varchar,
        created_at -> Timestamptz,
    }
}
