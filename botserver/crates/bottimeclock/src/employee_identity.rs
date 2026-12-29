//! Verified signed-in user ↔ employee identity and permissions (#4531).
//!
//! A selected employee id, matching name or matching email is never proof of
//! identity. Allocation requires an explicit active link in the authenticated
//! branch. Attendance stays usable when the link is missing, ambiguous, or a
//! delegated punch relationship, while task credit is refused with a reason.

use axum::http::StatusCode;
use diesel::sql_types::{Bool, Text, Uuid as SqlUuid};
use diesel::RunQueryDsl;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db;

/// Relationship stored between a directory user and an HR employee.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmployeeRelation {
    /// The signed-in user is this employee; may credit task allocations.
    SelfAccount,
    /// Delegated punch only; never grants task credit.
    DelegatedPunch,
    /// Manager visibility/attendance without implicit task credit.
    Manager,
}

impl EmployeeRelation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SelfAccount => "self",
            Self::DelegatedPunch => "delegated_punch",
            Self::Manager => "manager",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "self" | "self_account" => Some(Self::SelfAccount),
            "delegated_punch" | "delegate" => Some(Self::DelegatedPunch),
            "manager" => Some(Self::Manager),
            _ => None,
        }
    }

    pub fn grants_task_credit(self) -> bool {
        self == Self::SelfAccount
    }
}

/// Explicit link row between one user and one employee inside one branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmployeeIdentityLink {
    pub id: Uuid,
    pub branch_id: Uuid,
    pub employee_id: Uuid,
    pub user_id: Uuid,
    pub relation: EmployeeRelation,
    pub active: bool,
}

/// Why allocation is unavailable while attendance may remain usable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllocationUnavailable {
    MissingAuthentication,
    MissingBranch,
    CrossBranch,
    Unlinked,
    Ambiguous,
    DelegatedWithoutTaskCredit,
    Unauthorized,
    TaskOutOfBranch,
    TaskUnavailable,
}

impl AllocationUnavailable {
    pub fn code(self) -> &'static str {
        match self {
            Self::MissingAuthentication => "missing_authentication",
            Self::MissingBranch => "missing_branch",
            Self::CrossBranch => "cross_branch",
            Self::Unlinked => "unlinked_employee",
            Self::Ambiguous => "ambiguous_employee_link",
            Self::DelegatedWithoutTaskCredit => "delegated_without_task_credit",
            Self::Unauthorized => "unauthorized",
            Self::TaskOutOfBranch => "task_out_of_branch",
            Self::TaskUnavailable => "task_unavailable",
        }
    }

    /// Locale key shown by the Timeclock surfaces.
    pub fn message_key(self) -> &'static str {
        match self {
            Self::MissingAuthentication => "timeclock-allocation-sign-in",
            Self::MissingBranch | Self::CrossBranch | Self::TaskOutOfBranch | Self::TaskUnavailable => {
                "timeclock-allocation-cross-branch"
            }
            Self::Unlinked => "timeclock-allocation-unlinked",
            Self::Ambiguous => "timeclock-allocation-ambiguous",
            Self::DelegatedWithoutTaskCredit | Self::Unauthorized => {
                "timeclock-allocation-delegated"
            }
        }
    }

    /// Safe English fallback matching the locale catalog entry.
    pub fn message(self) -> &'static str {
        match self {
            Self::MissingAuthentication => "Sign in to record task hours.",
            Self::MissingBranch
            | Self::CrossBranch
            | Self::TaskOutOfBranch
            | Self::TaskUnavailable => {
                "This employee or task is not available in the current workspace."
            }
            Self::Unlinked => {
                "Your account is not verified for this employee. Attendance is still available, but task hours cannot be credited."
            }
            Self::Ambiguous => {
                "More than one employee record matches your account. Attendance is still available; ask an administrator to resolve the link before allocating task hours."
            }
            Self::DelegatedWithoutTaskCredit | Self::Unauthorized => {
                "You can record punches for this employee, but task hours stay with the employee's own account."
            }
        }
    }
}

/// Result of resolving the signed-in user against the requested employee.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmployeeAccess {
    pub branch_id: Uuid,
    pub user_id: Option<Uuid>,
    pub employee_id: Uuid,
    pub attendance_allowed: bool,
    pub allocation: Result<VerifiedEmployeeIdentity, AllocationUnavailable>,
}

/// Verified employee identity allowed to receive task attribution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedEmployeeIdentity {
    pub branch_id: Uuid,
    pub employee_id: Uuid,
    pub user_id: Uuid,
    pub relation: EmployeeRelation,
}

/// Verified scope for one employee and task write/read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedAllocationScope {
    pub branch_id: Uuid,
    pub employee_id: Uuid,
    pub user_id: Uuid,
    pub task_id: Uuid,
}

/// Scope of a Tasks record used to verify the task belongs to the branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskScope {
    pub task_id: Uuid,
    pub branch_id: Uuid,
}

/// Resolve against the user's branch links, including competing self records.
/// Choosing an employee must never disambiguate two self identities.
pub fn resolve_employee_access(
    branch_id: Uuid,
    user_id: Option<Uuid>,
    employee_id: Uuid,
    employee_in_branch: bool,
    links: &[EmployeeIdentityLink],
) -> EmployeeAccess {
    let unavailable = |reason| EmployeeAccess {
        branch_id,
        user_id,
        employee_id,
        attendance_allowed: false,
        allocation: Err(reason),
    };
    if branch_id.is_nil() {
        return unavailable(AllocationUnavailable::MissingBranch);
    }
    let Some(user) = user_id.filter(|id| !id.is_nil()) else {
        return unavailable(AllocationUnavailable::MissingAuthentication);
    };
    if employee_id.is_nil() || !employee_in_branch {
        return unavailable(AllocationUnavailable::CrossBranch);
    }

    let matches: Vec<&EmployeeIdentityLink> = links
        .iter()
        .filter(|link| {
            link.active
                && link.branch_id == branch_id
                && link.employee_id == employee_id
                && link.user_id == user
        })
        .collect();

    match matches.as_slice() {
        [] => EmployeeAccess {
            branch_id,
            user_id: Some(user),
            employee_id,
            // Missing/ambiguous relationships never block attendance.
            attendance_allowed: true,
            allocation: Err(AllocationUnavailable::Unlinked),
        },
        [link] => {
            let competing_self = links.iter().any(|other| {
                other.active
                    && other.branch_id == branch_id
                    && other.user_id == user
                    && other.employee_id != employee_id
                    && other.relation.grants_task_credit()
            });
            let allocation = if link.relation.grants_task_credit() && competing_self {
                Err(AllocationUnavailable::Ambiguous)
            } else if link.relation.grants_task_credit() {
                Ok(VerifiedEmployeeIdentity {
                    branch_id,
                    employee_id,
                    user_id: user,
                    relation: link.relation,
                })
            } else if link.relation == EmployeeRelation::DelegatedPunch {
                Err(AllocationUnavailable::DelegatedWithoutTaskCredit)
            } else {
                Err(AllocationUnavailable::Unauthorized)
            };
            EmployeeAccess {
                branch_id,
                user_id: Some(user),
                employee_id,
                attendance_allowed: true,
                allocation,
            }
        }
        _ => EmployeeAccess {
            branch_id,
            user_id: Some(user),
            employee_id,
            attendance_allowed: true,
            allocation: Err(AllocationUnavailable::Ambiguous),
        },
    }
}

/// Pure write/read authorization for one employee and task.
pub fn authorize_allocation(
    access: &EmployeeAccess,
    task: Option<TaskScope>,
) -> Result<VerifiedAllocationScope, AllocationUnavailable> {
    let verified = access.allocation.clone()?;
    let Some(task) = task else {
        return Err(AllocationUnavailable::TaskUnavailable);
    };
    if task.task_id.is_nil()
        || task.branch_id.is_nil()
        || task.branch_id != verified.branch_id
    {
        return Err(AllocationUnavailable::TaskOutOfBranch);
    }
    Ok(VerifiedAllocationScope {
        branch_id: verified.branch_id,
        employee_id: verified.employee_id,
        user_id: verified.user_id,
        task_id: task.task_id,
    })
}

const IDENTITY_DDL: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS timeclock_employee_links (
        id UUID PRIMARY KEY,
        branch_id UUID NOT NULL,
        employee_id UUID NOT NULL,
        user_id UUID NOT NULL,
        relation VARCHAR(30) NOT NULL DEFAULT 'self',
        active BOOLEAN NOT NULL DEFAULT true,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        UNIQUE (branch_id, employee_id, user_id)
    )",
    "CREATE INDEX IF NOT EXISTS timeclock_employee_links_user
        ON timeclock_employee_links (branch_id, user_id, active)",
];

/// Creates the app-local identity link table on an existing connection.
pub fn ensure_identity_schema(
    conn: &mut diesel::PgConnection,
) -> Result<(), diesel::result::Error> {
    for sql in IDENTITY_DDL {
        diesel::sql_query(*sql).execute(conn)?;
    }
    Ok(())
}

#[derive(diesel::QueryableByName)]
struct LinkRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    branch_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    employee_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    user_id: Uuid,
    #[diesel(sql_type = Text)]
    relation: String,
    #[diesel(sql_type = Bool)]
    active: bool,
}

#[derive(diesel::QueryableByName)]
struct ExistsRow {
    #[diesel(sql_type = Bool)]
    found: bool,
}

/// Loads every explicit link for one employee in the authenticated branch.
pub fn load_employee_links(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
) -> Result<Vec<EmployeeIdentityLink>, (StatusCode, String)> {
    load_links(conn, branch_id, employee_id, false)
}

/// Include all of this user's links so explicit and implicit selection agree.
pub(crate) fn load_user_links(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    user_id: Uuid,
) -> Result<Vec<EmployeeIdentityLink>, (StatusCode, String)> {
    load_links(conn, branch_id, user_id, true)
}

fn load_links(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    id: Uuid,
    by_user: bool,
) -> Result<Vec<EmployeeIdentityLink>, (StatusCode, String)> {
    ensure_identity_schema(conn).map_err(db::map_diesel_err)?;
    let rows: Vec<LinkRow> = diesel::sql_query(
        "SELECT id, branch_id, employee_id, user_id, relation, active
         FROM timeclock_employee_links
         WHERE branch_id = $1 AND CASE WHEN $3 THEN user_id = $2 AND active
                                       ELSE employee_id = $2 END
         ORDER BY id ASC",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(id)
    .bind::<Bool, _>(by_user)
    .load(conn)
    .map_err(db::map_diesel_err)?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            EmployeeRelation::from_db(&row.relation).map(|relation| EmployeeIdentityLink {
                id: row.id,
                branch_id: row.branch_id,
                employee_id: row.employee_id,
                user_id: row.user_id,
                relation,
                active: row.active,
            })
        })
        .collect())
}

pub(crate) fn employee_exists(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
) -> Result<bool, (StatusCode, String)> {
    let row: ExistsRow = diesel::sql_query(
        "SELECT EXISTS(
             SELECT 1 FROM hr_employees WHERE id = $1 AND branch_id = $2
         ) AS found",
    )
    .bind::<SqlUuid, _>(employee_id)
    .bind::<SqlUuid, _>(branch_id)
    .get_result(conn)
    .map_err(db::map_diesel_err)?;
    Ok(row.found)
}

pub(crate) fn task_in_branch(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    task_id: Uuid,
) -> Result<bool, (StatusCode, String)> {
    let row: ExistsRow = diesel::sql_query(
        "SELECT EXISTS(
             SELECT 1 FROM tasks WHERE id = $1 AND branch_id = $2
         ) AS found",
    )
    .bind::<SqlUuid, _>(task_id)
    .bind::<SqlUuid, _>(branch_id)
    .get_result(conn)
    .map_err(db::map_diesel_err)?;
    Ok(row.found)
}

/// Verifies the signed-in user, employee, task and branch before an allocation
/// read or write. Any failure is a safe generic refusal; no other worker's
/// data or another branch's task state is disclosed.
pub fn authorize_allocation_write(
    branch_id: Uuid,
    user_id: Option<&str>,
    employee_id: Uuid,
    task_id: Uuid,
) -> Result<VerifiedAllocationScope, (StatusCode, String)> {
    if branch_id.is_nil() {
        return Err((
            StatusCode::FORBIDDEN,
            AllocationUnavailable::MissingBranch.message().to_string(),
        ));
    }
    let parsed_user = crate::workday_access::parse_user(user_id)
        .map_err(|error| (error.status, error.message))?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {error}")))?;
    let employee_in_branch = employee_exists(&mut conn, branch_id, employee_id)?;
    let links = load_user_links(&mut conn, branch_id, parsed_user)?;
    let access =
        resolve_employee_access(branch_id, Some(parsed_user), employee_id, employee_in_branch, &links);
    let task_present = task_in_branch(&mut conn, branch_id, task_id)?;
    let task = task_present.then_some(TaskScope {
        task_id,
        branch_id,
    });
    authorize_allocation(&access, task).map_err(|reason| {
        let status = if reason == AllocationUnavailable::MissingAuthentication {
            StatusCode::UNAUTHORIZED
        } else {
            StatusCode::FORBIDDEN
        };
        (status, reason.message().to_string())
    })
}
