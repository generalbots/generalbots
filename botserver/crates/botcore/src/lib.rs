pub mod os_abstraction;
pub mod shared;
pub mod config;
pub mod config_reload;
pub mod tracing;
pub mod urls;
pub mod kb;
pub mod bot;
pub mod error_budget;

// Modules moved from botserver/src/core/
pub mod automation;
pub mod bootstrap;
pub mod bot_database;
pub mod db_budget;
pub mod project_db;
pub mod features;
pub mod i18n;
pub mod incus;
pub mod large_org_optimizer;
pub mod manifest;
pub mod middleware;
pub mod organization;
pub mod organization_invitations;
pub mod package_manager;
pub mod performance;
pub mod product;
pub mod rate_limit;
pub mod export;
// #3266 — the one OOXML package rewriter shared by Sheets, Docs and Slides.
pub mod office_zip;

pub use shared::state::AppState;
pub use shared::utils::DbPool;
pub use shared::enums::*;
pub use shared::memory_admission::{
    AdmissionError, AdmissionPermit, AdmissionSnapshot, BudgetError, CgroupMemory, CgroupSource,
    ClassPolicy, ImportBudget, ImportSize, MemoryAdmission, MemoryPolicy, WorkClass,
};
pub use shared::memory_monitor::*;
pub use shared::models::*;
pub use config::ConfigManager;
pub use urls::{ApiUrls, InternalUrls};

mod re_cache;
