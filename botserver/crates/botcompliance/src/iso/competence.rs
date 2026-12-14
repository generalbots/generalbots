//! Role-specific security competence (ISO 27001 7.2/7.3) and role handover.
//!
//! Competence requirements are attached to the roles a user actually holds in
//! `rbac_roles`, and are evaluated against the training records the compliance
//! API stores. A handover is only allowed when the person leaving is current,
//! the person taking over is already competent for the role, and every handover
//! item has been completed and accepted by the incoming owner.

use crate::types::{TrainingRecord, TrainingType};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::roles::{normalize_role, RoleRegistry};

const AWARENESS: &[TrainingType] = &[TrainingType::SecurityAwareness];
const AWARENESS_AND_ROLE: &[TrainingType] =
    &[TrainingType::SecurityAwareness, TrainingType::RoleSpecific];
const AWARENESS_DATA_AND_ROLE: &[TrainingType] = &[
    TrainingType::SecurityAwareness,
    TrainingType::DataProtection,
    TrainingType::RoleSpecific,
];

/// One row of the role competence matrix.
#[derive(Debug, Clone, Copy)]
pub struct RoleTrainingRule {
    pub role: &'static str,
    pub trainings: &'static [TrainingType],
    pub validity_days: i64,
}

/// Default annual validity for every requirement.
pub const ANNUAL: i64 = 365;
/// Guest accounts are reviewed more often.
pub const GUEST_VALIDITY_DAYS: i64 = 180;

/// Requirements keyed by the sealed role names from `rbac_roles`.
///
/// `global_admin` needs the widest set: it can change every setting, so
/// awareness, data protection, incident response and role-specific training are
/// all required. Read-only roles only need awareness.
pub const ROLE_TRAINING_RULES: &[RoleTrainingRule] = &[
    RoleTrainingRule {
        role: "global_admin",
        trainings: &[
            TrainingType::SecurityAwareness,
            TrainingType::DataProtection,
            TrainingType::IncidentResponse,
            TrainingType::RoleSpecific,
        ],
        validity_days: ANNUAL,
    },
    RoleTrainingRule {
        role: "billing_admin",
        trainings: AWARENESS_DATA_AND_ROLE,
        validity_days: ANNUAL,
    },
    RoleTrainingRule {
        role: "compliance_admin",
        trainings: &[
            TrainingType::SecurityAwareness,
            TrainingType::DataProtection,
            TrainingType::ComplianceOverview,
            TrainingType::RoleSpecific,
        ],
        validity_days: ANNUAL,
    },
    RoleTrainingRule {
        role: "security_admin",
        trainings: &[
            TrainingType::SecurityAwareness,
            TrainingType::IncidentResponse,
            TrainingType::RoleSpecific,
        ],
        validity_days: ANNUAL,
    },
    RoleTrainingRule {
        role: "user_admin",
        trainings: AWARENESS_DATA_AND_ROLE,
        validity_days: ANNUAL,
    },
    RoleTrainingRule {
        role: "groups_admin",
        trainings: AWARENESS_DATA_AND_ROLE,
        validity_days: ANNUAL,
    },
    RoleTrainingRule {
        role: "helpdesk_admin",
        trainings: AWARENESS_DATA_AND_ROLE,
        validity_days: ANNUAL,
    },
    RoleTrainingRule {
        role: "password_admin",
        trainings: AWARENESS_DATA_AND_ROLE,
        validity_days: ANNUAL,
    },
    RoleTrainingRule {
        role: "exchange_admin",
        trainings: AWARENESS_AND_ROLE,
        validity_days: ANNUAL,
    },
    RoleTrainingRule {
        role: "sharepoint_admin",
        trainings: AWARENESS_AND_ROLE,
        validity_days: ANNUAL,
    },
    RoleTrainingRule {
        role: "teams_admin",
        trainings: AWARENESS_AND_ROLE,
        validity_days: ANNUAL,
    },
    RoleTrainingRule {
        role: "knowledge_admin",
        trainings: &[
            TrainingType::SecurityAwareness,
            TrainingType::ComplianceOverview,
            TrainingType::RoleSpecific,
        ],
        validity_days: ANNUAL,
    },
    RoleTrainingRule {
        role: "reports_reader",
        trainings: AWARENESS,
        validity_days: ANNUAL,
    },
    RoleTrainingRule {
        role: "power_user",
        trainings: AWARENESS_AND_ROLE,
        validity_days: ANNUAL,
    },
    RoleTrainingRule {
        role: "standard_user",
        trainings: AWARENESS,
        validity_days: ANNUAL,
    },
    RoleTrainingRule {
        role: "guest_user",
        trainings: AWARENESS,
        validity_days: GUEST_VALIDITY_DAYS,
    },
    RoleTrainingRule {
        role: "viewer",
        trainings: AWARENESS,
        validity_days: ANNUAL,
    },
];

/// The fallback for a custom or unrecognised role: awareness plus the role's
/// own training. Never silently relax a custom role to the lightest profile.
fn fallback_rule() -> RoleTrainingRule {
    RoleTrainingRule {
        role: "custom",
        trainings: AWARENESS_AND_ROLE,
        validity_days: ANNUAL,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrainingRequirement {
    pub training_type: TrainingType,
    pub validity_days: i64,
}

/// Merge one rule into the requirement list, keeping the stricter validity when
/// two roles require the same training.
fn apply_rule(requirements: &mut Vec<TrainingRequirement>, rule: RoleTrainingRule) {
    for training in rule.trainings {
        if let Some(index) = requirements
            .iter()
            .position(|requirement| &requirement.training_type == training)
        {
            let existing = &mut requirements[index];
            existing.validity_days = existing.validity_days.min(rule.validity_days);
        } else {
            requirements.push(TrainingRequirement {
                training_type: training.clone(),
                validity_days: rule.validity_days,
            });
        }
    }
}

/// Union of the requirements of every role the user holds.
///
/// When the same training is required by two roles, the shorter validity wins so
/// the stricter requirement is the one enforced.
pub fn requirements_for_roles(roles: &[String]) -> Vec<TrainingRequirement> {
    let mut requirements: Vec<TrainingRequirement> = Vec::new();

    if roles.is_empty() {
        // An account with no role still needs the baseline awareness training.
        if let Some(rule) = ROLE_TRAINING_RULES
            .iter()
            .find(|rule| rule.role == "standard_user")
        {
            apply_rule(&mut requirements, *rule);
        }
        return requirements;
    }

    for role in roles {
        let normalized = normalize_role(role);
        let mut matched = false;
        for rule in ROLE_TRAINING_RULES {
            if rule.role == normalized {
                apply_rule(&mut requirements, *rule);
                matched = true;
            }
        }
        if !matched {
            apply_rule(&mut requirements, fallback_rule());
        }
    }

    requirements
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompetenceGapReason {
    Missing,
    Expired,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompetenceGap {
    pub training_type: TrainingType,
    pub reason: CompetenceGapReason,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompetenceReport {
    pub user_id: Uuid,
    pub roles: Vec<String>,
    pub required: Vec<TrainingRequirement>,
    pub gaps: Vec<CompetenceGap>,
    pub compliant: bool,
    pub checked_at: DateTime<Utc>,
}

impl CompetenceReport {
    pub fn gap_types(&self) -> Vec<TrainingType> {
        self.gaps
            .iter()
            .map(|gap| gap.training_type.clone())
            .collect()
    }
}

fn expiry(record: &TrainingRecord, validity_days: i64) -> DateTime<Utc> {
    record
        .valid_until
        .unwrap_or_else(|| record.completion_date + Duration::days(validity_days))
}

/// Evaluate the user's records against the union of their roles' requirements.
pub fn evaluate_competence(
    user_id: Uuid,
    roles: &[String],
    records: &[TrainingRecord],
    as_of: DateTime<Utc>,
) -> CompetenceReport {
    let required = requirements_for_roles(roles);
    let mut gaps = Vec::new();

    for requirement in &required {
        let latest = records
            .iter()
            .filter(|record| record.training_type == requirement.training_type)
            .max_by_key(|record| record.completion_date);

        let gap = match latest {
            None => Some(CompetenceGapReason::Missing),
            Some(record) if !record.passed => Some(CompetenceGapReason::Failed),
            Some(record) if expiry(record, requirement.validity_days) <= as_of => {
                Some(CompetenceGapReason::Expired)
            }
            Some(_) => None,
        };

        if let Some(reason) = gap {
            gaps.push(CompetenceGap {
                training_type: requirement.training_type.clone(),
                reason,
            });
        }
    }

    CompetenceReport {
        user_id,
        roles: roles.to_vec(),
        compliant: gaps.is_empty(),
        required,
        gaps,
        checked_at: as_of,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandoverItemKey {
    AccessTransferred,
    CredentialsRotated,
    OpenActionsReviewed,
    PendingCorrectiveActionsAssigned,
    DocumentationUpdated,
    ContactsIntroduced,
}

pub const HANDOVER_ITEMS: &[HandoverItemKey] = &[
    HandoverItemKey::AccessTransferred,
    HandoverItemKey::CredentialsRotated,
    HandoverItemKey::OpenActionsReviewed,
    HandoverItemKey::PendingCorrectiveActionsAssigned,
    HandoverItemKey::DocumentationUpdated,
    HandoverItemKey::ContactsIntroduced,
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandoverItem {
    pub key: HandoverItemKey,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandoverRequest {
    pub role: String,
    pub from_user_id: Uuid,
    pub to_user_id: Uuid,
    pub items: Vec<HandoverItem>,
    pub accepted_by: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandoverBlocker {
    UnknownRole(String),
    SameUser,
    IncomingNotAccepted,
    MissingItems(Vec<HandoverItemKey>),
    OutgoingNotCompetent(Vec<TrainingType>),
    IncomingNotCompetent(Vec<TrainingType>),
    OutgoingRoleMissing,
    IncomingRoleMissing,
    SubjectMismatch,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandoverDecision {
    pub allowed: bool,
    pub role: String,
    pub missing_items: Vec<HandoverItemKey>,
    pub blockers: Vec<HandoverBlocker>,
}

/// Decide whether a role can change hands.
///
/// The registry comes from `rbac_roles`, so a role that does not exist cannot
/// be handed over. Both competence reports are evaluated at handover time; a
/// stale report cannot be replayed.
pub fn evaluate_handover(
    registry: &RoleRegistry,
    request: &HandoverRequest,
    outgoing: &CompetenceReport,
    incoming: &CompetenceReport,
) -> HandoverDecision {
    let role = normalize_role(&request.role);
    let mut blockers = Vec::new();

    if !registry.contains(&role) {
        blockers.push(HandoverBlocker::UnknownRole(role.clone()));
    }
    if request.from_user_id == request.to_user_id {
        blockers.push(HandoverBlocker::SameUser);
    }
    if request.accepted_by != Some(request.to_user_id) {
        blockers.push(HandoverBlocker::IncomingNotAccepted);
    }
    if outgoing.user_id != request.from_user_id || incoming.user_id != request.to_user_id {
        blockers.push(HandoverBlocker::SubjectMismatch);
    }
    if !outgoing
        .roles
        .iter()
        .any(|held| normalize_role(held) == role)
    {
        blockers.push(HandoverBlocker::OutgoingRoleMissing);
    }
    if !incoming
        .roles
        .iter()
        .any(|held| normalize_role(held) == role)
    {
        blockers.push(HandoverBlocker::IncomingRoleMissing);
    }

    let mut missing_items = Vec::new();
    for required in HANDOVER_ITEMS {
        let done = request
            .items
            .iter()
            .any(|item| item.key == *required && item.done);
        if !done {
            missing_items.push(*required);
        }
    }
    if !missing_items.is_empty() {
        blockers.push(HandoverBlocker::MissingItems(missing_items.clone()));
    }
    if !outgoing.compliant {
        blockers.push(HandoverBlocker::OutgoingNotCompetent(outgoing.gap_types()));
    }
    if !incoming.compliant {
        blockers.push(HandoverBlocker::IncomingNotCompetent(incoming.gap_types()));
    }

    HandoverDecision {
        allowed: blockers.is_empty(),
        role,
        missing_items,
        blockers,
    }
}
