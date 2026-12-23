//! Retry scheduling and restart recovery for the save-back (#3272).
//!
//! A transport failure is retried with exponential backoff inside a bounded
//! budget ([`SaveBackPolicy`]). Every attempt re-authorises the source and
//! regenerates the package from the saved model, and every attempt checks the
//! save *generation* first: once a newer save exists, the old retry is dropped
//! instead of overwriting fresher bytes.

use std::time::Duration;

use super::*;
use super::remote::hash_bytes;

/// Records a terminal failure and returns the outcome the save reports.
pub(super) async fn terminal(
    inner: &WriterInner,
    sheet: &Spreadsheet,
    target: &SaveBackTarget,
    code: SaveBackCode,
    attempts: u32,
    passthrough: Option<PassthroughReport>,
) -> SheetSaveOutcome {
    inner
        .record(sheet, &target.bucket, &target.path, code, attempts, true)
        .await;
    outcome(
        passthrough,
        SaveBackState::Failed {
            code,
            attempts,
            path: target.path.clone(),
        },
    )
}

/// Schedules the bounded retry for a failed attempt (or reports the terminal
/// state when nothing is retryable).
pub(super) async fn schedule(
    inner: &Arc<WriterInner>,
    sheet: &Spreadsheet,
    target: &SaveBackTarget,
    key: &str,
    generation: u64,
    code: SaveBackCode,
    passthrough: Option<PassthroughReport>,
) -> SheetSaveOutcome {
    let attempts = 1u32;
    if !code.is_retryable() || attempts >= inner.policy.max_attempts {
        let code = terminal_code(code);
        return terminal(inner, sheet, target, code, attempts, passthrough).await;
    }
    let state = SaveBackState::PendingRetry {
        code,
        attempts,
        next_retry_in_ms: inner.policy.delay_ms(attempts),
        path: target.path.clone(),
    };
    inner
        .record(sheet, &target.bucket, &target.path, code, attempts, false)
        .await;
    inner.remember(
        key,
        Pending {
            generation,
            state: state.clone(),
            sheet: sheet.clone(),
        },
    );
    spawn(
        Arc::clone(inner),
        key.to_string(),
        generation,
        target.clone(),
        attempts,
    );
    outcome(passthrough, state)
}

/// The typed code a spent budget reports.
fn terminal_code(code: SaveBackCode) -> SaveBackCode {
    if code.is_retryable() {
        SaveBackCode::RetryExhausted
    } else {
        code
    }
}

/// The bounded retry loop of one workbook.
fn spawn(
    inner: Arc<WriterInner>,
    key: String,
    generation: u64,
    target: SaveBackTarget,
    mut attempts: u32,
) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(inner.policy.delay_ms(attempts))).await;
            // Superseded by a newer save, or already finished: nothing to write.
            if !inner.is_current(&key, generation) {
                return;
            }
            let _guard = inner.locks.lock(&key).await;
            let Some(snapshot) = inner.current_retry(&key, generation) else {
                return;
            };
            let attempt = match inner.prepare(&snapshot, &target) {
                Ok(prepared) => {
                    let candidate_hash = hash_bytes(&prepared.bytes);
                    match inner
                        .precheck_upload(&key, &prepared.bucket, &target, &snapshot, &candidate_hash)
                        .await
                    {
                        Ok(true) => Ok(candidate_hash),
                        Ok(false) => inner
                            .put(&prepared.bucket, &target.path, prepared.bytes)
                            .await
                            .map(|()| candidate_hash),
                        Err(code) => Err(code),
                    }
                }
                Err(code) => Err(code),
            };
            match attempt {
                Ok(candidate_hash) => {
                    inner.remember_committed(&key, &candidate_hash);
                    inner.clear_record(&snapshot).await;
                    inner.set_state(
                        &key,
                        generation,
                        SaveBackState::ok(
                            attempts.saturating_add(1),
                            &target.path,
                            target.in_place,
                        ),
                    );
                    return;
                }
                Err(code) => {
                    attempts = attempts.saturating_add(1);
                    if !code.is_retryable() || attempts >= inner.policy.max_attempts {
                        let code = terminal_code(code);
                        inner
                            .record(
                                &snapshot,
                                &target.bucket,
                                &target.path,
                                code,
                                attempts,
                                true,
                            )
                            .await;
                        inner.set_state(
                            &key,
                            generation,
                            SaveBackState::Failed {
                                code,
                                attempts,
                                path: target.path.clone(),
                            },
                        );
                        return;
                    }
                    inner
                        .record(
                            &snapshot,
                            &target.bucket,
                            &target.path,
                            code,
                            attempts,
                            false,
                        )
                        .await;
                    inner.set_state(
                        &key,
                        generation,
                        SaveBackState::PendingRetry {
                            code,
                            attempts,
                            next_retry_in_ms: inner.policy.delay_ms(attempts),
                            path: target.path.clone(),
                        },
                    );
                }
            }
        }
    });
}

/// Reconciles the marker a previous process left behind: the in-memory bytes are
/// gone, so the package is regenerated from the persisted workbook and written
/// once. A spent budget (or a deterministic refusal) answers the terminal state.
pub(super) async fn recover(
    inner: Arc<WriterInner>,
    owner_id: &str,
    sheet_id: &str,
    key: &str,
) -> SaveBackState {
    let record = match inner.journal.load(owner_id, sheet_id).await {
        Ok(Some(record)) => record,
        Ok(None) => return SaveBackState::NoTarget,
        Err(error) => {
            log::warn!("sheet save-back: marker of {sheet_id} unreadable: {error}");
            return SaveBackState::NoTarget;
        }
    };
    if record.terminal {
        return SaveBackState::Failed {
            code: record.code,
            attempts: record.attempts,
            path: record.path,
        };
    }
    let sheet = match inner.load_workbook(owner_id, sheet_id).await {
        Ok(sheet) => sheet,
        Err(error) => {
            log::warn!(
                "sheet save-back: cannot reload {sheet_id} to finish its pending write: {error}"
            );
            return SaveBackState::PendingRetry {
                code: record.code,
                attempts: record.attempts,
                next_retry_in_ms: 0,
                path: record.path,
            };
        }
    };
    let Some(target) = super::super::save_back_target(&sheet) else {
        return SaveBackState::NoTarget;
    };
    let generation = inner.next_generation(key);
    inner.forget(key);
    let spent = record.attempts.max(1);
    let _guard = inner.locks.lock(key).await;

    let prepared = match inner.prepare(&sheet, &target) {
        Ok(prepared) => prepared,
        Err(code) => {
            inner
                .record(&sheet, &target.bucket, &target.path, code, spent, true)
                .await;
            return SaveBackState::Failed {
                code,
                attempts: spent,
                path: target.path,
            };
        }
    };
    let candidate_hash = hash_bytes(&prepared.bytes);
    let attempt = match inner
        .precheck_upload(key, &prepared.bucket, &target, &sheet, &candidate_hash)
        .await
    {
        Ok(true) => Ok(()),
        Ok(false) => {
            inner
                .put(&prepared.bucket, &target.path, prepared.bytes)
                .await
        }
        Err(code) => Err(code),
    };
    match attempt {
        Ok(()) => {
            inner.remember_committed(key, &candidate_hash);
            inner.clear_record(&sheet).await;
            let state = SaveBackState::ok(spent, &target.path, target.in_place);
            inner.remember(
                key,
                Pending {
                    generation,
                    state: state.clone(),
                    sheet,
                },
            );
            state
        }
        Err(code) => {
            let attempts = spent.saturating_add(1);
            let (code, state) = if !code.is_retryable() || attempts >= inner.policy.max_attempts {
                let code = terminal_code(code);
                (
                    code,
                    SaveBackState::Failed {
                        code,
                        attempts,
                        path: target.path.clone(),
                    },
                )
            } else {
                (
                    code,
                    SaveBackState::PendingRetry {
                        code,
                        attempts,
                        next_retry_in_ms: inner.policy.delay_ms(attempts),
                        path: target.path.clone(),
                    },
                )
            };
            let terminal = state.is_failed();
            inner
                .record(
                    &sheet,
                    &target.bucket,
                    &target.path,
                    code,
                    attempts,
                    terminal,
                )
                .await;
            inner.remember(
                key,
                Pending {
                    generation,
                    state: state.clone(),
                    sheet: sheet.clone(),
                },
            );
            if !terminal {
                spawn(
                    Arc::clone(&inner),
                    key.to_string(),
                    generation,
                    target,
                    attempts,
                );
            }
            state
        }
    }
}
