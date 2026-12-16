//! Executable permission matrix (#3570).
//!
//! The rows below are written from the policy documented in [`super`] — role,
//! organization, branch, ownership, operation and the expected decision — not
//! from the code. The same table is the regression contract for RBAC
//! self-service (#3633), Vibe forward-auth (#3641) and Vibe bot scope (#3642).
//!
//! Everything here is synthetic and database-free: no fixture names a real
//! installation, user or tenant.

use super::*;
use crate::auth_api::types::{AuthenticatedUser, BotAccess, Role};
use uuid::Uuid;

const ORG_A: &str = "11111111-1111-4111-8111-111111111111";
const ORG_B: &str = "22222222-2222-4222-8222-222222222222";
const BRANCH_A: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const BRANCH_B: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
const OWNER: &str = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
const OTHER_USER: &str = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";
const BOT: &str = "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee";

fn uuid(value: &str) -> Uuid {
    Uuid::parse_str(value).expect("test constant is a UUID")
}

fn org_a() -> Uuid {
    uuid(ORG_A)
}

fn org_b() -> Uuid {
    uuid(ORG_B)
}

fn branch_a() -> Uuid {
    uuid(BRANCH_A)
}

fn branch_b() -> Uuid {
    uuid(BRANCH_B)
}

fn owner() -> Uuid {
    uuid(OWNER)
}

fn other_user() -> Uuid {
    uuid(OTHER_USER)
}

fn bot() -> Uuid {
    uuid(BOT)
}

#[derive(Debug, Clone, Copy)]
enum OrgScope {
    Same,
    Other,
    Missing,
}

#[derive(Debug, Clone, Copy)]
enum BranchScope {
    Same,
    Other,
    Missing,
}

#[derive(Debug, Clone, Copy)]
enum Ownership {
    Owner,
    Other,
    Unknown,
}

#[derive(Debug, Clone, Copy)]
enum Expect {
    Allow,
    Deny(DenyReason),
}

#[derive(Debug, Clone, Copy)]
struct Row {
    role: PolicyRole,
    org: OrgScope,
    branch: BranchScope,
    ownership: Ownership,
    operation: Operation,
    expected: Expect,
}

const ALLOW: Expect = Expect::Allow;
const AUTH: Expect = Expect::Deny(DenyReason::Unauthenticated);
const SCOPE: Expect = Expect::Deny(DenyReason::MissingScope);
const CROSS_ORG: Expect = Expect::Deny(DenyReason::CrossOrganization);
const CROSS_BRANCH: Expect = Expect::Deny(DenyReason::CrossBranch);
const NOT_OWNER: Expect = Expect::Deny(DenyReason::NotOwner);
const ROLE: Expect = Expect::Deny(DenyReason::InsufficientRole);

/// The approved matrix. Keep it sorted by role, then operation, so a failing
/// row names the exact policy cell.
const MATRIX: &[Row] = &[
    // Anonymous has no access, even with a matching tenant.
    Row {
        role: PolicyRole::Anonymous,
        org: OrgScope::Same,
        branch: BranchScope::Same,
        ownership: Ownership::Owner,
        operation: Operation::List,
        expected: AUTH,
    },
    // Viewer: read allowed in tenant; update never.
    Row {
        role: PolicyRole::Viewer,
        org: OrgScope::Same,
        branch: BranchScope::Same,
        ownership: Ownership::Owner,
        operation: Operation::List,
        expected: ALLOW,
    },
    Row {
        role: PolicyRole::Viewer,
        org: OrgScope::Same,
        branch: BranchScope::Same,
        ownership: Ownership::Owner,
        operation: Operation::Detail,
        expected: ALLOW,
    },
    Row {
        role: PolicyRole::Viewer,
        org: OrgScope::Same,
        branch: BranchScope::Same,
        ownership: Ownership::Owner,
        operation: Operation::Export,
        expected: ALLOW,
    },
    Row {
        role: PolicyRole::Viewer,
        org: OrgScope::Same,
        branch: BranchScope::Same,
        ownership: Ownership::Owner,
        operation: Operation::Update,
        expected: ROLE,
    },
    // Member: reads allowed in tenant; update only the owned record.
    Row {
        role: PolicyRole::Member,
        org: OrgScope::Same,
        branch: BranchScope::Same,
        ownership: Ownership::Owner,
        operation: Operation::List,
        expected: ALLOW,
    },
    Row {
        role: PolicyRole::Member,
        org: OrgScope::Same,
        branch: BranchScope::Same,
        ownership: Ownership::Owner,
        operation: Operation::Detail,
        expected: ALLOW,
    },
    Row {
        role: PolicyRole::Member,
        org: OrgScope::Same,
        branch: BranchScope::Same,
        ownership: Ownership::Owner,
        operation: Operation::Export,
        expected: ALLOW,
    },
    Row {
        role: PolicyRole::Member,
        org: OrgScope::Same,
        branch: BranchScope::Same,
        ownership: Ownership::Owner,
        operation: Operation::Update,
        expected: ALLOW,
    },
    Row {
        role: PolicyRole::Member,
        org: OrgScope::Same,
        branch: BranchScope::Same,
        ownership: Ownership::Other,
        operation: Operation::Update,
        expected: NOT_OWNER,
    },
    Row {
        role: PolicyRole::Member,
        org: OrgScope::Same,
        branch: BranchScope::Same,
        ownership: Ownership::Unknown,
        operation: Operation::Update,
        expected: SCOPE,
    },
    // Org admin: any operation in its own tenant, but not across a tenant.
    Row {
        role: PolicyRole::Admin,
        org: OrgScope::Same,
        branch: BranchScope::Same,
        ownership: Ownership::Other,
        operation: Operation::Update,
        expected: ALLOW,
    },
    Row {
        role: PolicyRole::Admin,
        org: OrgScope::Other,
        branch: BranchScope::Same,
        ownership: Ownership::Owner,
        operation: Operation::List,
        expected: CROSS_ORG,
    },
    Row {
        role: PolicyRole::Admin,
        org: OrgScope::Same,
        branch: BranchScope::Other,
        ownership: Ownership::Owner,
        operation: Operation::Update,
        expected: CROSS_BRANCH,
    },
    // Cross-tenant denial applies to every read and mutation, not only detail.
    Row {
        role: PolicyRole::Member,
        org: OrgScope::Other,
        branch: BranchScope::Same,
        ownership: Ownership::Owner,
        operation: Operation::List,
        expected: CROSS_ORG,
    },
    Row {
        role: PolicyRole::Member,
        org: OrgScope::Other,
        branch: BranchScope::Same,
        ownership: Ownership::Owner,
        operation: Operation::Detail,
        expected: CROSS_ORG,
    },
    Row {
        role: PolicyRole::Member,
        org: OrgScope::Other,
        branch: BranchScope::Same,
        ownership: Ownership::Owner,
        operation: Operation::Export,
        expected: CROSS_ORG,
    },
    Row {
        role: PolicyRole::Member,
        org: OrgScope::Other,
        branch: BranchScope::Same,
        ownership: Ownership::Owner,
        operation: Operation::Update,
        expected: CROSS_ORG,
    },
    Row {
        role: PolicyRole::Member,
        org: OrgScope::Same,
        branch: BranchScope::Other,
        ownership: Ownership::Owner,
        operation: Operation::List,
        expected: CROSS_BRANCH,
    },
    Row {
        role: PolicyRole::Member,
        org: OrgScope::Same,
        branch: BranchScope::Other,
        ownership: Ownership::Owner,
        operation: Operation::Detail,
        expected: CROSS_BRANCH,
    },
    Row {
        role: PolicyRole::Member,
        org: OrgScope::Same,
        branch: BranchScope::Other,
        ownership: Ownership::Owner,
        operation: Operation::Export,
        expected: CROSS_BRANCH,
    },
    Row {
        role: PolicyRole::Member,
        org: OrgScope::Same,
        branch: BranchScope::Other,
        ownership: Ownership::Owner,
        operation: Operation::Update,
        expected: CROSS_BRANCH,
    },
    // A missing scope is a denial, never a wildcard.
    Row {
        role: PolicyRole::Member,
        org: OrgScope::Missing,
        branch: BranchScope::Same,
        ownership: Ownership::Owner,
        operation: Operation::List,
        expected: SCOPE,
    },
    Row {
        role: PolicyRole::Member,
        org: OrgScope::Same,
        branch: BranchScope::Missing,
        ownership: Ownership::Owner,
        operation: Operation::Detail,
        expected: CROSS_BRANCH,
    },
    // Platform SuperAdmin is the only cross-tenant principal.
    Row {
        role: PolicyRole::SuperAdmin,
        org: OrgScope::Other,
        branch: BranchScope::Other,
        ownership: Ownership::Other,
        operation: Operation::List,
        expected: ALLOW,
    },
    Row {
        role: PolicyRole::SuperAdmin,
        org: OrgScope::Other,
        branch: BranchScope::Other,
        ownership: Ownership::Other,
        operation: Operation::Detail,
        expected: ALLOW,
    },
    Row {
        role: PolicyRole::SuperAdmin,
        org: OrgScope::Other,
        branch: BranchScope::Other,
        ownership: Ownership::Other,
        operation: Operation::Export,
        expected: ALLOW,
    },
    Row {
        role: PolicyRole::SuperAdmin,
        org: OrgScope::Other,
        branch: BranchScope::Other,
        ownership: Ownership::Other,
        operation: Operation::Update,
        expected: ALLOW,
    },
];

fn row_principals(row: Row) -> (Principal, ResourceScope) {
    let (principal_org, resource_org) = match row.org {
        OrgScope::Same => (Some(org_a()), Some(org_a())),
        OrgScope::Other => (Some(org_a()), Some(org_b())),
        OrgScope::Missing => (None, Some(org_a())),
    };
    let (principal_branch, resource_branch) = match row.branch {
        BranchScope::Same => (Some(branch_a()), Some(branch_a())),
        BranchScope::Other => (Some(branch_a()), Some(branch_b())),
        BranchScope::Missing => (None, Some(branch_a())),
    };
    let user_id = match row.role {
        PolicyRole::SuperAdmin | PolicyRole::Admin | PolicyRole::Member => owner(),
        PolicyRole::Viewer | PolicyRole::Anonymous => other_user(),
    };
    let principal = Principal {
        user_id,
        org_id: principal_org,
        branch_id: principal_branch,
        role: row.role,
    };
    let resource_owner = match row.ownership {
        Ownership::Owner => Some(user_id),
        Ownership::Other => Some(other_user()),
        Ownership::Unknown => None,
    };
    let resource = ResourceScope {
        org_id: resource_org,
        branch_id: resource_branch,
        owner_id: resource_owner,
    };
    (principal, resource)
}

#[test]
fn the_policy_matrix_matches_the_approved_decisions() {
    for row in MATRIX {
        let (principal, resource) = row_principals(*row);
        let decision = evaluate(principal, resource, row.operation);
        match row.expected {
            Expect::Allow => assert_eq!(
                decision,
                Decision::Allow,
                "{} {} on {}/{:?} must be allowed",
                row.role.as_str(),
                row.operation.as_str(),
                resource.org_id.map(|o| o.to_string()).unwrap_or_default(),
                resource.branch_id
            ),
            Expect::Deny(reason) => assert_eq!(
                decision,
                Decision::Deny(reason),
                "{} {} must be denied with {reason:?}",
                row.role.as_str(),
                row.operation.as_str()
            ),
        }
    }
}

#[test]
fn every_operation_and_role_has_a_declared_policy_row() {
    // Coverage is visible by resource family: a new `Operation` variant must
    // add at least one allow and one deny row, and every role must appear.
    // This is the CI-visible "new operation declares its policy test" check
    // from #3570 without a second, hand-maintained list.
    for operation in Operation::ALL {
        let rows: Vec<&Row> = MATRIX.iter().filter(|r| r.operation == operation).collect();
        assert!(
            rows.iter().any(|r| matches!(r.expected, Expect::Allow)),
            "operation {:?} has no allow row",
            operation
        );
        assert!(
            rows.iter().any(|r| matches!(r.expected, Expect::Deny(_))),
            "operation {:?} has no deny row",
            operation
        );
    }

    for role in [
        PolicyRole::Anonymous,
        PolicyRole::Viewer,
        PolicyRole::Member,
        PolicyRole::Admin,
        PolicyRole::SuperAdmin,
    ] {
        assert!(
            MATRIX.iter().any(|r| r.role == role),
            "role {:?} has no policy row",
            role
        );
    }
}

#[test]
fn tenant_in_scope_rejects_cross_tenant_and_missing_scope() {
    assert!(tenant_in_scope(
        Some(org_a()),
        Some(branch_a()),
        Some(org_a()),
        Some(branch_a())
    ));
    assert!(tenant_in_scope(Some(org_a()), None, Some(org_a()), None));
    assert!(!tenant_in_scope(
        Some(org_a()),
        Some(branch_a()),
        Some(org_b()),
        Some(branch_a())
    ));
    assert!(!tenant_in_scope(
        Some(org_a()),
        Some(branch_a()),
        Some(org_a()),
        Some(branch_b())
    ));
    assert!(!tenant_in_scope(
        Some(org_a()),
        Some(branch_a()),
        None,
        Some(branch_a())
    ));
    assert!(!tenant_in_scope(
        Some(org_a()),
        Some(branch_a()),
        Some(org_a()),
        None
    ));
    assert!(!tenant_in_scope(None, None, Some(org_a()), None));
    assert!(!tenant_in_scope(
        Some(Uuid::nil()),
        None,
        Some(org_a()),
        None
    ));
    assert!(!tenant_in_scope(
        Some(org_a()),
        None,
        Some(Uuid::nil()),
        None
    ));
}

fn session_user(id: Uuid, role: Role) -> AuthenticatedUser {
    AuthenticatedUser::new(id, "synthetic-user".to_string()).with_role(role)
}

#[test]
fn bot_access_never_trusts_current_bot_id_from_a_request_header() {
    // A user of tenant A presents tenant B's bot id as `current_bot_id` (what
    // the old middleware did with `X-Bot-ID`). It must not be proof of access.
    let intruder = session_user(other_user(), Role::User)
        .with_organization(org_a())
        .with_current_bot(bot());

    assert_eq!(
        bot_access_allowed(&intruder, bot(), Some(org_b())),
        Decision::Deny(DenyReason::CrossOrganization)
    );
    // Same tenant: the bot is usable.
    assert_eq!(
        bot_access_allowed(&intruder, bot(), Some(org_a())),
        Decision::Allow
    );
    // Unknown bot scope fails closed.
    assert_eq!(
        bot_access_allowed(&intruder, bot(), None),
        Decision::Deny(DenyReason::MissingScope)
    );
}

#[test]
fn bot_access_accepts_a_grant_an_admin_or_the_bot_itself() {
    let granted = session_user(other_user(), Role::User)
        .with_organization(org_a())
        .with_bot_access(BotAccess::viewer(bot()));
    assert_eq!(
        bot_access_allowed(&granted, bot(), Some(org_b())),
        Decision::Allow,
        "an explicit grant crosses the org fallback"
    );

    let admin = session_user(other_user(), Role::Admin).with_organization(org_a());
    assert_eq!(
        bot_access_allowed(&admin, bot(), Some(org_b())),
        Decision::Allow
    );

    let bot_itself = AuthenticatedUser::bot_user(bot(), "synthetic-worker");
    assert_eq!(
        bot_access_allowed(&bot_itself, bot(), Some(org_b())),
        Decision::Allow
    );

    let anonymous = AuthenticatedUser::anonymous();
    assert_eq!(
        bot_access_allowed(&anonymous, bot(), Some(org_a())),
        Decision::Deny(DenyReason::MissingScope)
    );
}

#[test]
fn self_service_records_are_scoped_to_the_caller_unless_admin() {
    let user = session_user(owner(), Role::User);
    assert_eq!(self_service_user_id(&user, owner()), Ok(owner()));
    assert_eq!(
        self_service_user_id(&user, other_user()),
        Err(DenyReason::CrossUser)
    );

    let admin = session_user(owner(), Role::Admin);
    assert_eq!(self_service_user_id(&admin, other_user()), Ok(other_user()));

    let super_admin = session_user(owner(), Role::SuperAdmin);
    assert_eq!(
        self_service_user_id(&super_admin, other_user()),
        Ok(other_user())
    );

    let anonymous = AuthenticatedUser::anonymous();
    assert_eq!(
        self_service_user_id(&anonymous, other_user()),
        Err(DenyReason::Unauthenticated)
    );
}

#[test]
fn session_roles_reduce_to_policy_roles() {
    assert_eq!(
        policy_role(&AuthenticatedUser::anonymous()),
        PolicyRole::Anonymous
    );
    assert_eq!(
        policy_role(&session_user(owner(), Role::User)),
        PolicyRole::Member
    );
    assert_eq!(
        policy_role(&session_user(owner(), Role::BotViewer)),
        PolicyRole::Viewer
    );
    assert_eq!(
        policy_role(&session_user(owner(), Role::BotOperator)),
        PolicyRole::Viewer
    );
    assert_eq!(
        policy_role(&session_user(owner(), Role::Admin)),
        PolicyRole::Admin
    );
    assert_eq!(
        policy_role(&session_user(owner(), Role::SuperAdmin)),
        PolicyRole::SuperAdmin
    );
}

/// The same tenant rule protects every resource family in this wave: a project
/// record, a bot and a forwarded app domain. Cross-tenant access is denied in
/// each, and a matching scope is allowed. This keeps the families visible in
/// the one test matrix instead of three unrelated assertions.
#[test]
fn the_same_cross_tenant_rule_covers_projects_bots_and_domains() {
    let member = Principal::new(owner(), PolicyRole::Member)
        .with_org(org_a())
        .with_branch(branch_a());

    // Project / workspace resource.
    let project = ResourceScope::new(org_a(), branch_a());
    assert_eq!(
        evaluate(member, project, Operation::Detail),
        Decision::Allow
    );
    let foreign_project = ResourceScope::new(org_b(), branch_b());
    assert_eq!(
        evaluate(member, foreign_project, Operation::Detail),
        Decision::Deny(DenyReason::CrossOrganization)
    );

    // Bot scope.
    let user = session_user(owner(), Role::User).with_organization(org_a());
    assert_eq!(
        bot_access_allowed(&user, bot(), Some(org_a())),
        Decision::Allow
    );
    assert_eq!(
        bot_access_allowed(&user, bot(), Some(org_b())),
        Decision::Deny(DenyReason::CrossOrganization)
    );

    // Forward-auth domain binding.
    assert!(tenant_in_scope(
        Some(org_a()),
        Some(branch_a()),
        Some(org_a()),
        Some(branch_a())
    ));
    assert!(!tenant_in_scope(
        Some(org_a()),
        Some(branch_a()),
        Some(org_b()),
        Some(branch_a())
    ));
}

/// A denial is evaluated before the caller can write: the synthetic store below
/// stays unchanged for a cross-tenant update. Handlers place the same policy
/// check ahead of the job/event writes, so a failed authorization cannot leave
/// partial state behind.
#[test]
fn a_denied_update_leaves_the_synthetic_store_unchanged() {
    let mut store = vec!["existing"];
    let principal = Principal::new(owner(), PolicyRole::Member)
        .with_org(org_a())
        .with_branch(branch_a());
    let foreign = ResourceScope::new(org_b(), branch_b()).with_owner(owner());

    if evaluate(principal, foreign, Operation::Update).is_allowed() {
        store.push("mutated");
    }
    assert_eq!(store, vec!["existing"]);
}
