//! The Settings install job for the local engine (#3087).
//!
//! One job runs at a time. A finished job keeps two things the code alone
//! cannot tell: how long it ran (so the clock stops instead of growing forever)
//! and the reason its last attempt reported, shortened to what the card may
//! show — a signed download URL never leaves the server.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Instant;

use serde::Serialize;

use super::engine_update;

pub(super) static INSTALL_JOB: LazyLock<Mutex<Option<Arc<InstallJob>>>> =
    LazyLock::new(|| Mutex::new(None));

pub(super) struct InstallJob {
    pub(super) id: String,
    state: Mutex<&'static str>,
    started: Instant,
    message: Mutex<String>,
    /// What the job is doing (`engine_update::STAGE_*`).
    stage: Mutex<&'static str>,
    /// Why it failed (`engine_update::CODE_*`), empty otherwise.
    code: Mutex<&'static str>,
    /// What the last attempt reported (attempt label + short cause), empty
    /// otherwise. Shortened here: no signed download URL reaches the page.
    attempt_reason: Mutex<String>,
    /// Milliseconds from the start to the terminal state; `None` while the job
    /// is still running. Persisted so a finished job reports how long it ran.
    finished_ms: Mutex<Option<u64>>,
    /// The job replaces an installed engine.
    update: bool,
    bytes_done: AtomicU64,
    bytes_total: AtomicU64,
}

pub(super) const STATE_RUNNING: &str = "running";
const STATE_DONE: &str = "done";
pub(super) const STATE_FAILED: &str = "failed";

#[derive(Debug, Clone, Serialize)]
pub(super) struct JobSnapshot {
    pub job_id: String,
    pub state: &'static str,
    pub message: String,
    pub stage: &'static str,
    pub code: &'static str,
    /// Why the last attempt failed (`"CPU build: download failed: …"`).
    pub attempt_reason: String,
    pub update: bool,
    /// Frozen when the job reaches a terminal state, so it stops growing.
    pub elapsed_ms: u64,
    /// The frozen value itself; `null` while the job is running.
    pub finished_ms: Option<u64>,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

impl InstallJob {
    pub(super) fn state(&self) -> &'static str {
        self.state.lock().map(|g| *g).unwrap_or(STATE_FAILED)
    }

    pub(super) fn snapshot(&self) -> JobSnapshot {
        let finished = self.finished_ms();
        JobSnapshot {
            job_id: self.id.clone(),
            state: self.state(),
            message: match self.message.lock() {
                Ok(guard) => guard.clone(),
                Err(err) => {
                    log::warn!("install job message lock poisoned: {err}");
                    String::new()
                }
            },
            stage: self.stage.lock().map(|g| *g).unwrap_or(""),
            code: self.code.lock().map(|g| *g).unwrap_or(""),
            attempt_reason: match self.attempt_reason.lock() {
                Ok(guard) => guard.clone(),
                Err(err) => {
                    log::warn!("install job reason lock poisoned: {err}");
                    String::new()
                }
            },
            update: self.update,
            elapsed_ms: finished.unwrap_or_else(|| self.started.elapsed().as_millis() as u64),
            finished_ms: finished,
            bytes_done: self.bytes_done.load(Ordering::Relaxed),
            bytes_total: self.bytes_total.load(Ordering::Relaxed),
        }
    }

    /// How long the job ran, once it reached a terminal state.
    fn finished_ms(&self) -> Option<u64> {
        match self.finished_ms.lock() {
            Ok(guard) => *guard,
            Err(err) => {
                log::warn!("install job clock lock poisoned: {err}");
                None
            }
        }
    }

    fn set_stage(&self, stage: &'static str) {
        if let Ok(mut guard) = self.stage.lock() {
            *guard = stage;
        }
    }

    pub(super) fn finish(&self, state: &'static str, code: &'static str, message: &str) {
        self.finish_with(state, code, message, "");
    }

    /// Record the terminal state, freezing the clock. `reason` is what the last
    /// attempt reported; it is shortened here so the card can show the cause.
    pub(super) fn finish_with(
        &self,
        state: &'static str,
        code: &'static str,
        message: &str,
        reason: &str,
    ) {
        if let Ok(mut guard) = self.finished_ms.lock() {
            if guard.is_none() {
                *guard = Some(self.started.elapsed().as_millis() as u64);
            }
        }
        if let Ok(mut guard) = self.message.lock() {
            *guard = message.to_string();
        }
        if let Ok(mut guard) = self.code.lock() {
            *guard = code;
        }
        if let Ok(mut guard) = self.attempt_reason.lock() {
            *guard = short_reason(reason);
        }
        if let Ok(mut guard) = self.state.lock() {
            *guard = state;
        }
    }
}

pub(super) fn current_install_job() -> (bool, Option<JobSnapshot>) {
    let guard = match INSTALL_JOB.lock() {
        Ok(g) => g,
        Err(_) => return (false, None),
    };
    match guard.as_ref() {
        Some(job) => (job.state() == STATE_RUNNING, Some(job.snapshot())),
        None => (false, None),
    }
}

pub(super) fn new_job(update: bool) -> Arc<InstallJob> {
    Arc::new(InstallJob {
        id: uuid::Uuid::new_v4().to_string(),
        state: Mutex::new(STATE_RUNNING),
        started: Instant::now(),
        message: Mutex::new("Starting install".to_string()),
        stage: Mutex::new(engine_update::STAGE_DOWNLOADING),
        code: Mutex::new(""),
        attempt_reason: Mutex::new(String::new()),
        finished_ms: Mutex::new(None),
        update,
        bytes_done: AtomicU64::new(0),
        bytes_total: AtomicU64::new(0),
    })
}

pub(super) async fn run_install(job: Arc<InstallJob>, gpu_layers: String, ctx_size: String) {
    if job.update {
        let reporter = Arc::clone(&job);
        let stage = move |stage: &'static str| reporter.set_stage(stage);
        match engine_update::update(&stage, &gpu_layers, &ctx_size).await {
            Ok(()) => job.finish(STATE_DONE, "", "Engine updated"),
            Err(failure) => {
                log::error!(
                    "[model_config] engine update failed ({}): {}",
                    failure.code,
                    failure.reason
                );
                job.finish_with(
                    STATE_FAILED,
                    failure.code,
                    "Engine update failed; the previous engine is back",
                    &failure.reason,
                );
            }
        }
        return;
    }
    match engine_update::install().await {
        Ok(()) => {
            log::info!("[model_config] llm runtime installed successfully");
            job.finish(STATE_DONE, "", "Runtime installed successfully");
        }
        Err(reason) => {
            log::error!("[model_config] llm install failed: {reason}");
            job.finish_with(
                STATE_FAILED,
                engine_update::CODE_INSTALL_FAILED,
                "The local engine could not be installed",
                &reason,
            );
        }
    }
}

// ── failure reason shown to the page ─────────────────────────────────────

/// Longest reason kept for the card; the log keeps the whole text.
const MAX_REASON_CHARS: usize = 240;

/// A failed attempt's reason, short enough for the card. Every URL is cut down
/// to its host, so a signed download link (query string, token, credentials)
/// never reaches the page; the rest is the message the attempt produced.
pub(super) fn short_reason(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    loop {
        let hit = ["http://", "https://"]
            .iter()
            .filter_map(|scheme| rest.find(*scheme).map(|at| (at, scheme.len())))
            .min_by_key(|(at, _)| *at);
        let Some((at, scheme_len)) = hit else {
            out.push_str(rest);
            break;
        };
        let url = &rest[at..];
        out.push_str(&rest[..at]);
        out.push_str(&host_of(url, scheme_len));
        let end = url
            .find(|c: char| {
                c.is_whitespace() || matches!(c, ')' | '(' | '"' | '\'' | '<' | '>' | ']')
            })
            .unwrap_or(url.len());
        rest = &url[end..];
    }
    truncate_chars(&out, MAX_REASON_CHARS)
}

/// `https://github.com/ggml-org/x.zip?token=…` → `github.com`.
fn host_of(url: &str, scheme_len: usize) -> String {
    let without_scheme = &url[scheme_len..];
    let end = without_scheme
        .find(|c: char| matches!(c, '/' | '?' | '#'))
        .unwrap_or(without_scheme.len());
    let host = &without_scheme[..end];
    if host.is_empty() {
        "link".to_string()
    } else {
        host.to_string()
    }
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const SIGNED: &str = "CPU build: download failed: error sending request for url (https://github.com/ggml-org/llama.cpp/releases/download/b12483/llama-b12483-bin-win-cpu-x64.zip?X-Amz-Signature=secret&token=abc)";

    #[test]
    fn a_failed_job_reports_the_reason_and_a_frozen_clock() {
        let job = new_job(false);
        job.finish_with(
            STATE_FAILED,
            engine_update::CODE_INSTALL_FAILED,
            "The local engine could not be installed",
            SIGNED,
        );
        let first = job.snapshot();
        std::thread::sleep(Duration::from_millis(30));
        let second = job.snapshot();

        assert_eq!(first.state, STATE_FAILED);
        assert_eq!(first.code, engine_update::CODE_INSTALL_FAILED);
        assert_eq!(
            first.attempt_reason,
            "CPU build: download failed: error sending request for url (github.com)"
        );
        assert!(!first.attempt_reason.contains("X-Amz-Signature"));
        assert!(!first.attempt_reason.contains("token="));
        assert!(first.finished_ms.is_some());
        assert_eq!(first.elapsed_ms, first.finished_ms.unwrap_or(0));
        // The clock stopped: two reads of a finished job report the same run.
        assert_eq!(first.elapsed_ms, second.elapsed_ms);
        assert_eq!(first.finished_ms, second.finished_ms);
    }

    #[tokio::test]
    async fn a_running_job_keeps_counting_and_has_no_reason() {
        let job = new_job(false);
        let first = job.snapshot();
        tokio::time::sleep(Duration::from_millis(40)).await;
        let second = job.snapshot();

        assert_eq!(first.state, STATE_RUNNING);
        assert!(first.finished_ms.is_none());
        assert!(first.attempt_reason.is_empty());
        assert!(
            second.elapsed_ms > first.elapsed_ms,
            "elapsed must keep growing while running: {} then {}",
            first.elapsed_ms,
            second.elapsed_ms
        );
    }

    #[test]
    fn a_long_reason_is_cut_and_every_url_becomes_a_host() {
        let raw = format!(
            "https://cdn.example.com/a/b?k=1 {SIGNED} {}",
            "x".repeat(400)
        );
        let short = short_reason(&raw);
        assert!(short.starts_with("cdn.example.com"));
        assert!(!short.contains("?k="));
        assert!(short.chars().count() <= MAX_REASON_CHARS);
        assert_eq!(short_reason(""), "");
    }
}
