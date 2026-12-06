//! #3280 — the history read must not occupy a Tokio worker.
//!
//! Pure test: a stub manager whose work sleeps, driven from a single-threaded
//! runtime. If the manager were called inline the runtime thread would be
//! blocked and the ticking task could not advance; going through
//! `spawn_blocking` keeps the worker free, so both finish.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use uuid::Uuid;

use super::run_session_task;

#[derive(Debug)]
struct SlowManager;

impl botlib::traits::SessionManagerService for SlowManager {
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
        _session_title: &str,
    ) -> Result<botlib::models::UserSession, String> {
        Err("not used".into())
    }
    fn get_or_create_session_by_id(
        &self,
        _session_id: Uuid,
        _user_id: Uuid,
        _bot_id: Uuid,
        _session_title: &str,
    ) -> Result<botlib::models::UserSession, String> {
        Err("not used".into())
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
    /// Stands in for the slow history query.
    fn get_conversation_history(
        &self,
        _session_id: Uuid,
        _user_id: Uuid,
        _limit: Option<i64>,
    ) -> Result<Vec<(String, String)>, String> {
        std::thread::sleep(Duration::from_millis(200));
        Ok(vec![("user".to_string(), "hello".to_string())])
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

#[test]
fn a_slow_history_read_keeps_the_worker_free() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let manager: Arc<dyn botlib::traits::SessionManagerService> = Arc::new(SlowManager);
        let ticks = Arc::new(AtomicUsize::new(0));

        let ticker = {
            let ticks = Arc::clone(&ticks);
            tokio::spawn(async move {
                for _ in 0..10 {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                    ticks.fetch_add(1, Ordering::SeqCst);
                }
            })
        };

        let history = run_session_task(&manager, |manager| {
            manager.get_conversation_history(Uuid::new_v4(), Uuid::nil(), Some(10))
        })
        .await
        .unwrap();

        // The 200 ms blocking read is still running (or just finished), and the
        // single worker was able to run the ticker meanwhile.
        assert_eq!(history.len(), 1);
        assert!(
            ticks.load(Ordering::SeqCst) > 0,
            "the blocking history read occupied the runtime worker"
        );
        ticker.await.unwrap();
    });
}
