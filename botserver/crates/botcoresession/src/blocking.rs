//! #3280 — run session-manager work on the blocking pool.
//!
//! The session manager is synchronous Diesel: acquiring a pooled connection may
//! wait for a free one and the queries are blocking. Calling it directly from
//! an async task pins a Tokio worker for the duration, so a slow conversation
//! history read steals a worker from lightweight requests. [`run_session_task`]
//! moves that wait to the blocking pool, where it costs no worker, and the
//! manager itself is shared without a lock, so unrelated sessions run
//! concurrently.

use std::sync::Arc;

use botlib::traits::SessionManagerService;

/// Runs `task` against `manager` on the blocking pool.
///
/// The error type mirrors the trait (`String`); a panicking or cancelled
/// blocking task is reported as an error instead of unwinding into the caller.
pub async fn run_session_task<R, F>(
    manager: &Arc<dyn SessionManagerService>,
    task: F,
) -> Result<R, String>
where
    R: Send + 'static,
    F: FnOnce(&dyn SessionManagerService) -> Result<R, String> + Send + 'static,
{
    let manager = Arc::clone(manager);
    match tokio::task::spawn_blocking(move || task(manager.as_ref())).await {
        Ok(result) => result,
        Err(join_error) => Err(format!("session task failed: {join_error}")),
    }
}

#[cfg(test)]
mod run_session_task_tests;
