//! Deal-attachment registry (#3071), split out of `people_skills_tables.rs`
//! because that module is at the 450-line budget.
//!
//! Migration `6.9.8-xrm-attachments` creates the table; the row only records
//! which Drive object belongs to which deal in a branch. The bytes stay in
//! Drive under `crm/<opportunity_id>/`, so a row never owns the document and
//! every collaborator of the branch reads the same object.

diesel::table! {
    xrm_attachments (id) {
        id -> Uuid,
        opportunity_id -> Uuid,
        branch_id -> Uuid,
        name -> Text,
        bucket -> Text,
        object_key -> Text,
        mime -> Text,
        size -> BigInt,
        uploaded_by -> Text,
        created_at -> Timestamptz,
    }
}
