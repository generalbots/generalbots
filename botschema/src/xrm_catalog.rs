//! #3328 — XRM category taxonomy and per-category pipelines.
//!
//! The catalogue rows are global (`branch_id` = nil) so every branch shares the
//! eleven canonical categories; a branch may still clone a pipeline, which is
//! written with its own `branch_id`. Column order follows the migration
//! `6.9.39-xrm-categories-intel`.

diesel::table! {
    xrm_categories (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        #[max_length = 40]
        slug -> Varchar,
        #[max_length = 120]
        label -> Varchar,
        parent_id -> Nullable<Uuid>,
        #[max_length = 20]
        color -> Nullable<Varchar>,
        #[max_length = 50]
        icon -> Nullable<Varchar>,
        sort_order -> Int4,
        #[max_length = 20]
        applies_to -> Varchar,
        field_schema -> Jsonb,
        default_pipeline_id -> Nullable<Uuid>,
        is_active -> Bool,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_pipelines (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        #[max_length = 40]
        category_slug -> Varchar,
        #[max_length = 120]
        name -> Varchar,
        #[max_length = 20]
        entity_type -> Varchar,
        is_default -> Bool,
        metadata -> Jsonb,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}
