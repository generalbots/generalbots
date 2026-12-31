//! Pure rules of the organization-unit registry and of the unit-scoped RBAC and
//! visibility (#3251).
//!
//! Everything here is decided on plain data (records, an index of the branch's
//! units and the caller's memberships), so the contract is asserted without a
//! database:
//!
//! * **structure** — a company root has no parent, every other kind has a
//!   parent of a higher kind, a move/re-parent never closes a cycle, the slug is
//!   lowercase kebab-case and the name is not blank;
//! * **delete** — a unit with children or with objectives that reference it is
//!   refused, with the blocking ids in the typed 409;
//! * **write RBAC** — a company objective needs the company admin role, a
//!   department/team objective needs a lead of the unit or of an ancestor (the
//!   lead's subtree), and an individual objective stays with its owner (or a
//!   lead of its unit when it carries a context);
//! * **visibility** — `private` is owner-only, `team` is the members of the
//!   unit subtree, `organization` is every member of the workspace. A
//!   unit-less `team` objective keeps the pre-hierarchy branch-readable rule.
//!
//! Every refusal carries a machine reason ([`GoalsError::OrgUnitInvalid`],
//! [`GoalsError::OrgUnitConflict`], [`GoalsError::OrgUnitForbidden`]) so no
//! request is silently allowed or silently narrowed.

use super::*;
use std::collections::{HashMap, HashSet};

pub(crate) const REASON_NAME_REQUIRED: &str = "name_required";
pub(crate) const REASON_NAME_TOO_LONG: &str = "name_too_long";
pub(crate) const REASON_SLUG_INVALID: &str = "slug_invalid";
pub(crate) const REASON_PARENT_REQUIRED: &str = "parent_required";
pub(crate) const REASON_PARENT_NOT_ALLOWED: &str = "parent_not_allowed";
pub(crate) const REASON_PARENT_KIND: &str = "parent_kind";
pub(crate) const REASON_PARENT_MISSING: &str = "parent_missing";
pub(crate) const REASON_CYCLE: &str = "cycle";
pub(crate) const REASON_CHILD_KIND: &str = "child_kind";
pub(crate) const REASON_UNIT_NOT_FOUND: &str = "unit_not_found";
pub(crate) const REASON_UNIT_KIND: &str = "unit_kind";
pub(crate) const REASON_UNIT_DEPARTMENT: &str = "unit_department";

pub(crate) const CODE_SLUG_TAKEN: &str = "slug_taken";
pub(crate) const CODE_COMPANY_EXISTS: &str = "company_root_exists";
pub(crate) const CODE_HAS_CHILDREN: &str = "unit_has_children";
pub(crate) const CODE_HAS_OBJECTIVES: &str = "unit_has_objectives";

pub(crate) const REASON_OUTSIDE_SUBTREE: &str = "outside_unit_subtree";
pub(crate) const REASON_COMPANY_ADMIN: &str = "company_admin_required";
pub(crate) const REASON_UNIT_LEAD: &str = "unit_lead_required";

/// The unit tree of one workspace, indexed by id. Built from the rows the store
/// already loaded, so a rule never re-reads the database.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OrgUnitIndex {
    parents: HashMap<Uuid, Option<Uuid>>,
    kinds: HashMap<Uuid, OrgUnitKind>,
}

impl OrgUnitIndex {
    pub(crate) fn from_units(units: &[OrgUnitRecord]) -> Result<Self, GoalsError> {
        let mut index = Self::default();
        for unit in units {
            index.parents.insert(unit.id, unit.parent_id);
            index.kinds.insert(unit.id, OrgUnitKind::parse(&unit.kind)?);
        }
        Ok(index)
    }

    pub(crate) fn kind(&self, unit_id: Uuid) -> Option<OrgUnitKind> {
        self.kinds.get(&unit_id).copied()
    }

    pub(crate) fn parent_of(&self, unit_id: Uuid) -> Option<Uuid> {
        self.parents.get(&unit_id).copied().flatten()
    }

    /// Whether `ancestor` is `unit` itself or lies above it. A visited set makes
    /// the walk terminate even if a stored row ever closes a loop.
    pub(crate) fn is_ancestor_or_self(&self, ancestor: Uuid, unit: Uuid) -> bool {
        let mut current = Some(unit);
        let mut visited = HashSet::new();
        while let Some(candidate) = current {
            if candidate == ancestor {
                return true;
            }
            if !visited.insert(candidate) {
                return false;
            }
            current = self.parent_of(candidate);
        }
        false
    }

    /// Every unit at or below `root`, including the root itself.
    #[cfg(test)]
    pub(crate) fn subtree_of(&self, root: Uuid) -> Vec<Uuid> {
        let mut units: Vec<Uuid> = self
            .parents
            .keys()
            .copied()
            .filter(|unit| self.is_ancestor_or_self(root, *unit))
            .collect();
        units.sort_unstable();
        units
    }
}

/// Who the caller is and which units they belong to. Loaded once per request.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ActorScope {
    pub user_id: Uuid,
    pub is_admin: bool,
    pub index: OrgUnitIndex,
    /// Units where the caller holds the `lead` role.
    pub lead_units: Vec<Uuid>,
    /// Every unit where the caller is a lead or a member.
    pub member_units: Vec<Uuid>,
}

impl ActorScope {
    pub(crate) fn new(
        user_id: Uuid,
        is_admin: bool,
        index: OrgUnitIndex,
        lead_units: Vec<Uuid>,
        member_units: Vec<Uuid>,
    ) -> Self {
        Self {
            user_id,
            is_admin,
            index,
            lead_units,
            member_units,
        }
    }

    /// Units whose members may read the objective: every unit of the index that
    /// is the caller's unit or an ancestor of it.
    pub(crate) fn readable_units(&self) -> Vec<Uuid> {
        let mut units: Vec<Uuid> = self
            .index
            .parents
            .keys()
            .copied()
            .filter(|unit| self.is_member_of_subtree(*unit))
            .collect();
        units.sort_unstable();
        units
    }

    /// The caller is a member of the subtree rooted at `unit`.
    pub(crate) fn is_member_of_subtree(&self, unit: Uuid) -> bool {
        self.member_units
            .iter()
            .any(|member_unit| self.index.is_ancestor_or_self(unit, *member_unit))
    }

    /// The caller leads `unit` or one of its ancestors (their subtree).
    pub(crate) fn leads_subtree_of(&self, unit: Uuid) -> bool {
        self.lead_units
            .iter()
            .any(|lead_unit| self.index.is_ancestor_or_self(*lead_unit, unit))
    }

    /// May the caller administer the unit itself (rename, membership, delete)?
    pub(crate) fn can_administer_unit(&self, unit: Uuid) -> bool {
        self.is_admin || self.leads_subtree_of(unit)
    }
}

/// Length contract of a unit name.
pub(crate) fn validate_unit_name(name: &str) -> Result<String, GoalsError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(GoalsError::OrgUnitInvalid {
            reason: REASON_NAME_REQUIRED,
            field: "name",
        });
    }
    if name.chars().count() > 255 {
        return Err(GoalsError::OrgUnitInvalid {
            reason: REASON_NAME_TOO_LONG,
            field: "name",
        });
    }
    Ok(name.to_string())
}

/// Lowercase kebab-case slug, 2–80 characters. The database mirrors the same
/// pattern, so a slug that passes here cannot fail the insert.
pub(crate) fn validate_unit_slug(slug: &str) -> Result<String, GoalsError> {
    let slug = slug.trim().to_ascii_lowercase();
    let length = slug.chars().count();
    let valid = (2..=80).contains(&length)
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && !slug.contains("--")
        && slug.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        });
    if !valid {
        return Err(GoalsError::OrgUnitInvalid {
            reason: REASON_SLUG_INVALID,
            field: "slug",
        });
    }
    Ok(slug)
}

/// A generated slug when the caller did not name one: lowercase words joined by
/// `-`, with every other character dropped.
pub(crate) fn slug_from_name(name: &str) -> String {
    let mut slug = String::with_capacity(name.len());
    let mut last_dash = true;
    for character in name.trim().chars() {
        let lowered = character.to_ascii_lowercase();
        if lowered.is_ascii_alphanumeric() {
            slug.push(lowered);
            last_dash = false;
        } else if !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.chars().count() < 2 {
        "unit".to_string()
    } else {
        slug
    }
}

/// Kind/position contract. A company is a root; a department and a team need a
/// parent of a strictly higher kind (`above the child kind`).
pub(crate) fn validate_parent_kind(
    kind: OrgUnitKind,
    parent: Option<(Uuid, OrgUnitKind)>,
) -> Result<(), GoalsError> {
    match (kind, parent) {
        (OrgUnitKind::Company, None) => Ok(()),
        (OrgUnitKind::Company, Some(_)) => Err(GoalsError::OrgUnitInvalid {
            reason: REASON_PARENT_NOT_ALLOWED,
            field: "parent_id",
        }),
        (_, None) => Err(GoalsError::OrgUnitInvalid {
            reason: REASON_PARENT_REQUIRED,
            field: "parent_id",
        }),
        (child, Some((_, parent_kind))) if parent_kind.rank() < child.rank() => Ok(()),
        (_, Some(_)) => Err(GoalsError::OrgUnitInvalid {
            reason: REASON_PARENT_KIND,
            field: "parent_id",
        }),
    }
}

/// Whether moving `unit_id` under `parent_id` would close a loop: the candidate
/// parent is the unit itself or one of its descendants.
pub(crate) fn would_create_cycle(index: &OrgUnitIndex, unit_id: Uuid, parent_id: Uuid) -> bool {
    unit_id == parent_id || index.is_ancestor_or_self(unit_id, parent_id)
}

/// A unit delete is refused while children or objectives still reference it.
pub(crate) fn decide_unit_delete(
    children: &[Uuid],
    objective_ids: &[Uuid],
) -> Result<(), GoalsError> {
    if !children.is_empty() {
        return Err(GoalsError::OrgUnitConflict {
            reason: CODE_HAS_CHILDREN,
            blockers: children.to_vec(),
        });
    }
    if !objective_ids.is_empty() {
        return Err(GoalsError::OrgUnitConflict {
            reason: CODE_HAS_OBJECTIVES,
            blockers: objective_ids.to_vec(),
        });
    }
    Ok(())
}

/// A department/team objective must name a unit that exists in the workspace,
/// of the matching kind, and a team must sit inside the named department.
pub(crate) fn validate_unit_references(
    index: &OrgUnitIndex,
    department_id: Option<Uuid>,
    team_id: Option<Uuid>,
) -> Result<(), GoalsError> {
    if let Some(department_id) = department_id {
        match index.kind(department_id) {
            None => {
                return Err(GoalsError::OrgUnitInvalid {
                    reason: REASON_UNIT_NOT_FOUND,
                    field: "department_id",
                })
            }
            Some(OrgUnitKind::Department) => {}
            Some(_) => {
                return Err(GoalsError::OrgUnitInvalid {
                    reason: REASON_UNIT_KIND,
                    field: "department_id",
                })
            }
        }
    }
    if let Some(team_id) = team_id {
        match index.kind(team_id) {
            None => {
                return Err(GoalsError::OrgUnitInvalid {
                    reason: REASON_UNIT_NOT_FOUND,
                    field: "team_id",
                })
            }
            Some(OrgUnitKind::Team) => {}
            Some(_) => {
                return Err(GoalsError::OrgUnitInvalid {
                    reason: REASON_UNIT_KIND,
                    field: "team_id",
                })
            }
        }
        if let Some(department_id) = department_id {
            if index.is_ancestor_or_self(department_id, team_id) {
                return Ok(());
            }
            return Err(GoalsError::OrgUnitInvalid {
                reason: REASON_UNIT_DEPARTMENT,
                field: "team_id",
            });
        }
    }
    // The level → unit contract itself is validated by `hierarchy`; this rule
    // only resolves the named units.
    Ok(())
}

/// A create is allowed when the caller is an admin or a lead of the unit (its
/// subtree). An individual objective is owner-based and is not restricted here.
pub(crate) fn can_create_objective(
    scope: &ActorScope,
    level: HierarchyLevel,
    department_id: Option<Uuid>,
    team_id: Option<Uuid>,
) -> Result<(), GoalsError> {
    if scope.is_admin || level == HierarchyLevel::Individual {
        return Ok(());
    }
    if level == HierarchyLevel::Company {
        return Err(GoalsError::OrgUnitForbidden {
            reason: REASON_COMPANY_ADMIN,
        });
    }
    let unit = team_id
        .or(department_id)
        .ok_or(GoalsError::OrgUnitInvalid {
            reason: REASON_UNIT_NOT_FOUND,
            field: "department_id",
        })?;
    if scope.leads_subtree_of(unit) {
        return Ok(());
    }
    Err(GoalsError::OrgUnitForbidden {
        reason: REASON_OUTSIDE_SUBTREE,
    })
}

/// An edit/delete/archive is allowed for an admin, the objective's owner when it
/// is owner-based, or a lead of the objective's unit subtree.
pub(crate) fn can_edit_objective(
    scope: &ActorScope,
    objective: &ObjectiveRecord,
) -> Result<(), GoalsError> {
    if scope.is_admin {
        return Ok(());
    }
    let level = HierarchyLevel::from_db(&objective.level);
    let unit = objective.team_id.or(objective.department_id);
    if level == HierarchyLevel::Company {
        return Err(GoalsError::OrgUnitForbidden {
            reason: REASON_COMPANY_ADMIN,
        });
    }
    if level == HierarchyLevel::Individual {
        if objective.owner_id == scope.user_id {
            return Ok(());
        }
        if let Some(unit) = unit {
            if scope.leads_subtree_of(unit) {
                return Ok(());
            }
        }
        return Err(GoalsError::NotOwner {
            objective_id: objective.id,
        });
    }
    // The owner of a department/team objective may still edit it; a lead of its
    // unit subtree may too. Anyone else is outside the subtree.
    if objective.owner_id == scope.user_id {
        return Ok(());
    }
    match unit {
        Some(unit) if scope.leads_subtree_of(unit) => Ok(()),
        _ => Err(GoalsError::OrgUnitForbidden {
            reason: REASON_OUTSIDE_SUBTREE,
        }),
    }
}

/// The unit visibility rule. `private` stays with the owner, `team` is the
/// members of the objective's unit subtree, `organization` is the whole
/// workspace. Private is owner-only even for admins (#3037); admin oversight
/// applies only to non-private objectives. A unit-less `team` objective keeps
/// the branch-readable rule that predates the hierarchy.
pub(crate) fn objective_visible_in_scope(
    scope: &ActorScope,
    visibility: &str,
    owner_id: Uuid,
    department_id: Option<Uuid>,
    team_id: Option<Uuid>,
    viewer_ids: &[Uuid],
) -> bool {
    if viewer_ids.contains(&owner_id) {
        return true;
    }
    if visibility.eq_ignore_ascii_case("private") {
        return false;
    }
    if scope.is_admin || visibility.eq_ignore_ascii_case("organization") {
        return true;
    }
    match team_id.or(department_id) {
        None => true,
        Some(unit) => scope.is_member_of_subtree(unit),
    }
}
