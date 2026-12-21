//! Additional-bot creation inside an existing Cloud workspace (#4232).

pub(crate) mod default_skills;
pub mod name;
pub mod placement;
pub mod provision;
pub mod quota;
pub mod fragment;
pub mod render;
pub mod scope;
pub mod service;
mod service_db;
mod quota_db;
pub mod service_status;
pub mod storage;
pub mod types;

pub use service::{accept_bot_creation, AcceptedCreation};
pub use service_status::{get_creation, list_creations, load_creation_context};
pub use storage::{BotStorage, OcBotStorage};
pub use types::*;
