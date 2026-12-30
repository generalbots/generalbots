pub(crate) use std::collections::HashMap;
pub(crate) use std::sync::Arc;
pub(crate) use tokio::sync::RwLock;
pub(crate) use uuid::Uuid;
pub(crate) use chrono::Utc;
pub(crate) use diesel::prelude::*;
pub(crate) use log::warn;
pub(crate) use serde::{Deserialize, Serialize};
pub(crate) use crate::import::ImportResult;
pub(crate) use crate::retained_source::*;
pub(crate) use crate::task_xml_rename::*;
pub(crate) use crate::types::*;

/// Postgres pool shared by every persistence operation. Kept as a concrete
/// diesel type (not botcore's alias) so this leaf crate stays decoupled.
pub use botlib::db_pool::DbPool;

/// Full tenant snapshot: one org's projects and everything hanging off them.
/// Serialized to a single JSONB row keyed by org_id in `project_snapshots`.
#[derive(Serialize, Deserialize, Default)]
struct OrgSnapshot {
    #[serde(default)]
    revision: u64,
    projects: Vec<Project>,
    tasks: Vec<ProjectTask>,
    resources: Vec<Resource>,
    assignments: Vec<ResourceAssignment>,
    /// P01 — exact uploaded source bytes retained with the snapshot so an
    /// authorized original-byte download survives restart and tenant reload.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    retained_sources: Vec<RetainedProjectSource>,
}

/// Why a project mutation was refused. Every variant is surfaced to the
/// caller; none of them can leave uncommitted rows published in memory.
#[derive(Debug, Clone)]
pub enum ProjectStoreError {
    NotFound,
    Conflict {
        project_id: Uuid,
        expected: u64,
        actual: u64,
    },
    /// The organization snapshot write lost a race with a newer snapshot.
    /// Kept separate from a per-project revision conflict so both compare
    /// revisions accurately and roll back atomically.
    StaleSnapshot {
        org_id: Uuid,
        attempted: u64,
        actual: u64,
    },
    /// Serialization, SQL or worker failure. Nothing was committed.
    Storage(String),
    /// Connection/pool outage: the storage was unavailable before commit.
    /// Clients may retry the idempotent operation when this is returned.
    TransientStorage(String),
    /// P05 — a missing predecessor, self-link or dependency cycle blocks the
    /// proposed edge; nothing was committed.
    InvalidDependency(String),
    /// P03 — byte-preserving Project XML task rename was refused before write.
    TaskXmlRename(TaskXmlRenameRefusal),
    /// P06 — unknown resource unit scaling version refused before write.
    InvalidResourceUnits(String),
    /// P07 — a revision apply/restore requires the expected current base
    /// revision; missing base revisions are refused before any write.
    BaseRevisionRequired,
}

impl From<diesel::result::Error> for ProjectStoreError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Storage(format!("sql error: {error}"))
    }
}

impl std::fmt::Display for ProjectStoreError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(formatter, "project not found"),
            Self::Conflict { project_id, expected, actual } => write!(
                formatter,
                "stale project revision for {project_id}: expected {expected}, actual {actual}"
            ),
            Self::StaleSnapshot { org_id, attempted, actual } => write!(
                formatter,
                "stale project snapshot for organization {org_id}: attempted {attempted}, actual {actual}"
            ),
            Self::Storage(message) => write!(formatter, "project storage failed: {message}"),
            Self::TransientStorage(message) => {
                write!(formatter, "project transient storage failed: {message}")
            }
            Self::InvalidDependency(message) => write!(formatter, "{message}"),
            Self::TaskXmlRename(refusal) => write!(formatter, "{refusal}"),
            Self::InvalidResourceUnits(message) => write!(formatter, "{message}"),
            Self::BaseRevisionRequired => write!(
                formatter,
                "base_revision is required for this project mutation"
            ),
        }
    }
}

pub struct ProjectService {
    pub(crate) projects: Arc<RwLock<HashMap<Uuid, Project>>>,
    pub(crate) tasks: Arc<RwLock<HashMap<Uuid, ProjectTask>>>,
    pub(crate) resources: Arc<RwLock<HashMap<Uuid, Resource>>>,
    pub(crate) assignments: Arc<RwLock<HashMap<Uuid, ResourceAssignment>>>,
    pub(crate) retained_sources: Arc<RwLock<HashMap<Uuid, RetainedProjectSource>>>,
    pool: Option<DbPool>,
    pub(crate) commit_gate: Arc<tokio::sync::Mutex<()>>,
    pub(crate) org_revisions: Arc<RwLock<HashMap<Uuid, u64>>>,
    #[cfg(test)]
    pub(crate) test_store: Option<Arc<test_store::TestSnapshotStore>>,
}

impl ProjectService {
    /// Whether this service has a durable database store. An in-memory
    /// service is transient by construction and must not be described as
    /// durable by callers; mutations still stage atomically in memory.
    #[must_use]
    pub fn is_durable(&self) -> bool {
        self.pool.is_some()
    }

    /// P01 — retrieve a retained source only when it is bound to both the
    /// project and the caller's tenant organization.
    pub async fn authorized_retained_source(
        &self,
        project_id: Uuid,
        organization_id: Uuid,
    ) -> Option<RetainedProjectSource> {
        self.retained_sources
            .read()
            .await
            .get(&project_id)
            .filter(|record| record.bound_to(project_id, organization_id))
            .cloned()
    }

    /// P01 — retained source existence without exposing bytes to callers.
    pub async fn retained_source(&self, project_id: Uuid) -> Option<RetainedProjectSource> {
        self.retained_sources
            .read()
            .await
            .get(&project_id)
            .cloned()
    }
}

mod with_pool;
mod snapshot_json;
pub(crate) mod publish_merge;
#[cfg(test)]
pub(crate) mod test_store;
#[cfg(test)]
mod durability_test_support;
#[cfg(test)]
mod durability_failure_tests;
#[cfg(test)]
mod durability_concurrency_tests;
#[cfg(test)]
mod durability_large_plan_tests;
#[cfg(test)]
#[cfg(test)]
mod durability_revision_tests;
#[cfg(test)]
mod durability_retained_source_tests;
#[cfg(test)]
mod durability_task_xml_rename_tests;
#[cfg(test)]
mod resource_management_tests;
mod add_dependency;
mod durable;
mod project_service;
mod timeclock;
#[cfg(test)]
mod timeclock_tests;
#[cfg(test)]
mod timeclock_validation_tests;
mod tracking;

pub use timeclock::TimeclockApplyOutcome;
mod acceleration;
pub use publish_merge::{
    merge_published_items, register_live_service, sync_registered_services_from_db,
    PublishedMergeOutcome,
};
pub use tracking::TrackingServiceError;
