//! `/api/ai-accounts` — per-user AI account status (#1654/#1656).
//!
//! Credentials never pass through this API: Claude stays in the agent VM and
//! ChatGPT tokens live in Vault. Connect/reconnect return an actionable error
//! until the provider-specific flows (#1652/#1653) are available.
//!
//! `handlers` carries the status/list surface, `claude` the Claude Code login
//! flows, `use_for` the Vibe/chat assignment and `shared` the common helpers.

mod antigravity;
mod claude;
mod codex;
mod device_pairing;
mod free;
mod handlers;
mod pairing_devices;
mod pairing_http;
mod models;
mod shared;
mod use_for;

pub use antigravity::{antigravity_code, AntigravityCodeBody};
pub use claude::{claude_code, ClaudeCodeBody};
pub use codex::{codex_code, CodexCodeBody};
pub use device_pairing::{
    list_devices, pair_approve, pair_cancel, pair_claim, pair_deny, pair_start, pair_status,
    revoke_device, PairActionBody, PairClaimBody, PairDenyBody, PairStartBody, PairStatusQuery,
};
pub use free::{pair_free, pair_free_refresh, PairBody, RefreshPairBody};
pub use handlers::{connect, disconnect, list, reconnect, status};
pub use models::{list_models, save_models, EnabledModelsBody};
pub use use_for::{use_for_chat, use_for_vibe, UseForVibeBody};

use std::sync::Arc;

use axum::routing::{get, post};
use axum::Router;
use botcore::shared::state::AppState;

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/ai-accounts", get(list))
        .route("/api/ai-accounts/:provider/connect", post(connect))
        .route("/api/ai-accounts/:provider/reconnect", post(reconnect))
        .route("/api/ai-accounts/:provider/status", post(status))
        .route("/api/ai-accounts/:provider/disconnect", post(disconnect))
        .route(
            "/api/ai-accounts/:provider/models",
            get(list_models).put(save_models),
        )
        .route(
            "/api/ai-accounts/:provider/use-for-vibe",
            post(use_for_vibe),
        )
        .route(
            "/api/ai-accounts/:provider/use-for-chat",
            post(use_for_chat),
        )
        .route("/api/ai-accounts/free/pair", post(pair_free))
        .route(
            "/api/ai-accounts/free/pair/refresh",
            post(pair_free_refresh),
        )
        // #4638 — device pairing for login (QR/device authorization generated
        // from an already signed-in page).
        .route("/api/auth/pair/start", post(pair_start))
        .route("/api/auth/pair/status", get(pair_status))
        .route("/api/auth/pair/claim", post(pair_claim))
        .route("/api/auth/pair/approve", post(pair_approve))
        .route("/api/auth/pair/deny", post(pair_deny))
        .route("/api/auth/pair/cancel", post(pair_cancel))
        .route("/api/auth/devices", get(list_devices))
        .route(
            "/api/auth/devices/:device_id/revoke",
            post(revoke_device),
        )
        .route(
            "/api/auth/devices/:device_id",
            axum::routing::delete(revoke_device),
        )
        .route("/api/auth/pair/devices", get(list_devices))
        .route(
            "/api/auth/pair/devices/:grant_id/revoke",
            post(revoke_device),
        )
        .route("/api/ai-accounts/claude-code/code", post(claude_code))
        .route("/api/ai-accounts/codex-cli/code", post(codex_code))
        .route("/api/ai-accounts/antigravity/code", post(antigravity_code))
}
