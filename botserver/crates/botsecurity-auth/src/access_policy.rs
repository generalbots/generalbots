//! Reusable tenant, ownership and operation policy (#3570).
//!
//! Authorization used to live in each handler: a route table checked the role,
//! then the handler separately compared an organization, a branch or a user id
//! from the path with the caller. Two handlers implementing the same operation
//! could disagree, and a missing scope check silently became an allow.
//!
//! This module is the one executable policy for resource access:
//!
//! 1. **Identity** — anonymous callers are denied.
//! 2. **Tenant** — a non-platform-admin must share the resource's organization
//!    *and* its branch. A missing org/branch on either side is denied (fail
//!    closed), never treated as a wildcard.
//! 3. **Operation** — list/detail/export need membership; update additionally
//!    needs ownership. Viewers are read-only, and an org admin may update any
//!    record in its tenant. A platform `SuperAdmin` is the only role that may
//!    cross a tenant boundary.
//!
//! The table in `access_policy_tests.rs` is written from this documented
//! policy, independently of the implementation, and is shared by the handlers
//! that consume it: RBAC self-service (#3633), Vibe domain forward-auth
//! (#3641) and Vibe bot scope (#3642).

use uuid::Uuid;

use crate::auth_api::types::{AuthenticatedUser, Role};

/// A protected operation on one resource family.
///
/// The same operation must have the same answer in every app: `Export` is a
/// read of many records, `Update` is the only mutation in this first matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operation {
    List,
    Detail,
    Export,
    Update,
}

impl Operation {
    /// Every operation the policy understands. Used by the coverage test so a
    /// newly added variant cannot go untested.
    pub const ALL: [Operation; 4] = [
        Operation::List,
        Operation::Detail,
        Operation::Export,
        Operation::Update,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Operation::List => "list",
            Operation::Detail => "detail",
            Operation::Export => "export",
            Operation::Update => "update",
        }
    }

    /// True when the operation changes stored state.
    pub fn is_mutation(self) -> bool {
        matches!(self, Operation::Update)
    }
}

/// The caller's role reduced to the levels this policy understands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyRole {
    Anonymous,
    Viewer,
    Member,
    Admin,
    SuperAdmin,
}

impl PolicyRole {
    pub fn as_str(self) -> &'static str {
        match self {
            PolicyRole::Anonymous => "anonymous",
            PolicyRole::Viewer => "viewer",
            PolicyRole::Member => "member",
            PolicyRole::Admin => "admin",
            PolicyRole::SuperAdmin => "super_admin",
        }
    }
}

/// The identity fields a decision depends on.
///
/// Kept separate from [`AuthenticatedUser`] so the policy is testable with
/// synthetic scopes and so token-derived org/branch claims (which do not live
/// on the session user) can use the same rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Principal {
    pub user_id: Uuid,
    pub org_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    pub role: PolicyRole,
}

impl Principal {
    pub fn new(user_id: Uuid, role: PolicyRole) -> Self {
        Self {
            user_id,
            org_id: None,
            branch_id: None,
            role,
        }
    }

    pub fn with_org(mut self, org_id: Uuid) -> Self {
        self.org_id = Some(org_id);
        self
    }

    pub fn with_branch(mut self, branch_id: Uuid) -> Self {
        self.branch_id = Some(branch_id);
        self
    }

    /// Project a session principal. Branch scope is not stored on
    /// [`AuthenticatedUser`]; callers that have verified branch claims build a
    /// [`Principal`] directly (domain forward-auth does).
    pub fn from_user(user: &AuthenticatedUser) -> Self {
        Self {
            user_id: user.user_id,
            org_id: user.organization_id,
            branch_id: None,
            role: policy_role(user),
        }
    }
}

/// The resource fields a decision depends on. `owner_id` is the user that owns
/// the record, when ownership is meaningful for the operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceScope {
    pub org_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    pub owner_id: Option<Uuid>,
}

impl ResourceScope {
    pub fn new(org_id: Uuid, branch_id: Uuid) -> Self {
        Self {
            org_id: Some(org_id),
            branch_id: Some(branch_id),
            owner_id: None,
        }
    }

    pub fn with_owner(mut self, owner_id: Uuid) -> Self {
        self.owner_id = Some(owner_id);
        self
    }

    /// A resource that is scoped to an organization but not one branch.
    pub fn org_wide(org_id: Uuid) -> Self {
        Self {
            org_id: Some(org_id),
            branch_id: None,
            owner_id: None,
        }
    }
}

/// Why the policy said no. Each denial maps to a 403 at the boundary; callers
/// must not turn a missing scope into an allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DenyReason {
    Unauthenticated,
    MissingScope,
    CrossOrganization,
    CrossBranch,
    NotOwner,
    CrossUser,
    InsufficientRole,
}

impl DenyReason {
    pub fn as_str(self) -> &'static str {
        match self {
            DenyReason::Unauthenticated => "authentication required",
            DenyReason::MissingScope => "resource scope is missing",
            DenyReason::CrossOrganization => "resource belongs to another organization",
            DenyReason::CrossBranch => "resource belongs to another branch",
            DenyReason::NotOwner => "only the owner may perform this operation",
            DenyReason::CrossUser => "another user's records are out of scope",
            DenyReason::InsufficientRole => "the caller's role may not perform this operation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny(DenyReason),
}

impl Decision {
    pub fn is_allowed(self) -> bool {
        matches!(self, Decision::Allow)
    }

    pub fn reason(self) -> Option<DenyReason> {
        match self {
            Decision::Allow => None,
            Decision::Deny(reason) => Some(reason),
        }
    }
}

/// Reduce the session roles to the policy level. Platform admins outrank org
/// admins; bot viewer/operator grants are read-only.
pub fn policy_role(user: &AuthenticatedUser) -> PolicyRole {
    if user.is_super_admin() {
        PolicyRole::SuperAdmin
    } else if user.is_admin() {
        PolicyRole::Admin
    } else if !user.is_authenticated() {
        PolicyRole::Anonymous
    } else if user.has_role(&Role::BotViewer) || user.has_role(&Role::BotOperator) {
        PolicyRole::Viewer
    } else {
        PolicyRole::Member
    }
}

/// Compare a caller's tenant with a resource's tenant.
///
/// Both sides must carry a non-nil organization. A branch-scoped resource
/// additionally requires the caller's branch; an org-wide resource (`None`)
/// requires only the organization. This is the same rule as [`evaluate`], so a
/// proxy edge and a handler cannot drift (#3641).
pub fn tenant_in_scope(
    resource_org: Option<Uuid>,
    resource_branch: Option<Uuid>,
    caller_org: Option<Uuid>,
    caller_branch: Option<Uuid>,
) -> bool {
    let (Some(resource_org), Some(caller_org)) = (resource_org, caller_org) else {
        return false;
    };
    if resource_org.is_nil() || caller_org.is_nil() || resource_org != caller_org {
        return false;
    }
    match resource_branch {
        None => true,
        Some(branch) => !branch.is_nil() && caller_branch == Some(branch),
    }
}

/// The authorization decision for one operation on one resource.
pub fn evaluate(principal: Principal, resource: ResourceScope, operation: Operation) -> Decision {
    if principal.role == PolicyRole::Anonymous || principal.user_id.is_nil() {
        return Decision::Deny(DenyReason::Unauthenticated);
    }

    // The platform administrator is the only principal that may cross a
    // tenant boundary; every other role is confined to its org and branch.
    if principal.role == PolicyRole::SuperAdmin {
        return Decision::Allow;
    }

    let Some(resource_org) = resource.org_id else {
        return Decision::Deny(DenyReason::MissingScope);
    };
    let Some(principal_org) = principal.org_id else {
        return Decision::Deny(DenyReason::MissingScope);
    };
    if resource_org.is_nil() || principal_org.is_nil() {
        return Decision::Deny(DenyReason::MissingScope);
    }
    if resource_org != principal_org {
        return Decision::Deny(DenyReason::CrossOrganization);
    }
    if let Some(resource_branch) = resource.branch_id {
        if resource_branch.is_nil() || principal.branch_id != Some(resource_branch) {
            return Decision::Deny(DenyReason::CrossBranch);
        }
    }

    if operation.is_mutation() {
        if principal.role == PolicyRole::Admin {
            return Decision::Allow;
        }
        if principal.role == PolicyRole::Viewer {
            return Decision::Deny(DenyReason::InsufficientRole);
        }
        return match resource.owner_id {
            Some(owner) if owner == principal.user_id => Decision::Allow,
            Some(_) => Decision::Deny(DenyReason::NotOwner),
            None => Decision::Deny(DenyReason::MissingScope),
        };
    }

    Decision::Allow
}

/// May `user` act on `bot_id`? `bot_org_id` is the bot's stored organization
/// (`None` when the bot is unknown).
///
/// The caller-supplied `current_bot_id` is deliberately **not** consulted: it
/// can be set from an `X-Bot-ID` header, so treating it as proof of access let
/// any authenticated user run against any bot (#3642). A grant, the caller's
/// own bot identity, an admin role, or sharing the bot's organization is proof.
pub fn bot_access_allowed(
    user: &AuthenticatedUser,
    bot_id: Uuid,
    bot_org_id: Option<Uuid>,
) -> Decision {
    if bot_id.is_nil() {
        return Decision::Deny(DenyReason::MissingScope);
    }
    if user.is_admin() {
        return Decision::Allow;
    }
    if user.get_bot_access(&bot_id).is_some() {
        return Decision::Allow;
    }
    if user.is_bot() && user.user_id == bot_id {
        return Decision::Allow;
    }

    let Some(bot_org) = bot_org_id else {
        return Decision::Deny(DenyReason::MissingScope);
    };
    let Some(user_org) = user.organization_id else {
        return Decision::Deny(DenyReason::MissingScope);
    };
    if bot_org.is_nil() || user_org.is_nil() {
        return Decision::Deny(DenyReason::MissingScope);
    }
    if bot_org != user_org {
        return Decision::Deny(DenyReason::CrossOrganization);
    }
    Decision::Allow
}

/// Resolve the target of a self-service user record (`/api/rbac/users/{id}/…`).
///
/// An admin may read any user; everyone else may only read their own record,
/// whatever id the path carries. This is what stops UUID enumeration on the
/// self-service RBAC route (#3633).
pub fn self_service_user_id(
    caller: &AuthenticatedUser,
    requested_user_id: Uuid,
) -> Result<Uuid, DenyReason> {
    if !caller.is_authenticated() {
        return Err(DenyReason::Unauthenticated);
    }
    if caller.is_admin() || caller.user_id == requested_user_id {
        return Ok(requested_user_id);
    }
    Err(DenyReason::CrossUser)
}

#[cfg(test)]
#[path = "access_policy_tests.rs"]
mod access_policy_tests;
