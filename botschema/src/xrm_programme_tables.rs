//! #3328 — XRM programmes, their dynamic field definitions and the
//! applications that answer them. Column order follows migration
//! `6.9.39-xrm-categories-intel`.

diesel::table! {
    xrm_programmes (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        #[max_length = 120]
        slug -> Varchar,
        #[max_length = 255]
        name -> Varchar,
        #[max_length = 255]
        funder -> Nullable<Varchar>,
        url -> Nullable<Text>,
        #[max_length = 60]
        lane -> Nullable<Varchar>,
        #[max_length = 60]
        form_vendor -> Nullable<Varchar>,
        criteria -> Nullable<Text>,
        #[max_length = 40]
        status -> Varchar,
        metadata -> Jsonb,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_programme_fields (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        programme_id -> Uuid,
        #[max_length = 120]
        key -> Varchar,
        #[max_length = 255]
        label -> Varchar,
        #[max_length = 40]
        field_type -> Varchar,
        required -> Bool,
        options -> Jsonb,
        sort_order -> Int4,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_applications (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        programme_id -> Uuid,
        account_id -> Nullable<Uuid>,
        contact_id -> Nullable<Uuid>,
        #[max_length = 40]
        status -> Varchar,
        answers -> Jsonb,
        deadline -> Nullable<Date>,
        submitted_at -> Nullable<Timestamptz>,
        score -> Nullable<Int4>,
        metadata -> Jsonb,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}
