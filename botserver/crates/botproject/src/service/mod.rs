pub(crate) use std::collections::HashMap;
pub(crate) use std::sync::Arc;
pub(crate) use tokio::sync::RwLock;
pub(crate) use uuid::Uuid;
pub(crate) use chrono::Utc;
pub(crate) use diesel::prelude::*;
pub(crate) use log::warn;
pub(crate) use serde::{Deserialize, Serialize};
pub(crate) use crate::import::ImportResult;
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
}

#[derive(Debug, Clone)]
pub enum ProjectStoreError {
    NotFound,
    Conflict {
        project_id: Uuid,
        expected: u64,
        actual: u64,
    },
    Storage(String),
}

impl std::fmt::Display for ProjectStoreError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(formatter, "project not found"),
            Self::Conflict { project_id, expected, actual } => write!(
                formatter,
                "stale project revision for {project_id}: expected {expected}, actual {actual}"
            ),
            Self::Storage(message) => write!(formatter, "project storage failed: {message}"),
        }
    }
}

pub struct ProjectService {
    pub(crate) projects: Arc<RwLock<HashMap<Uuid, Project>>>,
    pub(crate) tasks: Arc<RwLock<HashMap<Uuid, ProjectTask>>>,
    pub(crate) resources: Arc<RwLock<HashMap<Uuid, Resource>>>,
    pub(crate) assignments: Arc<RwLock<HashMap<Uuid, ResourceAssignment>>>,
    pool: Option<DbPool>,
    pub(crate) commit_gate: Arc<tokio::sync::Mutex<()>>,
    pub(crate) org_revisions: Arc<RwLock<HashMap<Uuid, u64>>>,
}

mod with_pool;
mod add_dependency;
mod durable;
mod project_service;
mod tracking;
mod acceleration;
pub use tracking::TrackingServiceError;
