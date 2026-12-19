//! Converted feature test module (was `ui-tests-batch-104` / `src/bin/ui_tests_batch_104/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "kb_citation.rs"]
pub mod kb_citation;

#[cfg(test)]
#[path = "kb_backfill.rs"]
pub mod kb_backfill;

#[cfg(test)]
#[path = "agent_undo.rs"]
pub mod agent_undo;

#[cfg(test)]
#[path = "sheet_scale_guard.rs"]
pub mod sheet_scale_guard;

#[cfg(test)]
#[path = "coverage.rs"]
pub mod coverage;

#[cfg(test)]
#[path = "kb_edit_eviction.rs"]
pub mod kb_edit_eviction;

#[cfg(test)]
#[path = "chat_citation_inject.rs"]
pub mod chat_citation_inject;

#[cfg(test)]
#[path = "kb_clause_fallback.rs"]
pub mod kb_clause_fallback;

