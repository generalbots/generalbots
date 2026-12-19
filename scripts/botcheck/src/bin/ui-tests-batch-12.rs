//! Rust ports of botui JS regression tests (pending batch 12, lines 89-96).

#[path = "ui_tests_batch_12/support.rs"]
mod support;
#[path = "ui_tests_batch_12/offline_sync.rs"]
mod offline_sync;
#[path = "ui_tests_batch_12/privileged_audit.rs"]
mod privileged_audit;
#[path = "ui_tests_batch_12/tool_authority_adapter.rs"]
mod tool_authority_adapter;
#[path = "ui_tests_batch_12/tool_authority_gate.rs"]
mod tool_authority_gate;
#[path = "ui_tests_batch_12/tool_authority.rs"]
mod tool_authority;
#[path = "ui_tests_batch_12/baseline_core.rs"]
mod baseline_core;
#[path = "ui_tests_batch_12/baseline_report.rs"]
mod baseline_report;
#[path = "ui_tests_batch_12/suite_baseline.rs"]
mod suite_baseline;
#[path = "ui_tests_batch_12/baseline_report_tests.rs"]
mod baseline_report_tests;
#[path = "ui_tests_batch_12/session_core.rs"]
mod session_core;
#[path = "ui_tests_batch_12/session_draft.rs"]
mod session_draft;
#[path = "ui_tests_batch_12/session_isolation.rs"]
mod session_isolation;
#[path = "ui_tests_batch_12/session_purge.rs"]
mod session_purge;
#[path = "ui_tests_batch_12/shared_guard.rs"]
mod shared_guard;
#[path = "ui_tests_batch_12/shared_fixture.rs"]
mod shared_fixture;
#[path = "ui_tests_batch_12/shared_link.rs"]
mod shared_link;

fn main() {}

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
