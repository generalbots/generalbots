use std::sync::Arc;

use botcore::shared::state::AppState;
use uuid::Uuid;

use crate::core::bot::runs::caps::RunCaps;
use crate::core::bot::runs::caps_resolve::resolve_for_run;

/// Per-run budget (tokens + wall clock).
///
/// The stored per-bot settings (**Settings → Limits**, `run-max-tokens` /
/// `run-max-seconds`) override the platform default, and the most restrictive
/// non-zero RBAC group policy can only tighten the result. 0 means unlimited
/// everywhere (#1696, #3237).
///
/// The websocket stream and the pipeline must resolve the caps identically, so
/// this is the one implementation both call: [`resolve_for_run`].
pub(super) fn resolve(state: &Arc<AppState>, bot_uuid: Uuid, user_id: Uuid) -> RunCaps {
    resolve_for_run(state, bot_uuid, user_id)
}
