//! #4266 — host evaluation and verification record for native `.mpp` writing.
//!
//! A compiled MPP14 reader does not establish write support. Native writing is
//! advertised only when a licensed local writer or a Microsoft Project desktop
//! integration has produced a native file that passed a recorded round trip
//! for the same build and version. Until then every platform reports
//! `write = false` and points at Project XML export.

use serde::Serialize;
use serde_json::{json, Value};

/// Candidates evaluated for a native writer. Both stay unadvertised until a
/// verified desktop round trip is recorded.
pub const MPP_WRITER_CANDIDATES: &[&str] = &[
    "microsoft_project_desktop",
    "licensed_local_writer",
];

/// Checks that make a create/reopen desktop round trip acceptable evidence.
pub const MPP_DESKTOP_ROUND_TRIP_CHECKS: &[&str] = &[
    "create_and_reopen_in_microsoft_project_without_repair_or_conversion",
    "compare_unique_id_renamed_task_duration_signed_lag_hierarchy_shifts_assignments_actuals_baselines_custom_fields",
    "recalculate_with_matching_options_and_same_driving_path_and_finish",
    "reopen_the_native_result_in_general_bots_and_repeat",
    "independent_reader_confirms_native_ole_cfb_not_renamed_xml_or_original_bytes_after_edits",
];

/// Generations recognised by the support matrix that have no verified writer.
pub const MPP_UNVERIFIED_WRITE_VERSIONS: &[&str] = &[
    "MPP12",
    "MPP14",
    "MPP15",
    "MPP16",
    "MPP17",
    "MPP18",
    "MPP19",
];

#[derive(Debug, Clone, Copy, Serialize)]
pub struct MppHostSupport {
    pub platform: &'static str,
    pub candidate: bool,
    pub supports_native_write: bool,
    pub requirement: &'static str,
    pub behavior: &'static str,
}

/// Host requirements and current behavior on Windows, Linux and macOS.
pub const MPP_HOST_SUPPORT: &[MppHostSupport] = &[
    MppHostSupport {
        platform: "windows",
        candidate: true,
        supports_native_write: false,
        requirement: "Licensed Microsoft Project 2010 or later desktop installed on the same Windows host with COM automation enabled.",
        behavior: "Candidate only: native .mpp write stays unavailable (write=false) until this build records a create, reopen, compare and recalculate desktop round trip. Use Export Project XML (.xml); the original file is left untouched.",
    },
    MppHostSupport {
        platform: "linux",
        candidate: false,
        supports_native_write: false,
        requirement: "No supported Microsoft Project desktop integration or verified licensed local writer is available on Linux.",
        behavior: "Native .mpp write is unavailable; use Export Project XML (.xml). A read-only MPP parser cannot establish write support, and the original file is left untouched.",
    },
    MppHostSupport {
        platform: "macos",
        candidate: false,
        supports_native_write: false,
        requirement: "No supported Microsoft Project desktop integration or verified licensed local writer is available on macOS.",
        behavior: "Native .mpp write is unavailable; use Export Project XML (.xml). A read-only MPP parser cannot establish write support, and the original file is left untouched.",
    },
];

pub fn host_support_json() -> Value {
    let mut hosts = serde_json::Map::new();
    for host in MPP_HOST_SUPPORT {
        hosts.insert(
            host.platform.to_string(),
            json!({
                "platform": host.platform,
                "candidate": host.candidate,
                "supports_native_write": host.supports_native_write,
                "requirement": host.requirement,
                "behavior": host.behavior,
            }),
        );
    }
    Value::Object(hosts)
}

pub fn writer_candidates_json() -> Value {
    json!([
        {
            "id": "microsoft_project_desktop",
            "name": "Microsoft Project desktop automation",
            "licensed": false,
            "platforms": ["windows"],
            "status": "unverified",
            "advertised": false,
            "note": "Requires a licensed Microsoft Project 2010+ desktop on Windows and a recorded create/reopen/compare round trip before advertising native .mpp write."
        },
        {
            "id": "licensed_local_writer",
            "name": "Licensed local MPP writer",
            "licensed": true,
            "platforms": ["windows", "linux", "macos"],
            "status": "evaluated_unverified_desktop_round_trip",
            "advertised": false,
            "note": "Vendored Apache-2.0 alterion-mpp-parser 0.2.0 generates native MPP14 candidate bytes and passes the independent CFB reader and cold reopen in tests, but no Microsoft Project desktop round trip is recorded yet; native save remains unavailable."
        }
    ])
}

/// Facts about the host, passed explicitly so the evaluation is testable
/// offline and never probes paths or spawns processes on its own.
#[derive(Debug, Clone)]
pub struct MppHostFacts {
    pub operating_system: String,
    pub microsoft_project_installed: bool,
    pub licensed_local_writer_installed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MppWriterEvaluation {
    pub platform: String,
    pub candidate: &'static str,
    pub status: &'static str,
    pub advertised_write: bool,
    pub reason: String,
}

pub fn evaluate_mpp_writer(host: &MppHostFacts) -> MppWriterEvaluation {
    let lower = host.operating_system.to_ascii_lowercase();
    let platform = if lower.contains("windows") {
        "windows"
    } else if lower.contains("mac") || lower.contains("darwin") {
        "macos"
    } else {
        "linux"
    };

    if host.licensed_local_writer_installed {
        return MppWriterEvaluation {
            platform: platform.to_string(),
            candidate: "licensed_local_writer",
            status: "unverified_desktop_round_trip",
            advertised_write: false,
            reason: "The licensed local MPP14 writer is evaluated and produces native bytes accepted by the independent reader, but a recorded Microsoft Project desktop round trip is still required. No writer is advertised in this build; use Export Project XML (.xml).".to_string(),
        };
    }

    if platform == "windows" && host.microsoft_project_installed {
        return MppWriterEvaluation {
            platform: platform.to_string(),
            candidate: "microsoft_project_desktop",
            status: "unverified_desktop_round_trip",
            advertised_write: false,
            reason: "Microsoft Project desktop integration is a candidate on Windows, but native .mpp write stays unadvertised until this build records a create, reopen, compare and recalculate round trip. Use Export Project XML (.xml); the original file is left untouched.".to_string(),
        };
    }

    if platform == "windows" {
        return MppWriterEvaluation {
            platform: platform.to_string(),
            candidate: "microsoft_project_desktop",
            status: "missing_host_requirement",
            advertised_write: false,
            reason: "Microsoft Project 2010 or later desktop is required on Windows for the desktop integration candidate and was not detected. Use Export Project XML (.xml); the original file is left untouched.".to_string(),
        };
    }

    MppWriterEvaluation {
        platform: platform.to_string(),
        candidate: "none",
        status: "unsupported_platform",
        advertised_write: false,
        reason: format!(
            "Native Microsoft Project desktop integration is not supported on {platform}; use Export Project XML (.xml). The original file is left untouched."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_hosts_publish_unavailable_until_a_verified_round_trip_exists() {
        assert_eq!(MPP_HOST_SUPPORT.len(), 3);
        let platforms: Vec<&str> = MPP_HOST_SUPPORT.iter().map(|host| host.platform).collect();
        assert_eq!(platforms, vec!["windows", "linux", "macos"]);
        assert!(MPP_HOST_SUPPORT.iter().all(|host| !host.supports_native_write));
        assert!(!MPP_DESKTOP_ROUND_TRIP_CHECKS.is_empty());
        assert!(MPP_UNVERIFIED_WRITE_VERSIONS.contains(&"MPP14"));
    }

    #[test]
    fn desktop_integration_is_only_a_candidate_on_windows() {
        let windows = evaluate_mpp_writer(&MppHostFacts {
            operating_system: "Windows 11".to_string(),
            microsoft_project_installed: true,
            licensed_local_writer_installed: false,
        });
        assert_eq!(windows.status, "unverified_desktop_round_trip");
        assert_eq!(windows.candidate, "microsoft_project_desktop");
        assert!(!windows.advertised_write);

        let linux = evaluate_mpp_writer(&MppHostFacts {
            operating_system: "Linux".to_string(),
            microsoft_project_installed: false,
            licensed_local_writer_installed: false,
        });
        assert_eq!(linux.status, "unsupported_platform");
        assert!(!linux.advertised_write);

        let macos = evaluate_mpp_writer(&MppHostFacts {
            operating_system: "macOS 15".to_string(),
            microsoft_project_installed: false,
            licensed_local_writer_installed: false,
        });
        assert_eq!(macos.platform, "macos");
        assert!(!macos.advertised_write);
    }

    #[test]
    fn capabilities_never_advertise_native_write() {
        let candidates = writer_candidates_json();
        assert!(candidates
            .as_array()
            .map(|items| items.iter().all(|item| item["advertised"] == json!(false)))
            .unwrap_or(false));
        let hosts = host_support_json();
        for platform in ["windows", "linux", "macos"] {
            assert_eq!(hosts[platform]["supports_native_write"], json!(false));
            assert!(hosts[platform]["requirement"].is_string());
            assert!(hosts[platform]["behavior"].is_string());
        }
    }
}
