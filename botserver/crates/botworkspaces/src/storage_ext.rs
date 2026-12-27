//! Raw-schema access for workspace tables that are created by migrations but
//! not part of the shared botschema feature flags yet (#4790).
//!
//! `aiworkspace_templates` and `aiworkspace_page_permissions` live in the
//! 6.0.16 workspace migration. Reading them with bound SQL keeps the app usable
//! without editing the shared schema crate.

use super::*;
use diesel::prelude::*;
use diesel::sql_types::{Bool, Jsonb, Nullable, Text, Uuid as SqlUuid};

#[derive(Debug, Clone)]
pub(crate) struct StoredTemplate {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub content: serde_json::Value,
}

#[derive(Debug, diesel::QueryableByName)]
struct TemplateRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Nullable<Text>)]
    description: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    category: Option<String>,
    #[diesel(sql_type = Jsonb)]
    content: serde_json::Value,
}

fn row_to_template(row: TemplateRow) -> StoredTemplate {
    StoredTemplate {
        id: row.id,
        name: row.name,
        description: row.description,
        category: row.category,
        content: row.content,
    }
}

pub(crate) fn list_branch_templates(
    conn: &mut PgConnection,
    branch_id: Uuid,
) -> Result<Vec<StoredTemplate>, WorkspacesError> {
    let rows: Vec<TemplateRow> = diesel::sql_query(
        "SELECT id, name, description, category, content \
         FROM aiworkspace_templates WHERE branch_id = $1 \
         ORDER BY is_system DESC, usage_count DESC, name ASC",
    )
    .bind::<SqlUuid, _>(branch_id)
    .load(conn)
    .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    Ok(rows.into_iter().map(row_to_template).collect())
}

pub(crate) fn load_branch_template(
    conn: &mut PgConnection,
    branch_id: Uuid,
    template_id: Uuid,
) -> Result<Option<StoredTemplate>, WorkspacesError> {
    let row: Option<TemplateRow> = diesel::sql_query(
        "SELECT id, name, description, category, content \
         FROM aiworkspace_templates WHERE branch_id = $1 AND id = $2",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(template_id)
    .get_result(conn)
    .optional()
    .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    Ok(row.map(row_to_template))
}

pub(crate) fn touch_template_usage(
    conn: &mut PgConnection,
    branch_id: Uuid,
    template_id: Uuid,
) -> Result<(), WorkspacesError> {
    diesel::sql_query(
        "UPDATE aiworkspace_templates SET usage_count = usage_count + 1, updated_at = NOW() \
         WHERE branch_id = $1 AND id = $2",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(template_id)
    .execute(conn)
    .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    Ok(())
}

#[derive(Debug, diesel::QueryableByName)]
struct PermissionRow {
    #[diesel(sql_type = Nullable<SqlUuid>)]
    user_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    role: Option<String>,
    #[diesel(sql_type = Text)]
    permission: String,
}

/// Loads explicit page permission rows into the domain page model.
pub(crate) fn apply_page_permission_rows(
    conn: &mut PgConnection,
    page: &mut Page,
) -> Result<(), WorkspacesError> {
    let rows: Vec<PermissionRow> = diesel::sql_query(
        "SELECT user_id, role, permission FROM aiworkspace_page_permissions \
         WHERE page_id = $1",
    )
    .bind::<SqlUuid, _>(page.id)
    .load(conn)
    .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    for row in rows {
        if let Some(user_id) = row.user_id {
            if !page.permissions.allowed_users.contains(&user_id) {
                page.permissions.allowed_users.push(user_id);
            }
        }
        if let Some(role) = row.role {
            let role = WorkspaceRole::from_label(&role);
            if !page.permissions.allowed_roles.contains(&role) {
                page.permissions.allowed_roles.push(role);
            }
        }
        if row.permission.eq_ignore_ascii_case("public") {
            page.permissions.public = true;
        }
        if row.permission.eq_ignore_ascii_case("public_edit") {
            page.permissions.public = true;
            page.permissions.public_edit = true;
        }
    }
    Ok(())
}

/// Whether the permission table currently exists (older snapshots may not
/// have run the workspace migration yet).
pub(crate) fn permission_table_exists(conn: &mut PgConnection) -> bool {
    #[derive(Debug, diesel::QueryableByName)]
    struct ExistsRow {
        #[diesel(sql_type = Bool)]
        present: bool,
    }
    diesel::sql_query(
        "SELECT (to_regclass('public.aiworkspace_page_permissions') IS NOT NULL) AS present",
    )
    .get_result::<ExistsRow>(conn)
    .map(|row| row.present)
    .unwrap_or(false)
}
