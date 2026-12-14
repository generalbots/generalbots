use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::types::{AuthorizingFunction, RemovalTarget, RoleClass};

/// One role class mapped to its authorizing function and removal obligations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleClassPolicy {
    pub role_class: RoleClass,
    pub authorizing_function: AuthorizingFunction,
    /// Description of the record that must exist, for example an onboarding
    /// ticket or a security approval. The description is a control statement,
    /// not a place to store the record itself.
    pub approval_evidence: String,
    pub review_interval_days: i64,
    pub removal_targets: Vec<RemovalTarget>,
    pub independent_reviewer_required: bool,
    pub accountable_owner_required: bool,
}

/// The approved mapping for every role class. Missing classes are treated as
/// unmapped by [`super::assess_sample`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LifecycleControlMap {
    pub policies: BTreeMap<RoleClass, RoleClassPolicy>,
}

impl LifecycleControlMap {
    pub fn with_policy(mut self, policy: RoleClassPolicy) -> Self {
        self.policies.insert(policy.role_class, policy);
        self
    }
}

/// The default control map. Intervals follow a common assurance cadence:
/// standard annual, privileged quarterly, emergency monthly and nonhuman
/// every six months.
pub fn default_control_map() -> LifecycleControlMap {
    LifecycleControlMap::default()
        .with_policy(RoleClassPolicy {
            role_class: RoleClass::Standard,
            authorizing_function: AuthorizingFunction::LineManager,
            approval_evidence: "onboarding or transfer record approved by the line manager"
                .to_string(),
            review_interval_days: 365,
            removal_targets: vec![
                RemovalTarget::ApplicationAccess,
                RemovalTarget::WorkspaceMembership,
                RemovalTarget::IntegrationGrant,
            ],
            independent_reviewer_required: false,
            accountable_owner_required: true,
        })
        .with_policy(RoleClassPolicy {
            role_class: RoleClass::Privileged,
            authorizing_function: AuthorizingFunction::SecurityFunction,
            approval_evidence: "security approval linked to a named role request".to_string(),
            review_interval_days: 90,
            removal_targets: vec![
                RemovalTarget::ApplicationAccess,
                RemovalTarget::WorkspaceMembership,
                RemovalTarget::IntegrationGrant,
                RemovalTarget::ActiveSession,
                RemovalTarget::ApiCredential,
            ],
            independent_reviewer_required: true,
            accountable_owner_required: true,
        })
        .with_policy(RoleClassPolicy {
            role_class: RoleClass::Emergency,
            authorizing_function: AuthorizingFunction::EmergencyController,
            approval_evidence: "break-glass approval recorded by the incident controller"
                .to_string(),
            review_interval_days: 30,
            removal_targets: vec![
                RemovalTarget::ApplicationAccess,
                RemovalTarget::WorkspaceMembership,
                RemovalTarget::IntegrationGrant,
                RemovalTarget::ActiveSession,
                RemovalTarget::ApiCredential,
            ],
            independent_reviewer_required: true,
            accountable_owner_required: true,
        })
        .with_policy(RoleClassPolicy {
            role_class: RoleClass::NonHuman,
            authorizing_function: AuthorizingFunction::SystemOwner,
            approval_evidence: "system owner registration naming the accountable role".to_string(),
            review_interval_days: 180,
            removal_targets: vec![
                RemovalTarget::ApplicationAccess,
                RemovalTarget::WorkspaceMembership,
                RemovalTarget::IntegrationGrant,
                RemovalTarget::ApiCredential,
            ],
            independent_reviewer_required: false,
            accountable_owner_required: true,
        })
}
