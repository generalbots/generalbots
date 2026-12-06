//! #3280 — regression cover for the session path that used to be serialized.
//!
//! Two properties keep independent sessions off each other's critical path:
//!
//! 1. the in-memory registry gives every conversation its own cell, so holding
//!    one conversation never holds another;
//! 2. the shared handle is a plain `Arc<dyn SessionManagerService>`, so two
//!    callers can be inside the manager at the same time (a process-wide
//!    `tokio::sync::Mutex`, the pre-#3280 shape, made that impossible).
//!
//! Both tests are pure: no database, no pool, no network.

use std::sync::{mpsc, Arc, Barrier};
use std::time::Duration;

use uuid::Uuid;

use crate::session_manager::SessionRegistry;

fn assert_shareable<T: Send + Sync + ?Sized>() {}

/// The handle must be usable from any task/thread without an outer mutex.
#[test]
fn the_session_manager_handle_needs_no_global_lock() {
    assert_shareable::<dyn botlib::traits::SessionManagerService>();
    assert_shareable::<Arc<dyn botlib::traits::SessionManagerService>>();
}

#[test]
fn a_locked_conversation_does_not_block_another_conversation() {
    let registry = Arc::new(SessionRegistry::default());
    let busy = Uuid::new_v4();
    let independent = Uuid::new_v4();

    // Hold the busy conversation's cell for the whole test, as a slow turn
    // would.
    let busy_cell = registry.entry(busy);
    let busy_guard = busy_cell.lock().unwrap();
    assert_eq!(registry.active_count(), 1);

    let (tx, rx) = mpsc::channel();
    let worker_registry = Arc::clone(&registry);
    let worker = std::thread::spawn(move || {
        let cell = worker_registry.entry(independent);
        match cell.lock() {
            Ok(mut state) => state.data = "independent turn".to_string(),
            Err(poisoned) => poisoned.into_inner().data = "independent turn".to_string(),
        }
        tx.send(()).unwrap();
    });

    let finished = rx.recv_timeout(Duration::from_secs(2));
    drop(busy_guard);
    worker.join().unwrap();

    assert!(
        finished.is_ok(),
        "a session waiting on input must not queue an unrelated session (the \
         registry-wide lock convoy #3280 removed)"
    );
    assert_eq!(registry.active_count(), 2);
}

/// Minimal manager: only the methods the shared-handle contract needs.
#[derive(Debug)]
struct BarrierManager {
    barrier: Arc<Barrier>,
}

impl botlib::traits::SessionManagerService for BarrierManager {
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
    /// Blocks until another caller is inside: only reachable when two sessions
    /// may persist at the same time.
    fn save_message(
        &self,
        _session_id: Uuid,
        _user_id: Uuid,
        _role: i32,
        _content: &str,
        _message_type: i32,
    ) -> Result<(), String> {
        self.barrier.wait();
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

#[test]
fn two_sessions_persist_at_the_same_time() {
    let manager: Arc<dyn botlib::traits::SessionManagerService> = Arc::new(BarrierManager {
        barrier: Arc::new(Barrier::new(2)),
    });

    let (tx, rx) = mpsc::channel();
    let mut workers = Vec::new();
    for _ in 0..2 {
        let manager = Arc::clone(&manager);
        let tx = tx.clone();
        workers.push(std::thread::spawn(move || {
            let result = manager.save_message(Uuid::new_v4(), Uuid::nil(), 2, "answer", 1);
            tx.send(result.is_ok()).unwrap();
        }));
    }
    drop(tx);

    let both_inside = rx.recv_timeout(Duration::from_secs(2)).is_ok();
    for worker in workers {
        worker.join().unwrap();
    }
    assert!(
        both_inside,
        "the two saves never met inside the manager: the call path is serialized again"
    );
}
