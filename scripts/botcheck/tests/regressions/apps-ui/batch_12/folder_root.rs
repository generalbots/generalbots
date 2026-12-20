//! Converted feature test module (was `ui-tests-batch-12` / `src/bin/ui_tests_batch_12/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports of botui JS regression tests (pending batch 12, lines 89-96).

#[path = "support.rs"]
pub mod support;
#[path = "offline_sync.rs"]
pub mod offline_sync;
#[path = "privileged_audit.rs"]
pub mod privileged_audit;
#[path = "tool_authority_adapter.rs"]
pub mod tool_authority_adapter;
#[path = "tool_authority_gate.rs"]
pub mod tool_authority_gate;
#[path = "tool_authority.rs"]
pub mod tool_authority;
#[path = "baseline_core.rs"]
pub mod baseline_core;
#[path = "baseline_report.rs"]
pub mod baseline_report;
#[path = "suite_baseline.rs"]
pub mod suite_baseline;
#[path = "baseline_report_tests.rs"]
pub mod baseline_report_tests;
#[path = "session_core.rs"]
pub mod session_core;
#[path = "session_draft.rs"]
pub mod session_draft;
#[path = "session_isolation.rs"]
pub mod session_isolation;
#[path = "session_purge.rs"]
pub mod session_purge;
#[path = "shared_guard.rs"]
pub mod shared_guard;
#[path = "shared_fixture.rs"]
pub mod shared_fixture;
#[path = "shared_link.rs"]
pub mod shared_link;

#[cfg(test)]
mod tests {
    #[test]
    fn offline_sync() {
        super::offline_sync::run().assert_clean();
    }

    #[test]
    fn privileged_change_audit() {
        super::privileged_audit::run().assert_clean();
    }

    #[test]
    fn recording_tool_authority() {
        super::tool_authority::run().assert_clean();
    }

    #[test]
    fn run_suite_baseline() {
        super::suite_baseline::run().assert_clean();
        super::baseline_report_tests::run().assert_clean();
    }

    #[test]
    fn session_isolation() {
        super::session_isolation::run_isolation().assert_clean();
    }

    #[test]
    fn session_isolation_purge() {
        super::session_purge::run_purge().assert_clean();
    }

    #[test]
    fn shared_link_revocation() {
        super::shared_link::run().assert_clean();
    }

    #[test]
    fn shared_link_revocation_fixture() {
        super::shared_link::run().assert_clean();
    }
}
