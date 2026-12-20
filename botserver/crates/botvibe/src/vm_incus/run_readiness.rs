//! Pure launch/readiness decision matrix for `run_dev_app` (#4466).
//!
//! The VM Run has three independent gates after the entry is staged: the
//! declared service must start on a free port, answer HTTP inside the
//! container, stay active, and answer through the host preview proxy before
//! success is signalled. Keeping the decision table pure lets the botcheck
//! provider-double matrix exercise every case without Incus.

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntryKind {
    Node,
    Python,
    Rust,
    Static,
}

#[cfg(test)]
impl EntryKind {
    pub(crate) fn is_runtime(self) -> bool {
        !matches!(self, Self::Static)
    }
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProbeOutcome {
    Passed,
    Failed,
    TimedOut,
    Exited,
    Unavailable,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LaunchChecks {
    pub(crate) entry_kind: EntryKind,
    pub(crate) fallback_used: bool,
    pub(crate) entry_present: bool,
    pub(crate) port_free: bool,
    pub(crate) service_started: bool,
    pub(crate) http_probe: ProbeOutcome,
    pub(crate) service_active: bool,
    pub(crate) preview_probe: ProbeOutcome,
}

#[cfg(test)]
impl Default for LaunchChecks {
    fn default() -> Self {
        Self {
            entry_kind: EntryKind::Node,
            fallback_used: false,
            entry_present: true,
            port_free: true,
            service_started: true,
            http_probe: ProbeOutcome::Passed,
            service_active: true,
            preview_probe: ProbeOutcome::Passed,
        }
    }
}

pub(crate) const ENTRY_MISSING_REASON: &str =
    "The project web entry is missing from the workspace.";
#[cfg(test)]
pub(crate) const RUNTIME_FALLBACK_REASON: &str =
    "A runtime project cannot be served by the generated static fallback server.";
pub(crate) const PORT_BUSY_REASON: &str =
    "Port 3000 is occupied or could not be checked. Check the project VM and retry.";
pub(crate) const SERVICE_START_REASON: &str =
    "The project service failed to start. Check vibe-app.service in Terminal.";
pub(crate) const HTTP_DEADLINE_REASON: &str =
    "The project did not answer HTTP on port 3000 before the readiness deadline. Check vibe-app.service in Terminal.";
pub(crate) const SERVICE_EXIT_REASON: &str =
    "The project service exited during startup. Check vibe-app.service in Terminal.";
pub(crate) const PREVIEW_UNREACHABLE_REASON: &str =
    "The project did not answer HTTP through the preview URL. Check vibe-app.service in Terminal.";
#[cfg(test)]
pub(crate) const PREVIEW_TIMEOUT_REASON: &str =
    "The preview URL timed out before answering HTTP. Check vibe-app.service in Terminal.";

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LaunchDecision {
    Ready,
    Failed {
        phase: &'static str,
        reason: &'static str,
    },
}

#[cfg(test)]
fn failed(phase: &'static str, reason: &'static str) -> LaunchDecision {
    LaunchDecision::Failed { phase, reason }
}

/// Evaluate the whole launch gate. Readiness is based on concrete outcomes,
/// never on proxy attachment alone, and a runtime entry is never accepted via
/// the static fallback.
#[cfg(test)]
pub(crate) fn evaluate_launch(checks: &LaunchChecks) -> LaunchDecision {
    if checks.fallback_used && checks.entry_kind.is_runtime() {
        return failed("workspace", RUNTIME_FALLBACK_REASON);
    }
    if !checks.entry_present {
        return failed("workspace", ENTRY_MISSING_REASON);
    }
    if !checks.port_free {
        return failed("readiness", PORT_BUSY_REASON);
    }
    if !checks.service_started {
        return failed("app_process", SERVICE_START_REASON);
    }
    match checks.http_probe {
        ProbeOutcome::Passed => {}
        ProbeOutcome::Exited => return failed("app_process", SERVICE_EXIT_REASON),
        ProbeOutcome::Failed | ProbeOutcome::TimedOut | ProbeOutcome::Unavailable => {
            return failed("readiness", HTTP_DEADLINE_REASON)
        }
    }
    if !checks.service_active {
        return failed("app_process", SERVICE_EXIT_REASON);
    }
    match checks.preview_probe {
        ProbeOutcome::Passed => {}
        ProbeOutcome::Exited => return failed("app_process", SERVICE_EXIT_REASON),
        ProbeOutcome::TimedOut => return failed("preview", PREVIEW_TIMEOUT_REASON),
        ProbeOutcome::Failed | ProbeOutcome::Unavailable => {
            return failed("preview", PREVIEW_UNREACHABLE_REASON)
        }
    }
    LaunchDecision::Ready
}

/// Classify a failed readiness probe (timeout vs service exit vs generic).
#[cfg(test)]
pub(crate) fn probe_outcome_from_error(error: &str) -> ProbeOutcome {
    let lower = error.to_ascii_lowercase();
    if lower.contains("timed out") || lower.contains("time limit") || lower.contains("timeout") {
        ProbeOutcome::TimedOut
    } else if lower.contains("exited") || lower.contains("inactive") || lower.contains("failed") {
        ProbeOutcome::Exited
    } else {
        ProbeOutcome::Failed
    }
}

/// A retry of the same project must not reuse a stale listener from the
/// previous attempt: the port-free gate fails until the managed service is
/// stopped and the new revision binds the port itself.
#[cfg(test)]
pub(crate) fn stale_listener_blocks_launch(port_free: bool) -> bool {
    !port_free
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checks(kind: EntryKind) -> LaunchChecks {
        LaunchChecks {
            entry_kind: kind,
            ..LaunchChecks::default()
        }
    }

    #[test]
    fn failed_probes_preserve_the_failure_phase() {
        assert_eq!(probe_outcome_from_error("process exited"), ProbeOutcome::Exited);
        assert_eq!(probe_outcome_from_error("timed out"), ProbeOutcome::TimedOut);
        assert_eq!(probe_outcome_from_error("connection refused"), ProbeOutcome::Failed);
        let mut unavailable = checks(EntryKind::Rust);
        unavailable.preview_probe = ProbeOutcome::Unavailable;
        assert_eq!(
            evaluate_launch(&unavailable),
            LaunchDecision::Failed {
                phase: "preview",
                reason: PREVIEW_UNREACHABLE_REASON,
            }
        );
    }

    #[test]
    fn runtime_entries_must_pass_container_http_and_host_preview() {
        for kind in [EntryKind::Node, EntryKind::Python, EntryKind::Rust] {
            assert_eq!(evaluate_launch(&checks(kind)), LaunchDecision::Ready);
            let mut failed_http = checks(kind);
            failed_http.http_probe = ProbeOutcome::TimedOut;
            assert!(matches!(
                evaluate_launch(&failed_http),
                LaunchDecision::Failed {
                    phase: "readiness",
                    reason: HTTP_DEADLINE_REASON
                }
            ));
            let mut failed_preview = checks(kind);
            failed_preview.preview_probe = ProbeOutcome::Failed;
            assert!(matches!(
                evaluate_launch(&failed_preview),
                LaunchDecision::Failed {
                    phase: "preview",
                    reason: PREVIEW_UNREACHABLE_REASON
                }
            ));
            let mut fallback = checks(kind);
            fallback.fallback_used = true;
            assert!(matches!(
                evaluate_launch(&fallback),
                LaunchDecision::Failed {
                    phase: "workspace",
                    reason: RUNTIME_FALLBACK_REASON
                }
            ));
        }
    }

    #[test]
    fn static_fallback_and_service_exit_are_distinct() {
        let mut static_site = checks(EntryKind::Static);
        static_site.fallback_used = true;
        assert_eq!(evaluate_launch(&static_site), LaunchDecision::Ready);

        let mut exited = checks(EntryKind::Node);
        exited.service_active = false;
        assert!(matches!(
            evaluate_launch(&exited),
            LaunchDecision::Failed {
                phase: "app_process",
                reason: SERVICE_EXIT_REASON
            }
        ));

        assert!(stale_listener_blocks_launch(false));
        assert!(!stale_listener_blocks_launch(true));
    }
}
