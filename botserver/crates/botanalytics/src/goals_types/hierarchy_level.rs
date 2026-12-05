//! The hierarchy level of an objective (#3251).
//!
//! The four documented levels are company → department → team → individual.
//! The level is stored on the objective (`okr_objectives.level`) and is the
//! only hierarchy fact the writes validate; the unit ids (`department_id`,
//! `team_id`) scope it. Kept in `goals_types` because the wire `Objective` and
//! `ObjectiveRecord` both carry it — the rules themselves live in
//! `goals::hierarchy`.

use super::*;

/// One level of the goals hierarchy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HierarchyLevel {
    Company,
    Department,
    Team,
    Individual,
}

impl HierarchyLevel {
    /// Strict parse for a write or a filter. An unknown label is a typed
    /// refusal (`422 illegal_hierarchy`, reason `unknown_level`) instead of a
    /// silent fallback: a request that says `division` must not create an
    /// objective at some default level.
    pub fn parse(value: &str) -> Result<Self, GoalsError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "company" => Ok(Self::Company),
            "department" => Ok(Self::Department),
            "team" => Ok(Self::Team),
            "individual" => Ok(Self::Individual),
            _ => Err(GoalsError::IllegalHierarchy {
                reason: "unknown_level",
                objective_id: None,
                parent_id: None,
            }),
        }
    }

    /// Lenient read of a stored row. The column is `NOT NULL DEFAULT
    /// 'individual'` and constrained to these four values, so the fallback only
    /// covers a row written before the constraint existed.
    pub fn from_db(value: &str) -> Self {
        Self::parse(value).unwrap_or(Self::Individual)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Company => "company",
            Self::Department => "department",
            Self::Team => "team",
            Self::Individual => "individual",
        }
    }
}

impl std::fmt::Display for HierarchyLevel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}
