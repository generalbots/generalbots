//! #4266 — Microsoft Project (.mpp) capability and save-copy contract.
//! Reading MPP14 uses the compiled binary reader. Native writing stays
//! unavailable and unadvertised, never faked with XML or by overwriting the
//! source plan, until a Microsoft Project desktop round trip is proven.

use serde::Serialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::mpp_host::*;
use super::mpp_roundtrip::version_results_json;
use crate::types::*;

#[path = "mpp_preflight.rs"]
mod mpp_preflight;
pub use mpp_preflight::mpp_save_preflight;

/// Flipped only by a writer build with a recorded desktop round trip.
pub const MPP_NATIVE_WRITE_VERIFIED: bool = false;
pub const MPP_SUPPORTED_READ_VERSIONS: &[&str] =
    &["MPP14 (Microsoft Project 2010 and later)"];
pub const MPP_SUPPORTED_WRITE_VERSIONS: &[&str] = &[];
pub const MPP_NATIVE_WRITE_REASON: &str = "Native Microsoft Project (.mpp) writing is not available in this build. MPP14 import is supported, but a native save requires a verified Microsoft Project desktop round trip. Use Export Project XML (.xml); the original file is left untouched and no project was overwritten.";

/// Runtime gate for the verified-writer branch so the handler can wire the
/// complete save path without advertising an unverified build.
pub fn native_write_verified() -> bool {
    MPP_NATIVE_WRITE_VERIFIED
}

#[derive(Debug, Clone, Serialize)]
pub struct MppSaveAction {
    pub action: String,
    pub label: String,
    pub format: Option<String>,
    pub href: Option<String>,
    pub destructive: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MppUnsupportedField {
    pub field: String,
    pub scope: String,
    pub affected_count: usize,
    pub task_ids: Vec<Uuid>,
    pub task_links: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MppSavePreflight {
    /// Save a copy is always the default; destructive overwrite needs proven
    /// fidelity and an explicit separate confirmation path.
    pub save_mode: String,
    pub native_write_available: bool,
    pub fidelity_established: bool,
    pub destructive_overwrite_allowed: bool,
    pub source_bytes_preserved: bool,
    pub source_present: bool,
    pub unsupported_fields: Vec<MppUnsupportedField>,
    pub affected_total: usize,
    pub actions: Vec<MppSaveAction>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MppWriteError {
    pub error: &'static str,
    pub format: &'static str,
    pub read_supported: bool,
    pub write_supported: bool,
    pub message: &'static str,
    pub actions: Vec<MppSaveAction>,
}

impl MppWriteError {
    pub fn unsupported(project_id: Uuid) -> Self {
        Self {
            error: "unsupported_format",
            format: "mpp",
            read_supported: true,
            write_supported: MPP_NATIVE_WRITE_VERIFIED,
            message: MPP_NATIVE_WRITE_REASON,
            actions: save_actions(project_id),
        }
    }

    pub fn native_write_failed(project_id: Uuid) -> Self {
        Self {
            error: "native_write_failed",
            format: "mpp",
            read_supported: true,
            write_supported: false,
            message: "The licensed local MPP14 writer could not produce a native Microsoft Project file. The original file was left untouched; export Project XML instead.",
            actions: save_actions(project_id),
        }
    }

    pub fn invalid_native_container(project_id: Uuid) -> Self {
        Self {
            error: "not_native_mpp",
            format: "mpp",
            read_supported: true,
            write_supported: MPP_NATIVE_WRITE_VERIFIED,
            message: "The generated file failed independent OLE/CFB Microsoft Project container verification. A renamed XML or text file, a changed extension alone, or a container without Microsoft Project streams is not accepted as a native .mpp copy. The original file was left untouched; export Project XML instead.",
            actions: save_actions(project_id),
        }
    }
}

fn save_actions(project_id: Uuid) -> Vec<MppSaveAction> {
    vec![
        MppSaveAction {
            action: "export_xml".to_string(),
            label: "Export Project XML".to_string(),
            format: Some("xml".to_string()),
            href: Some(format!("/api/projects/{project_id}/export?format=xml")),
            destructive: false,
        },
        MppSaveAction {
            action: "cancel".to_string(),
            label: "Cancel".to_string(),
            format: None,
            href: None,
            destructive: false,
        },
    ]
}

/// P08 — capability-driven wording for Project agent replies and export actions.
/// Never claim an edited `.mpp` was saved while native write is unverified.
pub fn export_action_wording_for(native_write_verified: bool) -> &'static str {
    if native_write_verified {
        "The editable internal project plan is saved in Project. Native Microsoft Project (.mpp) write is verified for this build; save a .mpp copy through the verified writer. Export a Project XML (.xml) copy or a regenerated Project XML copy when needed."
    } else {
        "The editable internal project plan is saved in Project. Native Microsoft Project (.mpp) write is disabled in this build, so no edited .mpp file was saved. Export a Project XML (.xml) copy; use the byte-preserving XML copy when available, otherwise export a regenerated Project XML copy."
    }
}

/// Current-build wording derived from the verified native-writer capability.
pub fn export_action_wording() -> String {
    export_action_wording_for(
        MPP_NATIVE_WRITE_VERIFIED && !MPP_SUPPORTED_WRITE_VERSIONS.is_empty(),
    )
    .to_string()
}

/// Capability manifest exposed to the UI and API clients. Read, native write
/// and Project XML are separate entries, each tied to the tested build.
pub fn capabilities_json() -> Value {
    let build = env!("CARGO_PKG_VERSION");
    json!({
        "build": build,
        "agent_wording": export_action_wording(),
        "import": {
            "mpp": {
                "format": "mpp",
                "read": true,
                "write": false,
                "content_type": "application/vnd.ms-project",
                "extension": "mpp",
                "versions": MPP_SUPPORTED_READ_VERSIONS,
                "tested_build": build
            },
            "xml": {
                "format": "xml",
                "read": true,
                "write": true,
                "content_type": "application/xml",
                "extension": "xml",
                "tested_build": build
            }
        },
        "export": {
            "xml": {
                "format": "xml",
                "read": true,
                "write": true,
                "content_type": "application/xml; charset=utf-8",
                "extension": "xml",
                "tested_build": build
            },
            "mpp": {
                "format": "mpp",
                "read": true,
                "write": MPP_NATIVE_WRITE_VERIFIED,
                "write_verified": MPP_NATIVE_WRITE_VERIFIED,
                "content_type": "application/vnd.ms-project",
                "extension": "mpp",
                "read_versions": MPP_SUPPORTED_READ_VERSIONS,
                "write_versions": MPP_SUPPORTED_WRITE_VERSIONS,
                "unverified_write_versions": MPP_UNVERIFIED_WRITE_VERSIONS,
                "version_results": version_results_json(),
                "host_requirements": host_support_json(),
                "verification_checks": MPP_DESKTOP_ROUND_TRIP_CHECKS,
                "verified_round_trips": [],
                "tested_build": build,
                "note": MPP_NATIVE_WRITE_REASON
            },
            "csv": {
                "format": "csv",
                "read": true,
                "write": true,
                "content_type": "text/csv; charset=utf-8",
                "extension": "csv",
                "tested_build": build
            },
            "json": {
                "format": "json",
                "read": true,
                "write": true,
                "content_type": "application/json; charset=utf-8",
                "extension": "json",
                "tested_build": build
            },
            "original": {
                "format": "original",
                "read": true,
                "write": false,
                "write_verified": false,
                "download": true,
                "supported": true,
                "retained_source_required": true,
                "available": "when_retained",
                "route": "/api/projects/{project_id}/export?format=original",
                "info_route": "/api/projects/{project_id}/export?format=original-info",
                "tested_build": build,
                "note": "format=original returns the exact retained uploaded source bytes with its original filename and disposition only when source retention is available for the project. It never writes or relabels an edited MPP; use format=xml for the regenerated editable Project XML copy."
            },
            "preserved": {
                "format": "preserved",
                "read": true,
                "write": false,
                "byte_preserving": true,
                "available": "when_preserved_candidate_matches_revision",
                "source_retention_required": true,
                "requires_byte_preserving_edit": true,
                "route": "/api/projects/{project_id}/export?format=preserved",
                "regenerated_fallback_format": "xml",
                "tested_build": build,
                "note": "format=preserved returns the retained Project XML candidate after byte-preserving single-task rename patches, only when it matches the current project revision. MPP/CSV/JSON sources and stale or corrupt candidates are refused; format=xml remains the explicitly regenerated fallback."
            }
        },
        "source_retention": {
            "retained_on_import": true,
            "retained_on_revision_apply": true,
            "bound_to": ["project_id", "organization_id", "revision"],
            "integrity": "byte_length_and_fnv1a_checksum",
            "download_format": "original",
            "requires_project_access": true,
            "byte_preserving_task_rename": {
                "route": "/api/projects/{project_id}/tasks/{task_id}/rename-xml",
                "method": "PUT",
                "requires": [
                    "retained_ms_project_xml_source",
                    "matching_project_revision",
                    "task_source_uid",
                    "single_matching_task_name_span"
                ],
                "preserves": "all_source_bytes_except_single_task_name_span",
                "refuses": [
                    "mpp_or_non_xml",
                    "missing_source",
                    "stale_source",
                    "missing_task_source_uid",
                    "ambiguous_task_uid",
                    "ambiguous_name_node",
                    "current_name_mismatch",
                    "malformed_source_xml"
                ],
                "preserved_download_format": "preserved",
                "regenerated_fallback_format": "xml"
            }
        },
        "writer": {
            "verified": MPP_NATIVE_WRITE_VERIFIED,
            "candidates": writer_candidates_json(),
            "host_requirements": host_support_json(),
            "verification_checks": MPP_DESKTOP_ROUND_TRIP_CHECKS,
            "version_results": version_results_json(),
            "verified_round_trips": []
        },
        "legacy_xml_consumers": {
            "requested_format": "mpp",
            "result": "unsupported_format",
            "explicit_format": "xml",
            "versioned_alias": "mpp-legacy-xml",
            "deprecated": true,
            "note": "The old format=mpp XML fallback is removed; use format=xml or the versioned mpp-legacy-xml transition alias."
        }
    })
}

/// Refuse a destructive overwrite whenever native fidelity is not proven.
pub fn ensure_destructive_overwrite_allowed(preflight: &MppSavePreflight) -> Result<(), String> {
    if preflight.destructive_overwrite_allowed
        && preflight.fidelity_established
        && preflight.source_bytes_preserved
    {
        Ok(())
    } else {
        Err("Destructive overwrite refused: native Microsoft Project save fidelity could not be established. Save a copy or export Project XML instead; the original file was left untouched.".to_string())
    }
}

/// Native `.mpp` write entry point. It never returns XML bytes or the original
/// bytes disguised with an `.mpp` suffix.
pub fn export_mpp_copy(
    project_id: Uuid,
    project: &Project,
    tasks: &[ProjectTask],
    resources: &[Resource],
    assignments: &[ResourceAssignment],
) -> Result<Vec<u8>, MppWriteError> {
    if !MPP_NATIVE_WRITE_VERIFIED {
        return Err(MppWriteError::unsupported(project_id));
    }
    super::mpp_writer::candidate_copy(project, tasks, resources, assignments)
        .map_err(|_| MppWriteError::native_write_failed(project_id))
}

/// Whether a payload is a real OLE/CFB Microsoft Project container rather than
/// XML or text renamed to `.mpp`.
pub fn is_native_mpp_payload(bytes: &[u8]) -> bool {
    bytes.len() >= 512
        && bytes.get(..8) == Some(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1])
}

/// Validate a would-be native copy before it is offered to a client. A changed
/// extension, XML/text payload or byte-for-byte return of the original after
/// edits fails acceptance and leaves the source untouched.
pub fn validate_mpp_copy_output(
    project_id: Uuid,
    original_bytes: Option<&[u8]>,
    generated_bytes: &[u8],
    source_modified: bool,
) -> Result<(), MppWriteError> {
    if !is_native_mpp_payload(generated_bytes) {
        return Err(MppWriteError {
            error: "not_native_mpp",
            format: "mpp",
            read_supported: true,
            write_supported: MPP_NATIVE_WRITE_VERIFIED,
            message: "The generated file is not a native Microsoft Project OLE/CFB container. A renamed XML or text file, or a changed extension alone, is not accepted as a native .mpp copy. The original file was left untouched; export Project XML instead.",
            actions: save_actions(project_id),
        });
    }
    if source_modified {
        if let Some(original) = original_bytes {
            if original == generated_bytes {
                return Err(MppWriteError {
                    error: "unchanged_source_bytes",
                    format: "mpp",
                    read_supported: true,
                    write_supported: MPP_NATIVE_WRITE_VERIFIED,
                    message: "The generated .mpp copy is byte-for-byte identical to the original after edits, so no native save was produced. The original file was left untouched; export Project XML instead.",
                    actions: save_actions(project_id),
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "mpp_tests.rs"]
mod tests;
