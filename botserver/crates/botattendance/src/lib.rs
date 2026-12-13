pub mod drive;
pub mod errors;
pub mod events;
pub mod keyword_services;
pub mod models;
pub mod queue_types;
pub mod queue_csv;
pub mod queue_handlers;
pub mod routes;
pub mod schema;
pub mod sla;
pub mod webhooks;
#[cfg(feature = "llm")]
pub mod llm_assist_types;
#[cfg(feature = "llm")]
pub mod llm_assist_config;
#[cfg(feature = "llm")]
pub mod llm_assist_helpers;
#[cfg(feature = "llm")]
pub mod llm_assist_parse;
#[cfg(feature = "llm")]
pub mod llm_assist_prompts;
#[cfg(feature = "llm")]
pub mod llm_assist_handlers;
#[cfg(feature = "llm")]
pub mod llm_assist_write;
#[cfg(feature = "llm")]
pub mod llm_assist_commands;
#[cfg(feature = "llm")]
pub mod prompt;

use std::sync::Arc;

pub use botlib::db_pool::DbPool;

pub type GetDefaultBotFn = Arc<dyn Fn(&mut diesel::PgConnection) -> uuid::Uuid + Send + Sync>;

pub type LlmGenerateFn = Arc<dyn Fn(&str, &serde_json::Value, &str, &str) -> Result<String, Box<dyn std::error::Error + Send + Sync>> + Send + Sync>;

pub type ProcessContentFn = Arc<dyn Fn(&str, &str) -> String + Send + Sync>;

pub type ConfigGetFn = Arc<dyn Fn(&uuid::Uuid, &str) -> String + Send + Sync>;

pub type SendBotResponseFn = Arc<dyn Fn(models::BotResponse) -> Result<(), Box<dyn std::error::Error + Send + Sync>> + Send + Sync>;

pub type BroadcastNotificationFn = Arc<dyn Fn(models::AttendantNotification) + Send + Sync>;

pub type SaveMessageFn = Arc<dyn Fn(uuid::Uuid, &str, &str, i32) -> Result<(), String> + Send + Sync>;

pub struct AttendanceConfig {
    pub pool: Arc<DbPool>,
    pub master_key: Vec<u8>,
    pub get_default_bot: GetDefaultBotFn,
    pub llm_generate: LlmGenerateFn,
    pub process_content: ProcessContentFn,
    pub config_get: ConfigGetFn,
    pub send_bot_response: Option<SendBotResponseFn>,
    pub broadcast_notification: Option<BroadcastNotificationFn>,
    pub save_message: Option<SaveMessageFn>,
}

pub use drive::{AttendanceDriveConfig, AttendanceDriveService, RecordMetadata, SyncResult};
pub use keyword_services::{
    AttendanceCommand, AttendanceRecord, AttendanceResponse, AttendanceService, KeywordConfig,
    KeywordParser, ParsedCommand,
};
pub use queue_types::{
    AgentStatusRequest, AttendantAgent, AttendantStats, AttendantStatus, AssignRequest,
    JoinAttendantRequest, QueueFilters, QueueItem, QueueStatus, SessionMessageItem,
    TransferRequest,
};
#[cfg(feature = "llm")]
pub use llm_assist_types::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_attendance_config_type_compatibility() {
        fn _assert_send_sync<T: Send + Sync>() {}
        _assert_send_sync::<AttendanceConfig>();
    }

    /// #3287 — the Suite attendant panel calls the LLM assist, so a build that
    /// drops the `llm` feature silently breaks five buttons. The root manifest
    /// is the only place that decides it; this fails when that line goes away.
    #[test]
    fn root_manifest_enables_the_llm_assist_feature() {
        let manifest = concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.toml");
        let source = std::fs::read_to_string(manifest).expect("botserver/Cargo.toml");
        let attendance_feature = source
            .lines()
            .find(|line| line.trim_start().starts_with("attendance = ["))
            .expect("attendance feature in botserver/Cargo.toml");
        assert!(
            attendance_feature.contains("botattendance/llm"),
            "botserver's `attendance` feature must enable `botattendance/llm`, \
             otherwise the Suite attendant panel calls routes that no build registers: {attendance_feature}"
        );
    }
}
