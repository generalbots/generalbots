//! Database row access for bot creation jobs, branches, workspaces and roles.

use super::types::*;
use chrono::{DateTime, Utc};
use diesel::deserialize::QueryableByName;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Int4, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use uuid::Uuid;

pub(super) const JOB_COLUMNS: &str = "id, org_id, branch_id, subscription_id, requested_by, bot_id, bot_name, bot_slug, workspace_id, template, fingerprint, status, error_code, reserved_slot, attempts, last_attempt_at, ready_at, created_at, updated_at";

#[derive(Debug, Clone, QueryableByName)]
pub(super) struct JobRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub org_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub branch_id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub subscription_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub requested_by: Option<Uuid>,
    #[diesel(sql_type = SqlUuid)]
    pub bot_id: Uuid,
    #[diesel(sql_type = Text)]
    pub bot_name: String,
    #[diesel(sql_type = Text)]
    pub bot_slug: String,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub workspace_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    pub template: Option<String>,
    #[diesel(sql_type = Text)]
    pub fingerprint: String,
    #[diesel(sql_type = Text)]
    pub status: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub error_code: Option<String>,
    #[diesel(sql_type = Bool)]
    pub reserved_slot: bool,
    #[diesel(sql_type = Int4)]
    pub attempts: i32,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub last_attempt_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub ready_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub updated_at: DateTime<Utc>,
}

impl JobRow {
    pub fn is_retryable(&self) -> bool {
        self.status == STATUS_FAILED
    }
}

#[derive(Debug, QueryableByName)]
pub(super) struct CountRow {
    #[diesel(sql_type = BigInt)]
    pub count: i64,
}

#[derive(Debug, Clone)]
pub(super) struct BranchInfo {
    pub id: Uuid,
    pub org_id: Uuid,
    pub name: String,
    pub slug: String,
    pub tenant_id: Uuid,
    pub org_name: String,
    pub org_slug: String,
}

#[derive(QueryableByName)]
struct BranchRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    slug: String,
    #[diesel(sql_type = SqlUuid)]
    tenant_id: Uuid,
    #[diesel(sql_type = Text)]
    org_name: String,
    #[diesel(sql_type = Text)]
    org_slug: String,
}

#[derive(Debug, Clone)]
pub(super) struct WorkspaceInfo {
    pub id: Uuid,
    pub name: String,
    pub branch: BranchInfo,
}

#[derive(QueryableByName)]
struct WorkspaceRow {
    #[diesel(sql_type = SqlUuid)]
    workspace_id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    workspace_name: Option<String>,
    #[diesel(sql_type = SqlUuid)]
    branch_id: Uuid,
    #[diesel(sql_type = Text)]
    branch_name: String,
    #[diesel(sql_type = Text)]
    branch_slug: String,
    #[diesel(sql_type = SqlUuid)]
    tenant_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
    #[diesel(sql_type = Text)]
    org_name: String,
    #[diesel(sql_type = Text)]
    org_slug: String,
}

#[derive(QueryableByName)]
struct DefaultWorkspaceRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    name: Option<String>,
}

#[derive(QueryableByName)]
struct SellerRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
}

pub(super) fn db_error(context: &str, error: diesel::result::Error) -> BotCreateError {
    tracing::error!("bot_create: {context}: {error}");
    BotCreateError::Internal
}

pub(super) fn load_job(
    conn: &mut PgConnection,
    creation_id: Uuid,
) -> Result<Option<JobRow>, BotCreateError> {
    let sql = format!("SELECT {JOB_COLUMNS} FROM cloud_bot_provisions WHERE id = $1 LIMIT 1");
    diesel::sql_query(sql.as_str())
        .bind::<SqlUuid, _>(creation_id)
        .get_result::<JobRow>(conn)
        .optional()
        .map_err(|error| db_error("load job", error))
}

pub(super) fn find_branch(
    conn: &mut PgConnection,
    branch_id: Uuid,
) -> Result<Option<BranchInfo>, BotCreateError> {
    let row = diesel::sql_query(
        "SELECT b.id, b.org_id, b.name, b.slug, b.tenant_id, o.name AS org_name, o.slug AS org_slug \
         FROM branches b JOIN organizations o ON o.org_id = b.org_id \
         WHERE b.id = $1 AND b.is_active = true LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<BranchRow>(conn)
    .optional()
    .map_err(|error| db_error("find branch", error))?;
    Ok(row.map(|row| BranchInfo {
        id: row.id,
        org_id: row.org_id,
        name: row.name,
        slug: row.slug,
        tenant_id: row.tenant_id,
        org_name: row.org_name,
        org_slug: row.org_slug,
    }))
}

pub(super) fn find_seller(conn: &mut PgConnection) -> Result<SellerSummary, BotCreateError> {
    let row = diesel::sql_query(
        "SELECT org_id AS id, name FROM organizations WHERE slug = 'default' LIMIT 1",
    )
    .get_result::<SellerRow>(conn)
    .optional()
    .map_err(|error| db_error("find seller", error))?;
    Ok(match row {
        Some(row) => SellerSummary {
            id: Some(row.id),
            name: row.name,
        },
        None => SellerSummary {
            id: None,
            name: "General Bots".to_string(),
        },
    })
}

pub(super) fn find_workspace(
    conn: &mut PgConnection,
    workspace_id: Uuid,
) -> Result<Option<WorkspaceInfo>, BotCreateError> {
    let row = diesel::sql_query(
        "SELECT cw.id AS workspace_id, cw.name AS workspace_name, b.id AS branch_id, \
                b.name AS branch_name, b.slug AS branch_slug, b.tenant_id AS tenant_id, \
                o.org_id AS org_id, o.name AS org_name, o.slug AS org_slug \
         FROM cloud_workspaces cw \
         JOIN branches b ON b.id = cw.branch_id \
         JOIN organizations o ON o.org_id = b.org_id \
         WHERE cw.id = $1 AND b.is_active = true LIMIT 1",
    )
    .bind::<SqlUuid, _>(workspace_id)
    .get_result::<WorkspaceRow>(conn)
    .optional()
    .map_err(|error| db_error("find workspace", error))?;
    Ok(row.map(|row| WorkspaceInfo {
        id: row.workspace_id,
        name: row
            .workspace_name
            .unwrap_or_else(|| row.branch_name.clone()),
        branch: BranchInfo {
            id: row.branch_id,
            org_id: row.org_id,
            name: row.branch_name,
            slug: row.branch_slug,
            tenant_id: row.tenant_id,
            org_name: row.org_name,
            org_slug: row.org_slug,
        },
    }))
}

pub(super) fn default_workspace(
    conn: &mut PgConnection,
    branch_id: Uuid,
) -> Result<Option<(Uuid, String)>, BotCreateError> {
    let row = diesel::sql_query(
        "SELECT id, name FROM cloud_workspaces WHERE branch_id = $1 ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<DefaultWorkspaceRow>(conn)
    .optional()
    .map_err(|error| db_error("default workspace", error))?;
    Ok(row.map(|row| (row.id, row.name.unwrap_or_else(|| "Workspace".to_string()))))
}

pub(super) fn resolve_capability(
    conn: &mut PgConnection,
    email: Option<&str>,
    org_id: Uuid,
    branch_id: Uuid,
    platform_admin: bool,
) -> Result<CreationCapability, BotCreateError> {
    if platform_admin {
        return Ok(CreationCapability {
            can_create: true,
            role: "platform_admin".to_string(),
            owner_action: None,
        });
    }
    let owner_action = Some(
        "Ask a workspace owner or administrator to create the bot or grant you the owner role."
            .to_string(),
    );
    let Some(email) = email.filter(|value| !value.trim().is_empty()) else {
        return Ok(CreationCapability {
            can_create: false,
            role: "anonymous".to_string(),
            owner_action,
        });
    };
    #[derive(QueryableByName)]
    struct RoleRow {
        #[diesel(sql_type = Nullable<Text>)]
        role: Option<String>,
    }
    let role = diesel::sql_query(
        "SELECT uo.role AS role FROM user_organizations uo \
         JOIN users u ON u.id = uo.user_id \
         WHERE lower(u.email) = lower($1) AND uo.org_id = $2 LIMIT 1",
    )
    .bind::<Text, _>(email)
    .bind::<SqlUuid, _>(org_id)
    .get_result::<RoleRow>(conn)
    .optional()
    .map_err(|error| db_error("membership role", error))?
    .and_then(|row| row.role)
    .map(|role| role.trim().to_lowercase())
    .filter(|role| !role.is_empty());

    if let Some(role) = role {
        let can_create = matches!(
            role.as_str(),
            "owner" | "admin" | "administrator" | "org_owner" | "org_admin"
        );
        return Ok(CreationCapability {
            can_create,
            role,
            owner_action: if can_create { None } else { owner_action },
        });
    }

    let contact_count = diesel::sql_query(
        "SELECT COUNT(*) AS count FROM xrm_contacts \
         WHERE lower(email) = lower($1) AND branch_id = $2 AND status = 'active'",
    )
    .bind::<Text, _>(email)
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<CountRow>(conn)
    .map_err(|error| db_error("owner contact", error))?
    .count;
    if contact_count > 0 {
        return Ok(CreationCapability {
            can_create: true,
            role: "owner".to_string(),
            owner_action: None,
        });
    }
    Ok(CreationCapability {
        can_create: false,
        role: "member".to_string(),
        owner_action,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_retryable_flag_is_failed_only() {
        let now = Utc::now();
        let mut job = JobRow {
            id: Uuid::new_v4(),
            org_id: Uuid::new_v4(),
            branch_id: Uuid::new_v4(),
            subscription_id: None,
            requested_by: None,
            bot_id: Uuid::new_v4(),
            bot_name: "zephyr".to_string(),
            bot_slug: "zephyr".to_string(),
            workspace_id: None,
            template: None,
            fingerprint: "f".repeat(64),
            status: STATUS_PENDING.to_string(),
            error_code: None,
            reserved_slot: true,
            attempts: 0,
            last_attempt_at: None,
            ready_at: None,
            created_at: now,
            updated_at: now,
        };
        assert!(!job.is_retryable());
        job.status = STATUS_READY.to_string();
        assert!(!job.is_retryable());
        job.status = STATUS_FAILED.to_string();
        assert!(job.is_retryable());
    }
}
