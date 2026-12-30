//! RBAC half of the Settings sample fixture (roles, groups, permissions and
//! assignments for the sample admin and member users).

use diesel::sql_types::{Bool, Text, Uuid as SqlUuid};
use diesel::{PgConnection, OptionalExtension, RunQueryDsl};
use uuid::Uuid;

use super::{sample_id, SampleSettingsScope};

#[derive(Debug, diesel::QueryableByName)]
struct NamedActiveRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Bool)]
    is_active: bool,
}

#[derive(Debug, diesel::QueryableByName)]
struct NamedRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
}

fn ensure_role(
    conn: &mut PgConnection,
    name: &str,
    display_name: &str,
    description: &str,
) -> Result<Uuid, String> {
    let id = sample_id(&format!("role:{name}"));
    let existing = diesel::sql_query(
        "SELECT id, name, is_active FROM rbac_roles WHERE id = $1",
    )
    .bind::<SqlUuid, _>(id)
    .get_result::<NamedActiveRow>(conn)
    .optional()
    .map_err(|error| format!("sample settings fixture: role probe failed: {error}"))?;
    if let Some(row) = existing {
        if row.name != name || !row.is_active {
            return Err(format!("sample settings fixture: role ID collision for {name}"));
        }
        return Ok(row.id);
    }
    diesel::sql_query(
        "INSERT INTO rbac_roles \
            (id, name, display_name, description, is_system, is_active, created_by, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, false, true, NULL, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(name)
    .bind::<Text, _>(display_name)
    .bind::<Text, _>(description)
    .execute(conn)
    .map_err(|error| format!("sample settings fixture: role {name} failed: {error}"))?;
    Ok(id)
}

fn ensure_group(
    conn: &mut PgConnection,
    name: &str,
    display_name: &str,
    description: &str,
) -> Result<Uuid, String> {
    let id = sample_id(&format!("group:{name}"));
    let existing = diesel::sql_query(
        "SELECT id, name, is_active FROM rbac_groups WHERE id = $1",
    )
    .bind::<SqlUuid, _>(id)
    .get_result::<NamedActiveRow>(conn)
    .optional()
    .map_err(|error| format!("sample settings fixture: group probe failed: {error}"))?;
    if let Some(row) = existing {
        if row.name != name || !row.is_active {
            return Err(format!("sample settings fixture: group ID collision for {name}"));
        }
        return Ok(row.id);
    }
    diesel::sql_query(
        "INSERT INTO rbac_groups \
            (id, name, display_name, description, parent_group_id, is_active, created_by, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, NULL, true, NULL, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(name)
    .bind::<Text, _>(display_name)
    .bind::<Text, _>(description)
    .execute(conn)
    .map_err(|error| format!("sample settings fixture: group {name} failed: {error}"))?;
    Ok(id)
}

fn ensure_permission(
    conn: &mut PgConnection,
    name: &str,
    display_name: &str,
    resource_type: &str,
    action: &str,
    category: &str,
) -> Result<Uuid, String> {
    let id = sample_id(&format!("permission:{name}"));
    let existing =
        diesel::sql_query("SELECT id, name FROM rbac_permissions WHERE id = $1")
            .bind::<SqlUuid, _>(id)
            .get_result::<NamedRow>(conn)
            .optional()
            .map_err(|error| {
                format!("sample settings fixture: permission probe failed: {error}")
            })?;
    if let Some(row) = existing {
        if row.name != name {
            return Err(format!("sample settings fixture: permission ID collision for {name}"));
        }
        return Ok(row.id);
    }
    diesel::sql_query(
        "INSERT INTO rbac_permissions \
            (id, name, display_name, description, resource_type, action, category, is_system, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, false, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(name)
    .bind::<Text, _>(display_name)
    .bind::<Text, _>(format!("Sample fixture permission: {display_name}"))
    .bind::<Text, _>(resource_type)
    .bind::<Text, _>(action)
    .bind::<Text, _>(category)
    .execute(conn)
    .map_err(|error| format!("sample settings fixture: permission {name} failed: {error}"))?;
    Ok(id)
}

fn link_role_permission(
    conn: &mut PgConnection,
    role_id: Uuid,
    permission_id: Uuid,
) -> Result<(), String> {
    diesel::sql_query(
        "INSERT INTO rbac_role_permissions (id, role_id, permission_id, granted_by, granted_at) \
         SELECT $1, $2, $3, NULL, NOW() \
         WHERE NOT EXISTS ( \
           SELECT 1 FROM rbac_role_permissions WHERE role_id = $2 AND permission_id = $3)",
    )
    .bind::<SqlUuid, _>(sample_id(&format!(
        "role-perm:{role_id}:{permission_id}"
    )))
    .bind::<SqlUuid, _>(role_id)
    .bind::<SqlUuid, _>(permission_id)
    .execute(conn)
    .map(|_| ())
    .map_err(|error| format!("sample settings fixture: role permission failed: {error}"))
}

fn link_group_role(conn: &mut PgConnection, group_id: Uuid, role_id: Uuid) -> Result<(), String> {
    diesel::sql_query(
        "INSERT INTO rbac_group_roles (id, group_id, role_id, granted_by, granted_at) \
         SELECT $1, $2, $3, NULL, NOW() \
         WHERE NOT EXISTS (SELECT 1 FROM rbac_group_roles WHERE group_id = $2 AND role_id = $3)",
    )
    .bind::<SqlUuid, _>(sample_id(&format!(
        "group-role:{group_id}:{role_id}"
    )))
    .bind::<SqlUuid, _>(group_id)
    .bind::<SqlUuid, _>(role_id)
    .execute(conn)
    .map(|_| ())
    .map_err(|error| format!("sample settings fixture: group role failed: {error}"))
}

fn link_user_role(conn: &mut PgConnection, user_id: Uuid, role_id: Uuid) -> Result<(), String> {
    diesel::sql_query(
        "INSERT INTO rbac_user_roles (id, user_id, role_id, granted_by, granted_at, expires_at) \
         SELECT $1, $2, $3, NULL, NOW(), NULL \
         WHERE NOT EXISTS (SELECT 1 FROM rbac_user_roles WHERE user_id = $2 AND role_id = $3)",
    )
    .bind::<SqlUuid, _>(sample_id(&format!(
        "user-role:{user_id}:{role_id}"
    )))
    .bind::<SqlUuid, _>(user_id)
    .bind::<SqlUuid, _>(role_id)
    .execute(conn)
    .map(|_| ())
    .map_err(|error| format!("sample settings fixture: user role failed: {error}"))
}

fn link_user_group(conn: &mut PgConnection, user_id: Uuid, group_id: Uuid) -> Result<(), String> {
    diesel::sql_query(
        "INSERT INTO rbac_user_groups (id, user_id, group_id, added_by, added_at) \
         SELECT $1, $2, $3, NULL, NOW() \
         WHERE NOT EXISTS (SELECT 1 FROM rbac_user_groups WHERE user_id = $2 AND group_id = $3)",
    )
    .bind::<SqlUuid, _>(sample_id(&format!(
        "user-group:{user_id}:{group_id}"
    )))
    .bind::<SqlUuid, _>(user_id)
    .bind::<SqlUuid, _>(group_id)
    .execute(conn)
    .map(|_| ())
    .map_err(|error| format!("sample settings fixture: user group failed: {error}"))
}

/// Seed sample roles, groups, permissions and assignments.
pub(super) fn seed_rbac(
    conn: &mut PgConnection,
    scope: &SampleSettingsScope,
    include_member: bool,
) -> Result<(), String> {
    // RBAC tables are global (no tenant column), so every fixture-created row
    // is sample-prefixed and reuses an existing row only when a previous run
    // made it. A real tenant's roles and permissions are never relinked.
    let admin_role = ensure_role(
        conn,
        "sample_admin",
        "Sample administrator",
        "Sample fixture administrator role",
    )?;
    let user_role = ensure_role(
        conn,
        "sample_user",
        "Sample user",
        "Sample fixture non-administrator role",
    )?;
    let admin_group = ensure_group(
        conn,
        "sample-administrators",
        "Sample administrators",
        "Sample fixture administrators group",
    )?;
    let user_group = ensure_group(
        conn,
        "sample-team",
        "Sample team",
        "Sample fixture non-administrator team",
    )?;

    let settings_read = ensure_permission(
        conn,
        "sample_settings.read",
        "Sample: view settings",
        "sample_settings",
        "read",
        "Sample",
    )?;
    let settings_admin = ensure_permission(
        conn,
        "sample_settings.admin",
        "Sample: administer settings",
        "sample_settings",
        "admin",
        "Sample",
    )?;
    let memory_write = ensure_permission(
        conn,
        "sample_memory.write",
        "Sample: manage memory",
        "sample_memory",
        "write",
        "Sample",
    )?;
    let rbac_manage = ensure_permission(
        conn,
        "sample_rbac.manage",
        "Sample: manage roles and groups",
        "sample_rbac",
        "manage",
        "Sample",
    )?;

    for permission in [settings_read, settings_admin, memory_write, rbac_manage] {
        link_role_permission(conn, admin_role, permission)?;
    }
    for permission in [settings_read, memory_write] {
        link_role_permission(conn, user_role, permission)?;
    }

    link_group_role(conn, admin_group, admin_role)?;
    link_group_role(conn, user_group, user_role)?;
    link_user_role(conn, scope.admin_user_id, admin_role)?;
    link_user_group(conn, scope.admin_user_id, admin_group)?;
    if include_member {
        link_user_role(conn, scope.member_user_id, user_role)?;
        link_user_group(conn, scope.member_user_id, user_group)?;
    }

    diesel::sql_query(
        "UPDATE users SET is_admin = true, updated_at = NOW() WHERE id = $1 AND is_admin = false",
    )
    .bind::<SqlUuid, _>(scope.admin_user_id)
    .execute(conn)
    .map_err(|error| format!("sample settings fixture: admin flag failed: {error}"))?;
    Ok(())
}
