//! Offline probes for `SAVE FROM UNSTRUCTURED` (issue #3562).
//!
//! The verb is not a custom syntax: `SAVE` owns the first token, so the
//! compiler rewrites both spellings to `save_from_unstructured(table, text)`
//! and this crate registers that function. These tests pin the half that can
//! be checked without a server:
//!
//! - the database guard runs before extraction/persistence, so a failed call
//!   writes nothing (the pool below never connects);
//! - extraction validation rejects empty or unknown fields before any write;
//! - the registered name is the exact rewrite target, so the call resolves.
//!
//! The compiler half (both spellings produce that call) is tested in
//! `botbasic_compiler::syntax_transforms::convert_multiword_tests`.

use super::*;
use botbasic_types::{BasicRuntime, UserSession};
use diesel::r2d2::{ConnectionManager, Pool};
use rhai::{Dynamic, Engine};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Mutex;
use uuid::Uuid;

/// A pool that never connects: `build_unchecked` skips the handshake and the
/// short timeout keeps the failed `get()` cheap, so every keyword path below
/// stops at the database guard instead of writing anything.
fn detached_pool() -> botlib::db_pool::DbPool {
    let manager = ConnectionManager::<diesel::PgConnection>::new(
        "postgres://test:test@127.0.0.1:9903/gb_save_from_unstructured",
    );
    Pool::builder()
        .max_size(1)
        .connection_timeout(std::time::Duration::from_millis(300))
        .build_unchecked(manager)
}

#[derive(Debug)]
struct ProbeRuntime {
    pool: botlib::db_pool::DbPool,
}

impl ProbeRuntime {
    fn new() -> Self {
        Self {
            pool: detached_pool(),
        }
    }
}

impl BasicRuntime for ProbeRuntime {
    fn db_pool(&self) -> &botlib::db_pool::DbPool {
        &self.pool
    }

    fn cache_client(&self) -> Option<Arc<redis::Client>> {
        None
    }

    fn bucket_name(&self) -> &str {
        "save-from-unstructured-probe.gbai"
    }

    fn hear_channels(
        &self,
    ) -> &Mutex<HashMap<Uuid, std::sync::mpsc::SyncSender<String>>> {
        static CHANNELS: std::sync::OnceLock<
            Mutex<HashMap<Uuid, std::sync::mpsc::SyncSender<String>>>,
        > = std::sync::OnceLock::new();
        CHANNELS.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn bot_database_manager(&self) -> Arc<dyn botlib::traits::BotDatabaseService> {
        #[derive(Debug)]
        struct StubDb;
        impl botlib::traits::BotDatabaseService for StubDb {
            fn get_bot_pool(&self, _bot_id: Uuid) -> Option<botlib::db_pool::DbPool> {
                None
            }
            fn create_table_in_bot_database(
                &self,
                _bot_id: Uuid,
                _sql: &str,
            ) -> Result<(), String> {
                Ok(())
            }
            fn sync_all_bot_databases(&self) -> Result<(), String> {
                Ok(())
            }
        }
        Arc::new(StubDb)
    }

    fn web_adapter(&self) -> Arc<dyn botlib::traits::ChannelAdapter> {
        #[derive(Debug)]
        struct StubAdapter;
        impl botlib::traits::ChannelAdapter for StubAdapter {
            fn channel_type(&self) -> &str {
                "stub"
            }
        }
        Arc::new(StubAdapter)
    }

    fn drive_repository(&self) -> Option<Arc<dyn botlib::traits::DriveRepository>> {
        None
    }

    fn config_value(&self, _key: &str) -> Option<String> {
        None
    }

    fn session_manager(&self) -> Arc<dyn botlib::traits::SessionManagerService> {
        #[derive(Debug)]
        struct StubSession;
        impl botlib::traits::SessionManagerService for StubSession {
            fn get_session_by_id(
                &self,
                _session_id: Uuid,
            ) -> Result<Option<botlib::models::UserSession>, String> {
                Ok(None)
            }
            fn get_or_create_user_session(
                &self,
                _user_id: Uuid,
                _bot_id: Uuid,
                _session_title: &str,
            ) -> Result<Option<botlib::models::UserSession>, String> {
                Ok(None)
            }
            fn get_or_create_anonymous_user(
                &self,
                _user_id: Option<Uuid>,
            ) -> Result<Uuid, String> {
                Ok(Uuid::nil())
            }
            fn create_session(
                &self,
                _user_id: Uuid,
                _bot_id: Uuid,
                _title: &str,
            ) -> Result<botlib::models::UserSession, String> {
                Err("stub".to_string())
            }
            fn get_or_create_session_by_id(
                &self,
                _session_id: Uuid,
                _user_id: Uuid,
                _bot_id: Uuid,
                _session_title: &str,
            ) -> Result<botlib::models::UserSession, String> {
                Err("stub".to_string())
            }
            fn save_message(
                &self,
                _session_id: Uuid,
                _user_id: Uuid,
                _role: i32,
                _content: &str,
                _message_type: i32,
            ) -> Result<(), String> {
                Ok(())
            }
            fn get_conversation_history(
                &self,
                _session_id: Uuid,
                _user_id: Uuid,
                _limit: Option<i64>,
            ) -> Result<Vec<(String, String)>, String> {
                Ok(Vec::new())
            }
            fn get_first_user_message(
                &self,
                _session_id: Uuid,
            ) -> Result<Option<String>, String> {
                Ok(None)
            }
            fn get_session_context_data(
                &self,
                _session_id: &Uuid,
                _user_id: &Uuid,
            ) -> Result<String, String> {
                Ok(String::new())
            }
            fn update_session_context(
                &self,
                _session_id: &Uuid,
                _user_id: &Uuid,
                _context_data: String,
            ) -> Result<(), String> {
                Ok(())
            }
            fn get_user_sessions(
                &self,
                _user_id: Uuid,
            ) -> Result<Vec<botlib::models::UserSession>, String> {
                Ok(Vec::new())
            }
            fn update_user_id(
                &self,
                _session_id: Uuid,
                _new_user_id: Uuid,
            ) -> Result<(), String> {
                Ok(())
            }
            fn mark_waiting(&self, _session_id: Uuid) {}
            fn active_count(&self) -> usize {
                0
            }
        }
        Arc::new(StubSession)
    }

    fn update_session_user(&self, _session_id: Uuid, _user_id: Uuid) -> Result<(), String> {
        Ok(())
    }

    fn send_message(&self, _response: &botlib::models::BotResponse) -> Result<(), String> {
        Ok(())
    }

    fn execute_script(&self, _user: UserSession, _script: &str) -> Result<String, String> {
        Ok(String::new())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

fn session(bot_id: Uuid) -> UserSession {
    let now = chrono::Utc::now();
    UserSession {
        id: Uuid::new_v4(),
        user_id: Uuid::new_v4().to_string(),
        bot_id,
        title: "save from unstructured probe".to_string(),
        answer_mode: 0,
        context_data: json!({}),
        current_tool: None,
        message_count: 0,
        total_tokens: 0,
        created_at: now,
        updated_at: now,
        last_activity: now,
        tenant_id: None,
        active_email_account_id: None,
        branch_id: Uuid::nil(),
        session_id: None,
        data: None,
        expires_at: None,
        locked: false,
        lock_pin_hash: None,
    }
}

#[test]
fn clean_value_for_type_normalises_scalars() {
    assert_eq!(clean_value_for_type(&json!("test"), "text"), json!("test"));
    assert_eq!(clean_value_for_type(&json!("42"), "integer"), json!(42));
    assert_eq!(clean_value_for_type(&json!("3.5"), "numeric"), json!(3.5));
    assert_eq!(clean_value_for_type(&json!("true"), "boolean"), json!(true));
}

#[test]
fn default_schema_covers_the_documented_tables() {
    for table in ["leads", "tasks", "meetings", "opportunities", "unknown"] {
        assert!(get_default_schema(table).is_array(), "{table} has no schema");
    }
}

#[test]
fn invalid_extraction_is_rejected_before_any_write() {
    let schema = get_default_schema("leads");
    // Nothing the model returned can be mapped to a column: the operation must
    // fail here, before `save_to_table`, so the table is untouched.
    assert!(validate_and_clean_data(&json!({}), &schema).is_err());
    assert!(validate_and_clean_data(&json!({ "unrelated": 1 }), &schema).is_err());

    // Identity columns are owned by the writer, never copied from the model.
    let cleaned = validate_and_clean_data(
        &json!({ "id": "forged", "created_at": "2020-01-01", "name": "Maria" }),
        &schema,
    )
    .expect("the name column is valid");
    assert_eq!(cleaned, json!({ "name": "Maria" }));
}

#[test]
fn registered_function_is_reachable_at_the_rewrite_target() {
    // The compiler rewrites both spellings to this exact name. If the
    // registration and the rewrite drift apart, the call below fails with
    // "Function not found" — the bug this issue tracks.
    let runtime: Arc<dyn BasicRuntime> = Arc::new(ProbeRuntime::new());
    let mut engine = Engine::new();
    register_save_from_unstructured(runtime, session(Uuid::nil()), &mut engine);

    let outcome = engine.eval::<Dynamic>(
        r#"save_from_unstructured("leads", "Maria Silva, ACME, maria@acme.test")"#,
    );
    assert!(
        outcome.is_ok(),
        "the rewrite target is not registered: {:?}",
        outcome.as_ref().err()
    );

    // The detached pool stops the call at the access guard; an `ERROR:` string
    // (not a panic, not an insert) is the documented failure surface.
    let text = outcome.unwrap_or(Dynamic::UNIT).to_string();
    assert!(
        text.starts_with("ERROR:") || text.is_empty(),
        "an offline call must not write or panic: {text}"
    );
}
