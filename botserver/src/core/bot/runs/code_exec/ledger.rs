//! Appending code-execution frames to the run timeline (#3097, TS-11).
//!
//! The frames land where every other run frame lands: the append-only
//! `run_events` log of the chat run's thread, sequenced by the *same*
//! `botevents` pipeline the chat turns use. A second pipeline would mint
//! duplicate sequence numbers and silently drop timeline frames, so this module
//! never builds one — it asks for the shared one and writes through the shared
//! run store, exactly as the sandbox ledger of #3093 does.
//!
//! A write is best-effort by design: losing a ledger row must not lose the
//! execution's result, so an unavailable pool or a rejected frame is logged and
//! the run continues. The sanitizer has already kept secrets out of the payload.

use std::sync::Arc;
use std::time::Duration;

use botcore::shared::state::AppState;

use super::trace::{self, CallRecord, CodeTrace};
use crate::core::sandbox::SandboxRegistry;

/// The registry this node built at boot, shared through `AppState`.
///
/// `None` means the node never built one, which is a wiring failure: every
/// sandbox run then fails instead of quietly running somewhere else.
pub async fn registry(state: &Arc<AppState>) -> Option<Arc<SandboxRegistry>> {
    state.extensions.get::<SandboxRegistry>().await
}

/// Wall-clock milliseconds of a duration, saturating instead of overflowing.
#[must_use]
pub fn elapsed_ms(elapsed: Duration) -> u64 {
    u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
}

/// Appends one per-call frame. A rejected frame or an unavailable pool is
/// logged: losing a ledger row must not lose the execution's result.
pub async fn record_call(state: &Arc<AppState>, step: &super::CodeStep, record: &CallRecord) {
    let Ok(mut conn) = state.conn.get() else {
        botlog::safe_warn!(
            "code execution frame not appended: database pool unavailable (run {})",
            step.run_id
        );
        return;
    };
    if let Err(error) = trace::append_call(
        &mut conn,
        crate::core::bot::pipeline::event_sink::pipeline(),
        &step.thread_id,
        &step.run_id,
        record,
        step.bot_id,
        step.user_id,
        step.org_id,
    ) {
        botlog::safe_warn!("code execution call frame not appended: {error}");
    }
}

/// Appends the summary frame of one execution.
pub async fn record_trace(state: &Arc<AppState>, step: &super::CodeStep, trace: &CodeTrace) {
    let Ok(mut conn) = state.conn.get() else {
        botlog::safe_warn!(
            "code execution summary not appended: database pool unavailable (run {})",
            step.run_id
        );
        return;
    };
    if let Err(error) = trace::append_trace(
        &mut conn,
        crate::core::bot::pipeline::event_sink::pipeline(),
        &step.thread_id,
        &step.run_id,
        trace,
        step.bot_id,
        step.user_id,
        step.org_id,
    ) {
        botlog::safe_warn!("code execution summary frame not appended: {error}");
    }
}
