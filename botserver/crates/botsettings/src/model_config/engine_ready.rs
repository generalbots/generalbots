//! The engine a local model needs, installed on demand.
//!
//! A fresh desktop install has no engine in `stack/bin/llm`: the first local
//! model that is downloaded or activated installs it through the same job
//! the Settings button starts, so `/api/llm/runtime/status` reports its
//! progress and its failure code.

use std::sync::Arc;
use std::time::Duration;

use super::engine_update;
use super::local_runtime::{new_job, run_install, InstallJob, INSTALL_JOB, STATE_RUNNING};

/// The install job a local model has to wait for: the install or update that
/// is running, or a first install started now when no engine is on disk.
/// `None` when the engine is installed and nothing is replacing it.
pub(super) fn job_to_wait_for() -> Option<Arc<InstallJob>> {
    let mut guard = INSTALL_JOB.lock().ok()?;
    if let Some(job) = guard.as_ref().filter(|job| job.state() == STATE_RUNNING) {
        return Some(Arc::clone(job));
    }
    if engine_update::server_binary().is_some() {
        return None;
    }
    log::info!("[model_config] no local engine on disk; installing it for the local model");
    let job = new_job(false);
    *guard = Some(Arc::clone(&job));
    let runner = Arc::clone(&job);
    tokio::spawn(async move { run_install(runner, String::new(), String::new()).await });
    Some(job)
}

/// Make sure the engine is on disk before a local model starts: install it
/// when it is missing, or wait for the install or update already running.
/// `Err` is the failure code for the client.
pub(crate) async fn ensure_engine() -> Result<(), &'static str> {
    let job = job_to_wait_for();
    if let Some(job) = &job {
        while job.state() == STATE_RUNNING {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }
    if engine_update::server_binary().is_some() {
        return Ok(());
    }
    Err(outcome_code(job.map(|job| job.snapshot().code)))
}

/// The code a finished job left, or the generic install failure.
fn outcome_code(code: Option<&'static str>) -> &'static str {
    code.filter(|code| !code.is_empty()).unwrap_or(engine_update::CODE_INSTALL_FAILED)
}

/// Start installing the engine in the background when none is on disk, so it
/// is ready by the time a model download ends.
pub(crate) fn prepare_engine() {
    drop(job_to_wait_for());
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::local_runtime::STATE_FAILED;

    #[tokio::test]
    async fn a_local_model_waits_for_the_engine_install_that_is_running() {
        let running = new_job(false);
        if let Ok(mut guard) = INSTALL_JOB.lock() {
            *guard = Some(Arc::clone(&running));
        }
        let joined = job_to_wait_for().expect("the running install is joined");
        assert_eq!(joined.id, running.id);

        let finisher = Arc::clone(&running);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            finisher.finish(STATE_FAILED, engine_update::CODE_INSTALL_FAILED, "Install failed");
        });
        let outcome = ensure_engine().await;
        assert_eq!(running.state(), STATE_FAILED);
        if engine_update::server_binary().is_some() {
            assert_eq!(outcome, Ok(()));
        } else {
            assert_eq!(outcome, Err(engine_update::CODE_INSTALL_FAILED));
        }
    }

    #[test]
    fn a_failed_job_without_a_code_reports_the_install_failure() {
        assert_eq!(outcome_code(None), engine_update::CODE_INSTALL_FAILED);
        assert_eq!(outcome_code(Some("")), engine_update::CODE_INSTALL_FAILED);
        assert_eq!(outcome_code(Some(engine_update::CODE_ENGINE_IN_USE)), engine_update::CODE_ENGINE_IN_USE);
    }
}
