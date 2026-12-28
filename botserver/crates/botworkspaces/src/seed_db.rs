//! Database writer for the deterministic Workspace MVP fixture (#4790).

use super::*;
use crate::seed::{
    fixture_plan_for_editor, sample_editor, seed_id, SeedPage, SeedWorkspace, WorkspaceSeedScope,
};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Nullable, Text, Uuid as SqlUuid};

#[derive(Debug, diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

fn existing_workspace(
    conn: &mut PgConnection,
    branch: Uuid,
    name: &str,
) -> Result<Option<Uuid>, String> {
    sql_query(
        "SELECT id FROM aiworkspaces WHERE branch_id = $1 AND name = $2 ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<Text, _>(name)
    .get_result::<IdRow>(conn)
    .optional()
    .map(|row| row.map(|r| r.id))
    .map_err(|e| e.to_string())
}

fn existing_page(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    title: &str,
) -> Result<Option<Uuid>, String> {
    sql_query(
        "SELECT id FROM aiworkspace_pages WHERE workspace_id = $1 AND title = $2 \
         AND is_template = FALSE ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(workspace_id)
    .bind::<Text, _>(title)
    .get_result::<IdRow>(conn)
    .optional()
    .map(|row| row.map(|r| r.id))
    .map_err(|e| e.to_string())
}

fn insert_workspace(
    conn: &mut PgConnection,
    scope: &WorkspaceSeedScope,
    workspace: &SeedWorkspace,
    id: Uuid,
) -> Result<(), String> {
    let settings = serde_json::json!({"default_page_width": "normal"}).to_string();
    sql_query(
        "INSERT INTO aiworkspaces \
         (id, org_id, bot_id, name, description, icon_type, icon_value, settings, created_by, created_at, updated_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, 'emoji', $6, $7::jsonb, $8, NOW(), NOW(), $9) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<Text, _>(workspace.name)
    .bind::<Text, _>(workspace.description)
    .bind::<Text, _>(workspace.icon)
    .bind::<Text, _>(settings)
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .execute(conn)
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn insert_page(
    conn: &mut PgConnection,
    scope: &WorkspaceSeedScope,
    workspace_id: Uuid,
    page: &SeedPage,
    id: Uuid,
    parent_id: Option<Uuid>,
) -> Result<(), String> {
    let content = page.content.to_string();
    let properties = page.properties.to_string();
    sql_query(
        "INSERT INTO aiworkspace_pages \
         (id, workspace_id, parent_id, title, icon_type, icon_value, content, properties, \
          is_template, is_public, public_edit, position, created_by, last_edited_by, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'emoji', $5, $6::jsonb, $7::jsonb, false, $8, $9, $10, $11, $11, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(workspace_id)
    .bind::<Nullable<SqlUuid>, _>(parent_id)
    .bind::<Text, _>(page.title)
    .bind::<Text, _>(page.icon)
    .bind::<Text, _>(content)
    .bind::<Text, _>(properties)
    .bind::<diesel::sql_types::Bool, _>(page.is_public)
    .bind::<diesel::sql_types::Bool, _>(page.public_edit)
    .bind::<diesel::sql_types::Integer, _>(page.position)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn fill_empty_content(
    conn: &mut PgConnection,
    page_id: Uuid,
    title: &str,
    content: &serde_json::Value,
    properties: &serde_json::Value,
) -> Result<(), String> {
    let content = content.to_string();
    let properties = properties.to_string();
    sql_query(
        "UPDATE aiworkspace_pages SET content = $1::jsonb, properties = $2::jsonb, updated_at = NOW() \
         WHERE id = $3 AND title = $4 AND (content IS NULL OR content = '[]'::jsonb)",
    )
    .bind::<Text, _>(content)
    .bind::<Text, _>(properties)
    .bind::<SqlUuid, _>(page_id)
    .bind::<Text, _>(title)
    .execute(conn)
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Seeds the Workspace MVP fixture for one sample tenant/branch.
pub fn seed_sample_workspace(
    conn: &mut PgConnection,
    scope: &WorkspaceSeedScope,
) -> Result<(), String> {
    if scope.branch_id.is_nil() || scope.org_id.is_nil() || scope.user_id.is_nil() {
        return Err("workspace fixture requires a concrete sample scope".to_string());
    }
    // A quota-limited tenant may have only the owner. A missing account or
    // organization membership is expected, while query errors still surface.
    let editor = if let Some(user_id) = sample_editor(scope) {
        sql_query(
            "SELECT u.id FROM users u JOIN user_organizations m ON m.user_id = u.id \
             WHERE u.id = $1 AND m.org_id = $2 LIMIT 1",
        )
        .bind::<SqlUuid, _>(user_id)
        .bind::<SqlUuid, _>(scope.org_id)
        .get_result::<IdRow>(conn)
        .optional()
        .map_err(|e| format!("workspace sample editor: {e}"))?
        .map(|row| row.id)
    } else {
        None
    };
    let (workspaces, pages, members, versions, comments, templates, permissions) =
        fixture_plan_for_editor(scope, editor);
    let branch = scope.branch_id;

    // Resolve the existing Product Workspace first so the legacy random-id
    // seed and this fixture never create duplicate workspaces.
    let mut workspace_ids = Vec::new();
    for workspace in &workspaces {
        let existing = existing_workspace(conn, branch, workspace.name)?;
        let id = match existing {
            Some(id) => id,
            None => {
                insert_workspace(conn, scope, workspace, workspace.id)?;
                workspace.id
            }
        };
        workspace_ids.push(id);
    }
    let [product_id, team_id] = workspace_ids.as_slice() else {
        return Err("expected Product and Team workspace fixtures".to_string());
    };
    let (product_id, team_id) = (*product_id, *team_id);

    // Keep Home welcome and upgrade the old empty Roadmap without clobbering edits.
    let mut actual_page_ids: std::collections::HashMap<Uuid, Uuid> =
        std::collections::HashMap::new();
    for page in &pages {
        let workspace_id = if page.workspace_id == workspaces[0].id {
            product_id
        } else {
            team_id
        };
        let parent_id = page
            .parent_id
            .and_then(|parent_key| actual_page_ids.get(&parent_key).copied());
        let existing = existing_page(conn, workspace_id, page.title)?;
        let page_id = match existing {
            Some(id) => {
                fill_empty_content(conn, id, page.title, &page.content, &page.properties)?;
                id
            }
            None => {
                insert_page(conn, scope, workspace_id, page, page.id, parent_id)?;
                page.id
            }
        };
        actual_page_ids.insert(page.id, page_id);
    }

    // Resolve the nested team page ids even when a title already existed.
    let plan_id = actual_page_ids
        .get(&pages[2].id)
        .copied()
        .unwrap_or(pages[2].id);
    let checklist_id = actual_page_ids
        .get(&pages[3].id)
        .copied()
        .unwrap_or(pages[3].id);

    let legacy_editor = seed_id(branch, "member:collaborator");
    if let Some(user_id) = editor {
        // Only reassign the original editor placeholder. Never transfer a
        // modified role or overwrite an independently granted membership.
        sql_query(
            "UPDATE aiworkspace_members SET user_id = $1 \
             WHERE id = $2 AND workspace_id = $3 AND user_id = $4 AND role = 'editor' \
             AND NOT EXISTS (SELECT 1 FROM aiworkspace_members WHERE workspace_id = $3 AND user_id = $1)",
        )
        .bind::<SqlUuid, _>(user_id)
        .bind::<SqlUuid, _>(seed_id(branch, "member:team:collaborator"))
        .bind::<SqlUuid, _>(team_id)
        .bind::<SqlUuid, _>(legacy_editor)
        .execute(conn)
        .map_err(|e| e.to_string())?;
    }
    for member in &members {
        let workspace_id = if member.workspace_id == workspaces[0].id {
            product_id
        } else {
            team_id
        };
        sql_query(
            "INSERT INTO aiworkspace_members (id, workspace_id, user_id, role, invited_by, joined_at) \
             VALUES ($1, $2, $3, $4, $5, NOW()) \
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(member.id)
        .bind::<SqlUuid, _>(workspace_id)
        .bind::<SqlUuid, _>(member.user_id)
        .bind::<Text, _>(member.role)
        .bind::<Nullable<SqlUuid>, _>(Some(scope.user_id))
        .execute(conn)
        .map_err(|e| e.to_string())?;
    }

    for version in &versions {
        let page_id = if version.page_id == pages[2].id {
            plan_id
        } else if version.page_id == pages[3].id {
            checklist_id
        } else {
            version.page_id
        };
        let content = version.content.to_string();
        sql_query(
            "INSERT INTO aiworkspace_page_versions \
             (id, page_id, version_number, title, content, change_summary, created_by, created_at) \
             SELECT $1, $2, $3, $4, $5::jsonb, $6, $7, NOW() \
             WHERE NOT EXISTS (SELECT 1 FROM aiworkspace_page_versions WHERE page_id = $2 AND version_number = $3)",
        )
        .bind::<SqlUuid, _>(version.id)
        .bind::<SqlUuid, _>(page_id)
        .bind::<diesel::sql_types::Integer, _>(version.version_number)
        .bind::<Text, _>(version.title)
        .bind::<Text, _>(content)
        .bind::<Text, _>(version.summary)
        .bind::<SqlUuid, _>(scope.user_id)
        .execute(conn)
        .map_err(|e| e.to_string())?;
    }

    for comment in &comments {
        let workspace_id = if comment.workspace_id == workspaces[0].id {
            product_id
        } else {
            team_id
        };
        let page_id = if comment.page_id == pages[2].id {
            plan_id
        } else {
            comment.page_id
        };
        sql_query(
            "INSERT INTO aiworkspace_comments \
             (id, workspace_id, page_id, block_id, parent_comment_id, author_id, content, resolved, \
              resolved_by, resolved_at, created_at, updated_at) \
             VALUES ($1, $2, $3, NULL, NULL, $4, $5, false, NULL, NULL, NOW(), NOW()) \
             ON CONFLICT (id) DO UPDATE SET author_id = EXCLUDED.author_id \
             WHERE aiworkspace_comments.workspace_id = EXCLUDED.workspace_id \
               AND aiworkspace_comments.page_id = EXCLUDED.page_id \
               AND aiworkspace_comments.author_id = $6 AND EXCLUDED.author_id <> $6",
        )
        .bind::<SqlUuid, _>(comment.id)
        .bind::<SqlUuid, _>(workspace_id)
        .bind::<SqlUuid, _>(page_id)
        .bind::<SqlUuid, _>(comment.author_id)
        .bind::<Text, _>(comment.content)
        .bind::<SqlUuid, _>(legacy_editor)
        .execute(conn)
        .map_err(|e| e.to_string())?;
    }

    for template in &templates {
        let content = template.content.to_string();
        sql_query(
            "INSERT INTO aiworkspace_templates \
             (id, org_id, bot_id, branch_id, name, description, category, icon_type, icon_value, \
              cover_image, content, is_system, usage_count, created_by, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'emoji', $8, NULL, $9::jsonb, false, 0, $10, NOW(), NOW()) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(template.id)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(scope.branch_id)
        .bind::<Text, _>(template.name)
        .bind::<Text, _>(template.description)
        .bind::<Text, _>(template.category)
        .bind::<Text, _>(template.icon)
        .bind::<Text, _>(content)
        .bind::<SqlUuid, _>(scope.user_id)
        .execute(conn)
        .map_err(|e| e.to_string())?;
    }

    if crate::storage_ext::permission_table_exists(conn) {
        for permission in &permissions {
            let page_id = if permission.page_id == pages[2].id {
                plan_id
            } else {
                permission.page_id
            };
            sql_query(
                "INSERT INTO aiworkspace_page_permissions \
                 (id, page_id, user_id, role, permission, created_at) \
                 VALUES ($1, $2, NULL, $3, $4, NOW()) \
                 ON CONFLICT (page_id, role) DO NOTHING",
            )
            .bind::<SqlUuid, _>(permission.id)
            .bind::<SqlUuid, _>(page_id)
            .bind::<Text, _>(permission.role)
            .bind::<Text, _>(permission.permission)
            .execute(conn)
            .map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}
