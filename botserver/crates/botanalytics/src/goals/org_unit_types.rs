//! Wire and storage types of the organization-unit registry (#3251).
//!
//! The unit kind is the only closed vocabulary here: `company` → `department` →
//! `team`. A stored row and a membership row are plain Diesel models; the
//! request payloads keep the kind/role as strings so the handler can answer the
//! typed `org_unit_invalid` refusal instead of serde's opaque prose.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrgUnitKind {
    Company,
    Department,
    Team,
}

impl OrgUnitKind {
    pub(crate) fn parse(value: &str) -> Result<Self, GoalsError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "company" => Ok(Self::Company),
            "department" => Ok(Self::Department),
            "team" => Ok(Self::Team),
            _ => Err(GoalsError::OrgUnitInvalid {
                reason: "unknown_kind",
                field: "kind",
            }),
        }
    }

    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Company => "company",
            Self::Department => "department",
            Self::Team => "team",
        }
    }

    pub(crate) fn rank(&self) -> u8 {
        match self {
            Self::Company => 0,
            Self::Department => 1,
            Self::Team => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrgUnitMemberRole {
    Lead,
    Member,
}

impl OrgUnitMemberRole {
    pub(crate) fn parse(value: &str) -> Result<Self, GoalsError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "lead" => Ok(Self::Lead),
            "member" => Ok(Self::Member),
            _ => Err(GoalsError::OrgUnitInvalid {
                reason: "unknown_role",
                field: "role",
            }),
        }
    }

    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Lead => "lead",
            Self::Member => "member",
        }
    }
}

#[derive(Debug, Clone, Queryable, Selectable, Insertable)]
#[diesel(table_name = okr_org_units)]
pub struct OrgUnitRecord {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub kind: String,
    pub name: String,
    pub slug: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Queryable, Selectable, Insertable)]
#[diesel(table_name = okr_org_unit_members)]
pub struct OrgUnitMemberRecord {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub unit_id: Uuid,
    pub user_id: Uuid,
    pub role: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// One unit as the API returns it. `kind` is the validated enum, not the stored
/// text, so a client never has to parse a label the registry does not know.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrgUnit {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub kind: OrgUnitKind,
    pub name: String,
    pub slug: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl OrgUnit {
    pub(crate) fn from_record(record: OrgUnitRecord) -> Result<Self, GoalsError> {
        Ok(Self {
            id: record.id,
            org_id: record.org_id,
            branch_id: record.branch_id,
            parent_id: record.parent_id,
            kind: OrgUnitKind::parse(&record.kind)?,
            name: record.name,
            slug: record.slug,
            created_at: record.created_at,
            updated_at: record.updated_at,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrgUnitMember {
    pub id: Uuid,
    pub unit_id: Uuid,
    pub user_id: Uuid,
    pub role: OrgUnitMemberRole,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl OrgUnitMember {
    pub(crate) fn from_record(record: OrgUnitMemberRecord) -> Result<Self, GoalsError> {
        Ok(Self {
            id: record.id,
            unit_id: record.unit_id,
            user_id: record.user_id,
            role: OrgUnitMemberRole::parse(&record.role)?,
            created_at: record.created_at,
            updated_at: record.updated_at,
        })
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OrgUnitQuery {
    /// Filter by kind; an unknown label is the typed `unknown_kind` refusal.
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub parent_id: Option<Uuid>,
}

impl OrgUnitQuery {
    pub(crate) fn kind(&self) -> Result<Option<OrgUnitKind>, GoalsError> {
        self.kind.as_deref().map(OrgUnitKind::parse).transpose()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateOrgUnitRequest {
    pub kind: String,
    pub name: String,
    pub slug: Option<String>,
    #[serde(default)]
    pub parent_id: Option<Uuid>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct UpdateOrgUnitRequest {
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub slug: Option<String>,
    /// Ignored for a company unit, required for a department/team when it is
    /// moved under a different parent.
    #[serde(default)]
    pub parent_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SetMemberRequest {
    pub role: String,
}
