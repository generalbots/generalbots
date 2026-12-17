//! Rust ports for pending BotUI regressions (batch 104).
//!
//! Mapped JavaScript tests (botui/ui/suite/tests/webtest-office-fidelity/):
//!   - 26_kb_citation.js -> kb_citation.rs
//!   - 27_kb_backfill.js -> kb_backfill.rs
//!   - 28_agent_undo.js -> agent_undo.rs
//!   - 29_sheet_scale_guard.js -> sheet_scale_guard.rs
//!   - 30_coverage.js -> coverage.rs
//!   - 30_kb_edit_eviction.js -> kb_edit_eviction.rs
//!   - 31_chat_citation_inject.js -> chat_citation_inject.rs
//!   - 32_kb_clause_fallback.js -> kb_clause_fallback.rs
//!
//! Ports keep source contracts and small pure Rust models using only std,
//! regex and serde_json. Browser/DOM execution and live server routes remain
//! separate evidence gaps.

#[cfg(test)]
#[path = "ui_tests_batch_104/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_104/kb_citation.rs"]
mod kb_citation;

#[cfg(test)]
#[path = "ui_tests_batch_104/kb_backfill.rs"]
mod kb_backfill;

#[cfg(test)]
#[path = "ui_tests_batch_104/agent_undo.rs"]
mod agent_undo;

#[cfg(test)]
#[path = "ui_tests_batch_104/sheet_scale_guard.rs"]
mod sheet_scale_guard;

#[cfg(test)]
#[path = "ui_tests_batch_104/coverage.rs"]
mod coverage;

#[cfg(test)]
#[path = "ui_tests_batch_104/kb_edit_eviction.rs"]
mod kb_edit_eviction;

#[cfg(test)]
#[path = "ui_tests_batch_104/chat_citation_inject.rs"]
mod chat_citation_inject;

#[cfg(test)]
#[path = "ui_tests_batch_104/kb_clause_fallback.rs"]
mod kb_clause_fallback;

fn main() {
    println!(
        "ui-tests-batch-104 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-104"
    );
}
