//! Offline Rust botcheck regression for issue #4404.
//!
//! Guards the shared pipeline-aware stage weighting used by the move preview,
//! the persisted write and the weighted forecast, including terminal targets,
//! unavailable aggregates and the existing forecast refresh contract.

#[cfg(test)]
#[path = "products_services_extra/shared_stage_weighting_is_pipeline_scoped.rs"]
mod shared_stage_weighting_is_pipeline_scoped;

