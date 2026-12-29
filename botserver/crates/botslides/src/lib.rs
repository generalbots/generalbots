pub mod access;
pub mod analytics;
pub mod auth;
pub mod collaboration;
mod core_preview;
pub mod deckgen;
pub mod diagram;
pub mod diagram_codec;
pub mod handlers;
pub mod identity;
pub mod mvp_fixture;
mod mvp_fixture_locales;
pub(crate) mod import_notice;
pub mod layouts;
pub mod ooxml;
pub mod pptx;
pub mod routes;
pub mod sections;
pub mod slide_scene_adapter;
pub mod slide_scene_compare;
pub mod storage;
pub mod timeline;
pub mod timing_validate;
pub mod types;
pub mod ui;
pub mod ui_fragments;
pub mod utils;

use std::sync::Arc;

use crate::storage::DriveOps;
use botlib::db_pool::DbPool;

pub type GetDefaultBotFn =
    Arc<dyn Fn(&mut diesel::PgConnection) -> (uuid::Uuid, String) + Send + Sync>;
/// Save-back public-link revocation hook; `None` uses the DB-backed Drive
/// revoker so links cannot survive an overwritten source object.
pub type RevokeLinksFn = Arc<dyn Fn(&str, &str) -> Result<(), String> + Send + Sync>;

pub struct SlidesState<D: DriveOps> {
    pub drive: Option<D>,
    pub conn: Arc<DbPool>,
    pub bucket_name: String,
    pub get_default_bot: GetDefaultBotFn,
    pub revoke_links: Option<RevokeLinksFn>,
}

#[cfg(test)]
#[path = "create_tests.rs"]
mod create_tests;

#[cfg(test)]
#[path = "insert_slide_tests.rs"]
mod insert_slide_tests;

#[cfg(test)]
#[path = "insert_idempotency_tests.rs"]
mod insert_idempotency_tests;

#[cfg(test)]
#[path = "legacy_insert_tests.rs"]
mod legacy_insert_tests;

#[cfg(test)]
#[path = "route_contract_tests.rs"]
mod route_contract_tests;

#[cfg(test)]
#[path = "mvp_fixture_tests.rs"]
mod mvp_fixture_tests;

#[cfg(test)]
#[path = "save_report_tests.rs"]
mod save_report_tests;
