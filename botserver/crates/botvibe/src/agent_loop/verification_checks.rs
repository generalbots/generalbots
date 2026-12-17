//! Collects concrete workspace evidence for self-verification (#4467).
//!
//! Concrete checks are evaluated before the model's prose review: the declared
//! entry must exist, a declared test command must actually have executed, and
//! a running app preview must answer HTTP. Anything that could not be run is
//! reported as `Unavailable` instead of being treated as passed.

use super::verification::{ModelReviewOutcome, VerificationCheck, VerificationReport};
use crate::types::{VibeRun, VibeState};
use sha2::{Digest, Sha256};

pub(crate) struct VerificationEvidence {
    pub(crate) entry: VerificationCheck,
    pub(crate) test_command: Option<String>,
    pub(crate) test: Option<VerificationCheck>,
    pub(crate) readiness: VerificationCheck,
}

fn bytes_value(bytes: &[u8]) -> serde_json::Value {
    serde_json::Value::Array(
        bytes
            .iter()
            .map(|byte| serde_json::Value::from(u64::from(*byte)))
            .collect(),
    )
}

fn read_manifest(project: &str, path: &str) -> Option<serde_json::Value> {
    let bytes = crate::harness::read_rel_file(project, path, 1024 * 1024).ok()?;
    Some(serde_json::json!({
        "path": path,
        "content": bytes_value(&bytes),
    }))
}

fn inspect_workspace(project: &str) -> (VerificationCheck, Option<String>, bool) {
    let paths = match crate::harness::list_rel(project, "", 4) {
        Ok(paths) => paths,
        Err(error) => {
            return (
                VerificationCheck::unavailable(
                    "entry",
                    format!("The project workspace could not be listed ({error})."),
                ),
                None,
                false,
            );
        }
    };
    let mut file_paths: Vec<String> = paths
        .into_iter()
        .filter(|path| !path.ends_with('/'))
        .collect();
    file_paths.sort();
    if file_paths.is_empty() {
        return (
            VerificationCheck::failed("entry", "The project workspace is empty; no entry point was found."),
            None,
            false,
        );
    }
    let mut files: Vec<serde_json::Value> = file_paths
        .iter()
        .map(|path| {
            serde_json::json!({
                "path": path,
                "content": bytes_value(&[]),
            })
        })
        .collect();
    for (index, candidate) in file_paths.iter().enumerate() {
        if ["package.json", "web/package.json"].contains(&candidate.as_str()) {
            if let Some(manifest) = read_manifest(project, candidate.as_str()) {
                files[index] = manifest;
            }
        }
    }
    let test_command = declared_test_command(project, &file_paths);
    let resolved = crate::vm_incus::resolve_web_entry(&files);
    if let Some(reason) = resolved.unsupported_reason {
        return (
            VerificationCheck::failed("entry", reason),
            test_command,
            false,
        );
    }
    if resolved.needs_static_fallback {
        return (
            VerificationCheck::passed(
                "entry",
                "Static workspace uses the generated static server outside the app directory.",
            ),
            test_command,
            false,
        );
    }
    if resolved.entry.is_empty()
        || !crate::vm_incus::workspace_file_present(&files, &resolved.entry)
    {
        return (
            VerificationCheck::failed(
                "entry",
                format!("The project web entry '{}' is missing from the workspace.", resolved.entry),
            ),
            test_command,
            true,
        );
    }
    let kind = if resolved.is_rust {
        "Rust"
    } else if resolved.is_python {
        "Python"
    } else {
        "Node"
    };
    (
        VerificationCheck::passed(
            "entry",
            format!("{kind} entry '{}' is present.", resolved.entry),
        ),
        test_command,
        true,
    )
}

fn declared_test_command(project: &str, paths: &[String]) -> Option<String> {
    if let Some(bytes) = crate::harness::read_rel_file(project, "package.json", 1024 * 1024).ok() {
        if let Ok(pkg) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            if pkg
                .pointer("/scripts/test")
                .and_then(|script| script.as_str())
                .is_some_and(|script| !script.trim().is_empty())
            {
                return Some("npm test".to_string());
            }
        }
    }
    if paths.iter().any(|path| path == "Cargo.toml") {
        return Some("cargo test".to_string());
    }
    if paths.iter().any(|path| path == "pyproject.toml") {
        return Some("python -m pytest".to_string());
    }
    None
}

fn test_check(run: &VibeRun, declared: Option<&str>) -> Option<VerificationCheck> {
    let latest = run
        .tool_calls
        .iter()
        .rev()
        .find(|call| call.tool_name == "test/run");
    match latest {
        Some(call) if call.skipped => Some(VerificationCheck::skipped(
            "tests",
            "test/run was skipped before execution.",
        )),
        Some(call) => match call.result.as_ref() {
            None => Some(VerificationCheck::unavailable(
                "tests",
                "test/run completed without recording a result.",
            )),
            Some(result) => {
                let skipped = result
                    .data
                    .get("skipped")
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false);
                if skipped {
                    let detail = result
                        .data
                        .get("message")
                        .or_else(|| result.data.get("reason"))
                        .and_then(|value| value.as_str())
                        .unwrap_or("No test framework detected.");
                    Some(VerificationCheck::skipped(
                        "tests",
                        format!("test/run skipped: {detail}"),
                    ))
                } else if result.success
                    && result
                        .data
                        .get("passed")
                        .and_then(|value| value.as_bool())
                        == Some(true)
                {
                    Some(VerificationCheck::passed(
                        "tests",
                        "test/run completed with passed=true.",
                    ))
                } else {
                    let failure = call
                        .recorded_failure()
                        .or_else(|| {
                            result
                                .data
                                .get("exit_code")
                                .map(|code| format!("test/run exited with code {code}"))
                        })
                        .unwrap_or_else(|| "test/run reported failure".to_string());
                    Some(VerificationCheck::failed("tests", failure))
                }
            }
        },
        None => declared.map(|command| {
            VerificationCheck::unavailable(
                "tests",
                format!("Declared test command '{command}' was not executed."),
            )
        }),
    }
}

fn preview_port_for_name(name: &str) -> u16 {
    let mut hash: u64 = 1469598103934665603;
    for byte in name.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(1099511628211);
    }
    let offset = (hash % 1000) as u16;
    let port = crate::settings::RUN_PORT_BASE.saturating_add(offset);
    if (crate::projects_api::DEV_VM_PORT_MIN..crate::projects_api::DEV_VM_PORT_MAX).contains(&port) {
        port
    } else {
        crate::settings::RUN_PORT_BASE
    }
}

async fn readiness_check(
    run: &VibeRun,
    state: &dyn VibeState,
    runtime_entry: bool,
) -> VerificationCheck {
    if !runtime_entry {
        return VerificationCheck::skipped(
            "readiness",
            "No runtime service is required for this workspace.",
        );
    }
    let Some(project_id) = run
        .config
        .project_id
        .as_deref()
        .and_then(|id| uuid::Uuid::parse_str(id).ok())
    else {
        return VerificationCheck::unavailable(
            "readiness",
            "No project VM is associated with this run; runtime readiness was not checked.",
        );
    };
    let lifecycle = crate::vm_lifecycle::VmLifecycle::new(state.db_pool().clone());
    let vm = match lifecycle.lookup(&project_id, "development") {
        Ok(vm) => vm,
        Err(_) => {
            return VerificationCheck::unavailable(
                "readiness",
                "The project VM instance is missing or unavailable; runtime readiness could not be checked.",
            );
        }
    };
    if vm.status != "running" {
        return VerificationCheck::unavailable(
            "readiness",
            format!(
                "The project VM is {}; runtime readiness could not be checked.",
                vm.status
            ),
        );
    }
    let name = run
        .config
        .project_name
        .as_deref()
        .unwrap_or(vm.project_name.as_str());
    let port = preview_port_for_name(name);
    match crate::vm_lifecycle::VmLifecycle::probe_host_preview(port) {
        Ok(()) => VerificationCheck::passed(
            "readiness",
            format!("The project preview answered HTTP on host port {port}."),
        ),
        Err(error) => VerificationCheck::failed(
            "readiness",
            format!("The project preview on host port {port} did not answer HTTP ({error})."),
        ),
    }
}

pub(crate) async fn collect_verification_evidence(
    run: &VibeRun,
    state: &dyn VibeState,
) -> VerificationEvidence {
    let (entry, test_command, runtime_entry) = match run.config.project_name.as_deref() {
        Some(project) if !project.trim().is_empty() => inspect_workspace(project),
        _ => (
            VerificationCheck::skipped(
                "entry",
                "No project workspace is configured for this run.",
            ),
            None,
            false,
        ),
    };
    let test = test_check(run, test_command.as_deref());
    let readiness = readiness_check(run, state, runtime_entry).await;
    VerificationEvidence {
        entry,
        test_command,
        test,
        readiness,
    }
}

/// Deterministic fingerprint of the latest mutating tool calls. When a failed
/// review is followed by another mutation that produces the exact same
/// fingerprint, the loop stops instead of repeating unchanged work.
pub(crate) fn workspace_verification_fingerprint(run: &VibeRun) -> String {
    let mut hasher = Sha256::new();
    for call in run.tool_calls.iter().filter(|call| call.executed()) {
        if !crate::permissions::is_mutating_tool(&call.tool_name) {
            continue;
        }
        hasher.update(call.tool_name.as_bytes());
        hasher.update([0]);
        hasher.update(call.arguments.to_string().as_bytes());
        hasher.update([0]);
        if let Some(result) = call.result.as_ref() {
            hasher.update(result.data.to_string().as_bytes());
        }
        hasher.update([b'\n']);
    }
    format!("{:x}", hasher.finalize())
}

/// Build the final report from collected evidence and one model review result.
pub(crate) fn finalize_report(
    evidence: VerificationEvidence,
    model: ModelReviewOutcome,
) -> VerificationReport {
    let declared = evidence.test_command.is_some();
    super::verification::evaluate_verification(
        evidence.entry,
        declared,
        evidence.test,
        evidence.readiness,
        model,
    )
}


