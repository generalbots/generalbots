//! Offline Rust botcheck regression for issue #4404.
//!
//! Guards the shared pipeline-aware stage weighting used by the move preview,
//! the persisted write and the weighted forecast, including terminal targets,
//! unavailable aggregates and the existing forecast refresh contract.

#[cfg(test)]
#[path = "products_services_extra/issue_4404.rs"]
mod issue_4404;

