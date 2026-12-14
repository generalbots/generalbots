//! #3573 — authorization for delayed work.
//!
//! A schedule is authorized when it is created, but it runs later, possibly
//! after the owner left the org, the bot moved to another branch, or the row
//! was disabled. `create_schedule`'s request guard cannot protect that future
//! execution: the scheduler fires from a background task with no caller and
//! must re-check the persisted scope against the bot it is about to drive.
//!
//! The decision is pure so every combination is unit-testable without a
//! database. `scheduler::fire_schedule` passes the persisted row and the bot's
//! current scope; a refusal disables the row and creates no run.

use uuid::Uuid;

/// Tenant/owner fields persisted on an `agent_schedules` row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DelayedWorkScope {
    pub owner_user_id: Uuid,
    pub org_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
}

impl DelayedWorkScope {
    #[must_use]
    pub fn new(owner_user_id: Uuid, org_id: Option<Uuid>, branch_id: Option<Uuid>) -> Self {
        Self {
            owner_user_id,
            org_id,
            branch_id,
        }
    }
}

/// Why a due schedule must not run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Disabled,
    MissingOwner,
    MissingOrg,
    BotMissing,
    OrgChanged,
    BranchChanged,
}

impl Refusal {
    /// Stable log token; never includes ids or payload data.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Disabled => "schedule-disabled",
            Self::MissingOwner => "schedule-owner-missing",
            Self::MissingOrg => "schedule-org-missing",
            Self::BotMissing => "schedule-bot-missing",
            Self::OrgChanged => "schedule-org-changed",
            Self::BranchChanged => "schedule-branch-changed",
        }
    }
}

/// Decides whether a due schedule may still run.
///
/// Fail closed: a disabled row, a nil owner, a row without an org, a bot that
/// no longer exists, or a bot whose org/branch no longer matches the schedule
/// all refuse. A legacy row without a branch is gated by org + owner, matching
/// the ownership predicate used by the HTTP handlers.
#[must_use]
pub fn delayed_work_is_authorized(
    enabled: bool,
    scope: DelayedWorkScope,
    bot_scope: Option<(Uuid, Uuid)>,
) -> Result<(), Refusal> {
    if !enabled {
        return Err(Refusal::Disabled);
    }
    if scope.owner_user_id.is_nil() {
        return Err(Refusal::MissingOwner);
    }
    let Some(schedule_org) = scope.org_id else {
        return Err(Refusal::MissingOrg);
    };
    let Some((bot_org, bot_branch)) = bot_scope else {
        return Err(Refusal::BotMissing);
    };
    if bot_org != schedule_org {
        return Err(Refusal::OrgChanged);
    }
    if scope.branch_id.is_some_and(|branch| branch != bot_branch) {
        return Err(Refusal::BranchChanged);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: Uuid = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);
    const ORG: Uuid = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
    const OTHER_ORG: Uuid = Uuid::from_u128(0x3333_3333_3333_3333_3333_3333_3333_3333);
    const BRANCH: Uuid = Uuid::from_u128(0x4444_4444_4444_4444_4444_4444_4444_4444);
    const OTHER_BRANCH: Uuid = Uuid::from_u128(0x5555_5555_5555_5555_5555_5555_5555_5555);

    fn scope() -> DelayedWorkScope {
        DelayedWorkScope::new(OWNER, Some(ORG), Some(BRANCH))
    }

    #[test]
    fn an_unchanged_owned_scope_may_fire() {
        assert_eq!(
            delayed_work_is_authorized(true, scope(), Some((ORG, BRANCH))),
            Ok(())
        );
    }

    #[test]
    fn a_disabled_or_orphaned_row_never_fires() {
        assert_eq!(
            delayed_work_is_authorized(false, scope(), Some((ORG, BRANCH))),
            Err(Refusal::Disabled)
        );
        assert_eq!(
            delayed_work_is_authorized(
                true,
                DelayedWorkScope::new(Uuid::nil(), Some(ORG), Some(BRANCH)),
                Some((ORG, BRANCH))
            ),
            Err(Refusal::MissingOwner)
        );
        assert_eq!(
            delayed_work_is_authorized(
                true,
                DelayedWorkScope::new(OWNER, None, Some(BRANCH)),
                Some((ORG, BRANCH))
            ),
            Err(Refusal::MissingOrg)
        );
    }

    #[test]
    fn a_deleted_bot_blocks_the_run() {
        assert_eq!(
            delayed_work_is_authorized(true, scope(), None),
            Err(Refusal::BotMissing)
        );
    }

    #[test]
    fn moving_the_bot_or_the_owner_to_another_tenant_revokes_the_schedule() {
        assert_eq!(
            delayed_work_is_authorized(true, scope(), Some((OTHER_ORG, BRANCH))),
            Err(Refusal::OrgChanged)
        );
        assert_eq!(
            delayed_work_is_authorized(true, scope(), Some((ORG, OTHER_BRANCH))),
            Err(Refusal::BranchChanged)
        );
    }

    #[test]
    fn a_legacy_row_without_a_branch_is_gated_by_org_and_owner() {
        let legacy = DelayedWorkScope::new(OWNER, Some(ORG), None);
        assert_eq!(
            delayed_work_is_authorized(true, legacy, Some((ORG, OTHER_BRANCH))),
            Ok(())
        );
        assert_eq!(
            delayed_work_is_authorized(true, legacy, Some((OTHER_ORG, BRANCH))),
            Err(Refusal::OrgChanged)
        );
    }

    #[test]
    fn refusal_codes_are_stable_and_do_not_carry_ids() {
        let codes = [
            Refusal::Disabled.code(),
            Refusal::MissingOwner.code(),
            Refusal::MissingOrg.code(),
            Refusal::BotMissing.code(),
            Refusal::OrgChanged.code(),
            Refusal::BranchChanged.code(),
        ];
        assert!(codes.iter().all(|code| code.starts_with("schedule-")));
        assert!(!codes.iter().any(|code| code.contains(&OWNER.to_string())));
    }
}
