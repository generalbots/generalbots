//! #3328 — XRM content entities: ideas, content, comments, links, tags and the
//! append-only event feed. Column order follows migration
//! `6.9.39-xrm-categories-intel`.

diesel::table! {
    xrm_ideas (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        legacy_id -> Nullable<Text>,
        owner_id -> Nullable<Uuid>,
        #[max_length = 500]
        title -> Varchar,
        body -> Nullable<Text>,
        #[max_length = 40]
        stage -> Varchar,
        score -> Int4,
        account_id -> Nullable<Uuid>,
        contact_id -> Nullable<Uuid>,
        #[max_length = 100]
        source -> Nullable<Varchar>,
        #[max_length = 40]
        status -> Varchar,
        tags -> Nullable<Array<Nullable<Text>>>,
        metadata -> Jsonb,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_content (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        legacy_id -> Nullable<Text>,
        owner_id -> Nullable<Uuid>,
        #[max_length = 500]
        title -> Varchar,
        #[max_length = 20]
        kind -> Varchar,
        body -> Nullable<Text>,
        url -> Nullable<Text>,
        published_at -> Nullable<Timestamptz>,
        account_id -> Nullable<Uuid>,
        #[max_length = 40]
        status -> Varchar,
        tags -> Nullable<Array<Nullable<Text>>>,
        metadata -> Jsonb,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_comments (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        legacy_id -> Nullable<Text>,
        #[max_length = 40]
        target_type -> Varchar,
        target_id -> Uuid,
        author_id -> Nullable<Uuid>,
        body -> Text,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_links (id) {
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

diesel::table! {
    xrm_tags (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        #[max_length = 80]
        slug -> Varchar,
        #[max_length = 120]
        label -> Varchar,
        #[max_length = 20]
        color -> Nullable<Varchar>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_tag_links (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        tag_id -> Uuid,
        #[max_length = 40]
        target_type -> Varchar,
        target_id -> Uuid,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    xrm_events (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        legacy_id -> Nullable<Text>,
        #[max_length = 40]
        target_type -> Varchar,
        target_id -> Uuid,
        #[max_length = 60]
        kind -> Varchar,
        body -> Nullable<Text>,
        occurred_at -> Timestamptz,
        actor_id -> Nullable<Uuid>,
        created_at -> Timestamptz,
    }
}
