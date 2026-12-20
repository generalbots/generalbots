//! Hierarchy rules for objectives (#3251).
//!
//! Four levels — company → department → team → individual — with one typed
//! contract, enforced in Rust and mirrored by a database check:
//!
//! * **level ↔ unit** — a company objective carries no unit, a department
//!   objective names its department and no team, a team objective names both
//!   its department and its team, an individual objective may carry the units
//!   as context. A mismatch is `422 illegal_hierarchy` (`unit_required` /
//!   `unit_not_allowed`), never a silent correction.
//! * **alignment** — a company objective may align from any level; a
//!   department objective only from its own department, team or individuals; a
//!   team objective only from its own team or its individuals; an individual
//!   objective only from its own owner's individual objectives. Everything
//!   else is `cross_level` / `cross_department` / `cross_team` / `cross_owner`.
//!
//! Both rules are pure functions so they can be asserted without a database,
//! and every refusal carries the machine reason plus the two objective ids.
//! Reads (`filters`, `group_forest_by_level`) are pure too: the SQL only
//! narrows rows, the shape is decided here.

use super::*;

/// The requested level is not one of the four documented ones.
#[cfg(test)]
pub(crate) const REASON_UNKNOWN_LEVEL: &str = "unknown_level";
/// A department/team objective is missing the unit it belongs to.
pub(crate) const REASON_UNIT_REQUIRED: &str = "unit_required";
/// A company objective (or a department objective) carries a unit it cannot.
pub(crate) const REASON_UNIT_NOT_ALLOWED: &str = "unit_not_allowed";
/// An objective would become its own parent.
pub(crate) const REASON_SELF_PARENT: &str = "self_parent";
/// The child's level is below/above what the parent allows.
pub(crate) const REASON_CROSS_LEVEL: &str = "cross_level";
/// The child belongs to another department than the parent it aligns to.
pub(crate) const REASON_CROSS_DEPARTMENT: &str = "cross_department";
/// The child belongs to another team than the parent it aligns to.
pub(crate) const REASON_CROSS_TEAM: &str = "cross_team";
/// An individual child belongs to another owner than its individual parent.
pub(crate) const REASON_CROSS_OWNER: &str = "cross_owner";
/// The parent objective belongs to another organization/branch.
pub(crate) const REASON_PARENT_WORKSPACE: &str = "parent_workspace";

/// Query parameters shared by the two alignment reads and by the list.
///
/// `level` stays a `String` here so an unknown label reaches
/// [`HierarchyLevel::parse`] and becomes the typed `unknown_level` refusal,
/// instead of an opaque axum rejection.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct HierarchyQuery {
    pub level: Option<String>,
    pub department_id: Option<Uuid>,
    pub team_id: Option<Uuid>,
}

/// A stored (or about-to-be-stored) objective reduced to the fields the
/// hierarchy rules need.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HierarchyTarget {
    pub id: Uuid,
    pub level: HierarchyLevel,
    pub department_id: Option<Uuid>,
    pub team_id: Option<Uuid>,
    pub owner_id: Uuid,
}

impl HierarchyTarget {
    pub(crate) fn new(
        id: Uuid,
        level: HierarchyLevel,
        department_id: Option<Uuid>,
        team_id: Option<Uuid>,
        owner_id: Uuid,
    ) -> Self {
        Self {
            id,
            level,
            department_id,
            team_id,
            owner_id,
        }
    }
}

/// The level → unit contract. Company owns no unit; department owns a
/// department; team owns a department *and* a team, because the alignment rule
/// "a department only from its own department/team/individual" needs the team's
/// department to be decidable.
pub(crate) fn validate_level_units(
    level: HierarchyLevel,
    department_id: Option<Uuid>,
    team_id: Option<Uuid>,
    objective_id: Option<Uuid>,
) -> Result<(), GoalsError> {
    let refuse = |reason: &'static str| {
        Err(GoalsError::IllegalHierarchy {
            reason,
            objective_id,
            parent_id: None,
        })
    };
    match level {
        HierarchyLevel::Company => {
            if department_id.is_some() || team_id.is_some() {
                return refuse(REASON_UNIT_NOT_ALLOWED);
            }
            Ok(())
        }
        HierarchyLevel::Department => {
            if department_id.is_none() {
                return refuse(REASON_UNIT_REQUIRED);
            }
            if team_id.is_some() {
                return refuse(REASON_UNIT_NOT_ALLOWED);
            }
            Ok(())
        }
        HierarchyLevel::Team => {
            if department_id.is_none() || team_id.is_none() {
                return refuse(REASON_UNIT_REQUIRED);
            }
            Ok(())
        }
        // An individual objective is owner-based and may carry its department
        // and team as context; the alignment rule still checks them.
        HierarchyLevel::Individual => Ok(()),
    }
}

/// Whether `child` may align to `parent` (the edge child → parent). The parent's
/// level decides which levels and which unit scope it accepts.
pub(crate) fn check_alignment(
    parent: &HierarchyTarget,
    child: &HierarchyTarget,
) -> Result<(), GoalsError> {
    let refuse = |reason: &'static str| {
        Err(GoalsError::IllegalHierarchy {
            reason,
            objective_id: Some(child.id),
            parent_id: Some(parent.id),
        })
    };
    if parent.id == child.id {
        return refuse(REASON_SELF_PARENT);
    }
    match parent.level {
        // "A company objective may align from any level."
        HierarchyLevel::Company => Ok(()),
        HierarchyLevel::Department => {
            if matches!(child.level, HierarchyLevel::Company) {
                return refuse(REASON_CROSS_LEVEL);
            }
            match (parent.department_id, child.department_id) {
                (Some(parent_department), Some(child_department))
                    if parent_department == child_department =>
                {
                    Ok(())
                }
                _ => refuse(REASON_CROSS_DEPARTMENT),
            }
        }
        HierarchyLevel::Team => {
            if matches!(
                child.level,
                HierarchyLevel::Company | HierarchyLevel::Department
            ) {
                return refuse(REASON_CROSS_LEVEL);
            }
            match (parent.team_id, child.team_id) {
                (Some(parent_team), Some(child_team)) if parent_team == child_team => Ok(()),
                _ => refuse(REASON_CROSS_TEAM),
            }
        }
        HierarchyLevel::Individual => {
            if child.level != HierarchyLevel::Individual {
                return refuse(REASON_CROSS_LEVEL);
            }
            if parent.owner_id != child.owner_id {
                return refuse(REASON_CROSS_OWNER);
            }
            Ok(())
        }
    }
}

/// The validated filter of a list or alignment read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct HierarchyFilter {
    pub level: Option<HierarchyLevel>,
    pub department_id: Option<Uuid>,
    pub team_id: Option<Uuid>,
}

impl HierarchyFilter {
    /// Parse the query parameters strictly: an unknown level is the typed
    /// `unknown_level` refusal, not an empty result.
    pub(crate) fn from_query(query: &HierarchyQuery) -> Result<Self, GoalsError> {
        let level = match query.level.as_deref() {
            Some(value) => Some(HierarchyLevel::parse(value)?),
            None => None,
        };
        Ok(Self {
            level,
            department_id: query.department_id,
            team_id: query.team_id,
        })
    }

    /// The stored `level` text for the SQL filter (`None` = every level).
    pub(crate) fn level_text(&self) -> Option<String> {
        self.level.map(|level| level.as_str().to_string())
    }
}

/// Split the alignment forest by the level of each root.
///
/// A root is an objective with no parent inside the fetched set, so a unit
/// filter naturally promotes matching descendants whose parent was filtered out.
/// The four groups are always returned in company → department → team →
/// individual order; the nesting and the weighted rollup inside each root are
/// already done by [`build_alignment_forest`].
pub(crate) fn group_forest_by_level(forest: Vec<AlignmentNode>) -> AlignmentHierarchy {
    let mut company = Vec::new();
    let mut department = Vec::new();
    let mut team = Vec::new();
    let mut individual = Vec::new();
    for node in forest {
        match node.objective.level {
            HierarchyLevel::Company => company.push(node),
            HierarchyLevel::Department => department.push(node),
            HierarchyLevel::Team => team.push(node),
            HierarchyLevel::Individual => individual.push(node),
        }
    }
    AlignmentHierarchy {
        levels: vec![
            AlignmentLevelGroup {
                level: HierarchyLevel::Company,
                objectives: company,
            },
            AlignmentLevelGroup {
                level: HierarchyLevel::Department,
                objectives: department,
            },
            AlignmentLevelGroup {
                level: HierarchyLevel::Team,
                objectives: team,
            },
            AlignmentLevelGroup {
                level: HierarchyLevel::Individual,
                objectives: individual,
            },
        ],
    }
}

#[cfg(test)]
#[path = "hierarchy_tests.rs"]
mod hierarchy_tests;
