pub(crate) use axum::{ extract::{Extension, Multipart, Path, Query, State}, http::StatusCode, response::IntoResponse, Json, };
pub(crate) use botsecurity_auth::auth_api::types::AuthenticatedUser;
pub(crate) use chrono::Utc;
pub(crate) use serde::Deserialize;
pub(crate) use std::sync::Arc;
pub(crate) use uuid::Uuid;
pub(crate) use crate::export;
pub(crate) use crate::import::{ImportFormat, ImportOptions, ProjectImportService};
pub(crate) use crate::retained_source::*;
pub(crate) use crate::task_xml_rename::*;
pub(crate) use crate::service::{ProjectService, ProjectStoreError};
pub(crate) use crate::types::*;

type ApiError = (StatusCode, Json<serde_json::Value>);

#[derive(Deserialize)]
pub struct ExportQuery {
    pub format: Option<String>,
    #[serde(default)]
    pub slot: Option<u8>,
    #[serde(default)]
    pub baseline: Option<u8>,
    #[serde(default)]
    pub acknowledge_loss: Option<bool>,
    /// Native `.mpp` saves default to `copy`; `overwrite` is refused unless
    /// fidelity has been established, and never touches the source on failure.
    #[serde(default)]
    pub save_mode: Option<String>,
    /// Whether the project still has source bytes that must be preserved.
    #[serde(default)]
    pub source_present: Option<bool>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use botsecurity_auth::auth_api::types::Role;

    fn test_project(org: Uuid) -> Project {
        Project {
            id: Uuid::new_v4(),
            organization_id: org,
            name: "p".to_string(),
            description: None,
            start_date: chrono::NaiveDate::from_ymd_opt(2026, 8, 16).unwrap(),
            end_date: None,
            status: ProjectStatus::Planning,
            owner_id: Uuid::new_v4(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            settings: ProjectSettings::default(),
            status_date: None,
            revision: 0,
            baselines: Vec::new(),
            reporting_publications: Vec::new(),
            revision_rollbacks: Vec::new(),
        }
    }

    #[test]
    fn user_org_uses_organization_when_present() {
        let org = Uuid::new_v4();
        let user = AuthenticatedUser::new(Uuid::new_v4(), "tester".into()).with_organization(org);
        assert_eq!(user_org(&user), org);
    }

    #[test]
    fn user_org_falls_back_to_user_id() {
        let user = AuthenticatedUser::new(Uuid::new_v4(), "tester".into());
        assert_eq!(user_org(&user), user.user_id);
    }

    #[test]
    fn project_access_is_scoped_to_organization() {
        let org = Uuid::new_v4();
        let user = AuthenticatedUser::new(Uuid::new_v4(), "tester".into()).with_organization(org);

        // Same organization -> allowed.
        assert!(can_access_project(&user, &test_project(org)));
        // Different organization -> denied (the IDOR / cross-tenant leak guard).
        assert!(!can_access_project(&user, &test_project(Uuid::new_v4())));
    }

    #[test]
    fn admin_can_access_any_organization() {
        let admin = AuthenticatedUser::new(Uuid::new_v4(), "admin".into()).with_role(Role::Admin);
        assert!(can_access_project(&admin, &test_project(Uuid::new_v4())));
    }
}

mod forbidden;
mod get_timeline;
mod export_project;
mod import_revision;
mod tracking;
mod timeclock;
mod acceleration;
mod task_xml_rename;
mod gantt_schedule_support;
mod gantt_schedule;

#[cfg(test)]
mod export_original_tests;
#[cfg(test)]
mod export_original_mpp_tests;
#[cfg(test)]
mod import_preview_outcome_tests;
#[cfg(test)]
mod export_routes_tests;
#[cfg(test)]
mod export_units_tests;
#[cfg(test)]
mod task_xml_rename_tests;
#[cfg(test)]
mod import_revision_unresolved_tests;
#[cfg(test)]
mod tracking_baseline_tests;
#[cfg(test)]
mod timeclock_tests;
#[cfg(test)]
mod gantt_schedule_test_support;
#[cfg(test)]
#[path = "gantt_schedule_tests.rs"]
mod gantt_schedule_tests;
#[cfg(test)]
#[path = "gantt_schedule_confirm_tests.rs"]
mod gantt_schedule_confirm_tests;

pub use forbidden::*;
pub use get_timeline::*;
pub use export_project::*;
pub use import_revision::*;
pub use tracking::*;
pub use timeclock::*;
pub use acceleration::*;
pub use task_xml_rename::*;
pub use gantt_schedule::*;
