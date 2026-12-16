//! #3633 — `GET /api/rbac/users/{user_id}/permissions` is self-service.
//!
//! The path id is a target, not proof of identity: a non-admin caller may read
//! only their own effective permissions. These tests call the real handler with
//! a detached `AppState` (no database), so a foreign id must be rejected *before*
//! the first query — a 500 here would mean the handler tried to read anyway.

use super::{authorize_permission_read, get_effective_permissions, AppState};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use botsecurity::auth::{AuthenticatedUser, Role};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

fn caller(id: Uuid) -> AuthenticatedUser {
    AuthenticatedUser::new(id, "self-service".to_string())
}

async fn body_text(response: axum::response::Response) -> String {
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("response body");
    String::from_utf8(bytes.to_vec()).expect("utf-8 body")
}

/// A pool that never connects: `build_unchecked` skips the handshake.
fn detached_pool() -> botcore::DbPool {
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
        "postgres://test:test@127.0.0.1:1/test",
    );
    diesel::r2d2::Pool::builder().build_unchecked(manager)
}

fn stub_database() -> Arc<dyn botlib::traits::BotDatabaseService> {
    #[derive(Debug)]
    struct StubDb;
    impl botlib::traits::BotDatabaseService for StubDb {
        fn get_bot_pool(&self, _bot_id: Uuid) -> Option<botlib::db_pool::DbPool> {
            None
        }
        fn create_table_in_bot_database(&self, _bot_id: Uuid, _sql: &str) -> Result<(), String> {
            Ok(())
        }
        fn sync_all_bot_databases(&self) -> Result<(), String> {
            Ok(())
        }
    }
    Arc::new(StubDb)
}

fn stub_adapter() -> Arc<dyn botlib::traits::ChannelAdapter> {
    #[derive(Debug)]
    struct StubAdapter;
    impl botlib::traits::ChannelAdapter for StubAdapter {
        fn channel_type(&self) -> &str {
            "test"
        }
    }
    Arc::new(StubAdapter)
}

fn stub_session() -> Arc<dyn botlib::traits::SessionManagerService> {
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
            Ok(Uuid::new_v4())
        }
        fn create_session(
            &self,
            _user_id: Uuid,
            _bot_id: Uuid,
            _title: &str,
        ) -> Result<botlib::models::UserSession, String> {
            Err("stub".into())
        }
        fn get_or_create_session_by_id(
            &self,
            _session_id: Uuid,
            _user_id: Uuid,
            _bot_id: Uuid,
            _session_title: &str,
        ) -> Result<botlib::models::UserSession, String> {
            Err("stub".into())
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
        fn get_user_sessions(
            &self,
            _user_id: Uuid,
        ) -> Result<Vec<botlib::models::UserSession>, String> {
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

fn test_state() -> Arc<AppState> {
    Arc::new(AppState {
        drive: None,
        cache: None,
        bucket_name: String::new(),
        config: None,
        conn: detached_pool(),
        database_url: String::new(),
        bot_database_manager: stub_database(),
        session_manager: stub_session(),
        metrics_collector: botcore::shared::analytics::MetricsCollector::new(),
        channels: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
        response_channels: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
        active_streams: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
        hear_channels: Arc::new(std::sync::Mutex::new(HashMap::new())),
        web_adapter: stub_adapter(),
        voice_adapter: stub_adapter(),
        kb_manager: None,
        script_runner: None,
        task_engine: None,
        task_scheduler: None,
        extensions: Default::default(),
        attendant_broadcast: None,
        task_progress_broadcast: None,
        billing_alert_broadcast: None,
        task_manifests: Arc::new(std::sync::RwLock::new(HashMap::new())),
        terminal_manager: None,
        project_service: None,
        legal_service: None,
        jwt_manager: None,
        auth_provider_registry: None,
        rbac_manager: None,
        auth_service: None,
        llm_provider: None,
        dynamic_llm_provider: None,
        start_bas_guards: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
        pending_stream_responses: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
        pending_citations: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
    })
}

#[tokio::test]
async fn the_handler_refuses_to_read_another_users_permissions() {
    let state = test_state();
    let caller_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();
    let response = get_effective_permissions(State(state), caller(caller_id), Path(target_id))
        .await
        .into_response();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = body_text(response).await;
    assert_eq!(body, "forbidden");
    assert!(
        !body.contains(&target_id.to_string()),
        "target user id leaked in the denial: {body}"
    );
}

// The handler calls this gate before it touches the database. Proving the gate
// accepts the caller's own id and an administrator proves the rule it applies.
#[tokio::test]
async fn self_service_caller_cannot_read_another_users_permissions() {
    let caller_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();
    let response = match authorize_permission_read(&caller(caller_id), target_id) {
        Ok(resolved) => panic!("caller resolved another user's permissions: {resolved}"),
        Err(response) => response,
    };
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = body_text(response).await;
    assert_eq!(body, "forbidden");
    assert!(
        !body.contains(&target_id.to_string()),
        "target user id leaked in the denial: {body}"
    );
}

#[test]
fn self_service_caller_still_reads_their_own_permissions() {
    let caller_id = Uuid::new_v4();
    match authorize_permission_read(&caller(caller_id), caller_id) {
        Ok(target) => assert_eq!(target, caller_id),
        Err(_) => panic!("a caller must still read their own permissions"),
    }
}

#[test]
fn an_admin_may_read_another_users_permissions() {
    let admin_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();
    let admin = caller(admin_id).with_role(Role::Admin);
    match authorize_permission_read(&admin, target_id) {
        Ok(target) => assert_eq!(target, target_id),
        Err(_) => panic!("an administrator may inspect any user's permissions"),
    }
}

#[tokio::test]
async fn an_anonymous_caller_cannot_read_any_permissions() {
    let response = match authorize_permission_read(&AuthenticatedUser::anonymous(), Uuid::new_v4())
    {
        Ok(resolved) => panic!("anonymous caller resolved permissions: {resolved}"),
        Err(response) => response,
    };
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_text(response).await, "forbidden");
}
