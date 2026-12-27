//! P03 — authorized, durable byte-preserving rename of one Project XML task.
//!
//! The rename is performed against the retained source candidate with
//! `project_xml_patch::patch_task_name`, refuses MPP/non-XML/stale/ambiguous/
//! missing sources, and stores the patched candidate together with the task
//! and project revision in one durable commit.

use crate::project_xml_patch::PatchRefusal;
use crate::types::ProjectTask;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const PRESERVED_XML_DOWNLOAD_FORMAT: &str = "preserved";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskXmlRenameRefusal {
    EmptyName,
    UnsupportedSourceKind,
    MissingSource,
    StaleSource {
        project_revision: u64,
        source_revision: u64,
    },
    MissingTaskSourceUid,
    RetainedSourceCorrupt(String),
    Patch(PatchRefusal),
}

impl TaskXmlRenameRefusal {
    /// Stable API error code for the refusal.
    pub fn code(&self) -> &'static str {
        match self {
            Self::EmptyName => "task_name_required",
            Self::UnsupportedSourceKind | Self::MissingSource | Self::MissingTaskSourceUid => {
                "byte_preserving_rename_unavailable"
            }
            Self::StaleSource { .. } => "xml_source_stale",
            Self::RetainedSourceCorrupt(_) => "retained_source_corrupt",
            Self::Patch(refusal) => match refusal {
                PatchRefusal::UnsupportedSourceKind | PatchRefusal::MissingSource => {
                    "byte_preserving_rename_unavailable"
                }
                _ => "xml_patch_refused",
            },
        }
    }

    /// Stable machine-readable reason under the error code.
    pub fn reason(&self) -> &'static str {
        match self {
            Self::EmptyName => "empty_name",
            Self::UnsupportedSourceKind => "unsupported_source_kind",
            Self::MissingSource => "missing_source",
            Self::StaleSource { .. } => "stale_source",
            Self::MissingTaskSourceUid => "missing_task_source_uid",
            Self::RetainedSourceCorrupt(_) => "retained_source_corrupt",
            Self::Patch(refusal) => match refusal {
                PatchRefusal::UnsupportedSourceKind => "unsupported_source_kind",
                PatchRefusal::MissingSource => "missing_source",
                PatchRefusal::InvalidUtf8 | PatchRefusal::MalformedXml(_) => {
                    "malformed_source_xml"
                }
                PatchRefusal::TaskUidNotFound(_) => "task_uid_not_found",
                PatchRefusal::AmbiguousTaskUid(_) => "ambiguous_task_uid",
                PatchRefusal::AmbiguousNameNode(_) => "ambiguous_name_node",
                PatchRefusal::CurrentNameMismatch { .. } => "current_name_mismatch",
            },
        }
    }
}

impl std::fmt::Display for TaskXmlRenameRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyName => {
                write!(formatter, "A non-empty task name is required for rename.")
            }
            Self::UnsupportedSourceKind => write!(
                formatter,
                "Byte-preserving task rename requires retained Microsoft Project XML; MPP, CSV, JSON and other sources are refused."
            ),
            Self::MissingSource => write!(
                formatter,
                "No retained Project XML source exists for this project, so a byte-preserving rename cannot be produced."
            ),
            Self::StaleSource {
                project_revision,
                source_revision,
            } => write!(
                formatter,
                "The retained Project XML source is stale for this project revision (source revision {source_revision}, project revision {project_revision}); preview or reload before renaming."
            ),
            Self::MissingTaskSourceUid => write!(
                formatter,
                "This task has no source UID in the retained Project XML, so no single Task/Name span can be patched safely."
            ),
            Self::RetainedSourceCorrupt(message) => write!(
                formatter,
                "The retained Project XML failed integrity verification and was not patched: {message}"
            ),
            Self::Patch(refusal) => write!(formatter, "{refusal}"),
        }
    }
}

impl std::error::Error for TaskXmlRenameRefusal {}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskXmlRenameResult {
    pub project_id: Uuid,
    pub task: ProjectTask,
    pub revision: u64,
    pub changed: bool,
    pub escaped_name: String,
    pub source_kind: String,
    pub filename: String,
    pub source_revision: u64,
    pub source_byte_len: usize,
    pub source_checksum: String,
    pub original_upload_preserved: bool,
    pub preserved_download_format: String,
    pub preserved_download_route: String,
}
