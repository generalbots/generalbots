//! `FIND` must read the database the writers write.
//!
//! `tables.bas` is materialised by `sync_bot_tables` into the bot's own database
//! (`bot_{branch}_{bot}`) and `SAVE`/`UPDATE`/`INSERT`/`DELETE` all write through
//! `get_bot_pool`. A `FIND` that opens the server pool answers `relation "…"
//! does not exist` for every table the bot declared — the failure the
//! clothing-retailer demo hit (#3229).
//!
//! These tests need no database: both pools are `build_unchecked` stubs pointing
//! at closed ports, so every `get()` fails at connection time. The stub
//! `BotDatabaseService` records which bot a keyword asked to resolve, which is
//! exactly the decision under test: a `FIND` and a `SAVE` in the same bot
//! context must resolve the same tenant pool (not the server pool), and the port
//! in the connection error proves which pool the connection came from.

#![cfg(test)]

use super::register_find_keyword;
use crate::keywords::data_operations::register_save_keyword;
use botbasic_types::{BasicRuntime, UserSession};
use diesel::r2d2::{ConnectionManager, Pool};
use rhai::{Dynamic, Engine};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

/// Port of the pool that stands in for the bot's own database.
pub(super) const BOT_PORT: u16 = 9901;
/// Port of the pool that stands in for the server database.
pub(super) const SERVER_PORT: u16 = 9902;

/// A pool that never connects: `build_unchecked` skips the handshake, and the
/// short timeout keeps the failed `get()` cheap.
fn detached_pool(port: u16) -> botlib::db_pool::DbPool {
    let manager = ConnectionManager::<diesel::PgConnection>::new(format!(
        "postgres://test:test@127.0.0.1:{port}/gb_find_probe"
    ));
    Pool::builder()
        .max_size(1)
        .connection_timeout(std::time::Duration::from_millis(300))
        .build_unchecked(manager)
}

/// `BotDatabaseService` that records the bot ids a keyword resolves.
#[derive(Debug)]
struct ProbeDb {
    bot: botlib::db_pool::DbPool,
    requested: Arc<Mutex<Vec<Uuid>>>,
}

impl botlib::traits::BotDatabaseService for ProbeDb {
    fn get_bot_pool(&self, bot_id: Uuid) -> Option<botlib::db_pool::DbPool> {
        match self.requested.lock() {
            Ok(mut log) => log.push(bot_id),
            Err(e) => log::warn!("find test: cannot record the bot pool request: {e}"),
        }
        Some(self.bot.clone())
    }

    fn create_table_in_bot_database(&self, _bot_id: Uuid, _sql: &str) -> Result<(), String> {
        Ok(())
    }

    fn sync_all_bot_databases(&self) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Debug)]
pub(super) struct ProbeRuntime {
    server: botlib::db_pool::DbPool,
    bot: botlib::db_pool::DbPool,
    requested: Arc<Mutex<Vec<Uuid>>>,
    /// `false` simulates a context with no tenant database (the writers'
    /// fallback to the server pool).
    has_bot_pool: bool,
}

impl ProbeRuntime {
    pub(super) fn new(has_bot_pool: bool) -> Self {
        Self {
            server: detached_pool(SERVER_PORT),
            bot: detached_pool(BOT_PORT),
            requested: Arc::new(Mutex::new(Vec::new())),
            has_bot_pool,
        }
    }

    pub(super) fn requested(&self) -> Vec<Uuid> {
        match self.requested.lock() {
            Ok(log) => log.clone(),
            Err(e) => {
                log::warn!("find test: cannot read the request log: {e}");
                Vec::new()
            }
        }
    }
}

impl BasicRuntime for ProbeRuntime {
    fn db_pool(&self) -> &botlib::db_pool::DbPool {
        &self.server
    }

    fn cache_client(&self) -> Option<Arc<redis::Client>> {
        None
    }

    fn bucket_name(&self) -> &str {
        "find-probe.gbai"
    }

    fn hear_channels(&self) -> &Mutex<HashMap<Uuid, std::sync::mpsc::SyncSender<String>>> {
        static CHANNELS: std::sync::OnceLock<
            Mutex<HashMap<Uuid, std::sync::mpsc::SyncSender<String>>>,
        > = std::sync::OnceLock::new();
        CHANNELS.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn bot_database_manager(&self) -> Arc<dyn botlib::traits::BotDatabaseService> {
        if self.has_bot_pool {
            Arc::new(ProbeDb {
                bot: self.bot.clone(),
                requested: Arc::clone(&self.requested),
            })
        } else {
            Arc::new(NoTenantDb {
                requested: Arc::clone(&self.requested),
            })
        }
    }

    fn web_adapter(&self) -> Arc<dyn botlib::traits::ChannelAdapter> {
        #[derive(Debug)]
        struct StubAdapter;
        impl botlib::traits::ChannelAdapter for StubAdapter {
            fn channel_type(&self) -> &str {
                "test"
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
            fn get_or_create_anonymous_user(&self, _user_id: Option<Uuid>) -> Result<Uuid, String> {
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
            fn get_first_user_message(&self, _session_id: Uuid) -> Result<Option<String>, String> {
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
            fn get_user_sessions(&self, _user_id: Uuid) -> Result<Vec<botlib::models::UserSession>, String> {
                Ok(Vec::new())
            }
            fn update_user_id(&self, _session_id: Uuid, _new_user_id: Uuid) -> Result<(), String> {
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

/// A context whose bot has no tenant database yet: `get_bot_pool` answers
/// `None` and still records the request.
#[derive(Debug)]
struct NoTenantDb {
    requested: Arc<Mutex<Vec<Uuid>>>,
}

impl botlib::traits::BotDatabaseService for NoTenantDb {
    fn get_bot_pool(&self, bot_id: Uuid) -> Option<botlib::db_pool::DbPool> {
        match self.requested.lock() {
            Ok(mut log) => log.push(bot_id),
            Err(e) => log::warn!("find test: cannot record the bot pool request: {e}"),
        }
        None
    }

    fn create_table_in_bot_database(&self, _bot_id: Uuid, _sql: &str) -> Result<(), String> {
        Ok(())
    }

    fn sync_all_bot_databases(&self) -> Result<(), String> {
        Ok(())
    }
}

pub(super) fn session(bot_id: Uuid) -> UserSession {
    let now = chrono::Utc::now();
    UserSession {
        id: Uuid::new_v4(),
        user_id: Uuid::new_v4().to_string(),
        bot_id,
        title: "find pool probe".to_string(),
        answer_mode: 0,
        context_data: serde_json::json!({}),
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

/// The regression: `FIND` and `SAVE` in one bot context must resolve the same
/// tenant pool. Before the fix `FIND` never asked for it and read the server
/// database instead.
#[test]
fn find_and_save_resolve_the_same_bot_pool() {
    let bot_id = Uuid::new_v4();
    let runtime = Arc::new(ProbeRuntime::new(true));
    let user = session(bot_id);

    let mut engine = Engine::new();
    register_find_keyword(runtime.clone(), user.clone(), &mut engine);
    register_save_keyword(runtime.clone(), user.clone(), &mut engine);

    let find_error = engine
        .eval::<Dynamic>(r#"FIND "skus", "1=1""#)
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    let save_error = engine
        .eval::<Dynamic>(r#"SAVE "skus", #{ "sku": "A-1" }"#)
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();

    // Both keywords asked for the tenant pool of the session's bot.
    assert_eq!(
        runtime.requested(),
        vec![bot_id, bot_id],
        "FIND and SAVE must both resolve the bot pool for {bot_id}"
    );

    // The connection each keyword opened came from the tenant pool (BOT_PORT),
    // never from the server pool (SERVER_PORT).
    let bot_endpoint = format!("port {BOT_PORT}");
    let server_endpoint = format!("port {SERVER_PORT}");
    assert!(
        find_error.contains(&bot_endpoint),
        "FIND connected to the wrong pool: {find_error}"
    );
    assert!(
        !find_error.contains(&server_endpoint),
        "FIND fell back to the server pool: {find_error}"
    );
    assert!(
        save_error.contains(&bot_endpoint),
        "SAVE changed its pool: {save_error}"
    );
}

/// With no tenant database yet, `FIND` keeps the writers' fallback to the
/// server pool instead of failing outright.
#[test]
fn find_falls_back_to_the_server_pool_without_a_bot_database() {
    let bot_id = Uuid::new_v4();
    let runtime = Arc::new(ProbeRuntime::new(false));
    let user = session(bot_id);

    let mut engine = Engine::new();
    register_find_keyword(runtime.clone(), user.clone(), &mut engine);

    let error = engine
        .eval::<Dynamic>(r#"FIND "skus", "1=1""#)
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();

    assert_eq!(runtime.requested(), vec![bot_id]);
    assert!(
        error.contains(&format!("port {SERVER_PORT}")),
        "FIND should fall back to the server pool: {error}"
    );
}
