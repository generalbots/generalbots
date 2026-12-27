use axum::Json;

/// `GET /api/whats-new` — the release notes compiled into this build.
///
/// The document is embedded with `include_str!`, so an offline desktop shows
/// the notes for the version it is actually running, never a newer file fetched
/// from the network. `scripts/whats_new.py` writes NEWS.md at release time.
pub async fn get_whats_new() -> impl axum::response::IntoResponse {
    (
        [
            (
                axum::http::header::CONTENT_TYPE,
                "text/markdown; charset=utf-8",
            ),
            (axum::http::header::CACHE_CONTROL, "no-cache"),
        ],
        include_str!("../../../../NEWS.md"),
    )
}

pub async fn get_product_config() -> Json<serde_json::Value> {
    // Optional routes that the suite probes at boot are advertised here so a
    // build without them can skip the request instead of logging a 404 every
    // load (#1693 follow-up). The manifest is always returned.
    let mut value = crate::core::product::get_product_config_json();
    if let Some(object) = value.as_object_mut() {
        // #1793 — BotModels publishes Linux x86_64 and Windows x86_64 boxes;
        // arm64 has none. Report the real media capability (and the reason) so
        // the suite can hide or explain vision/STT/TTS instead of failing when
        // the optional service is not installed.
        object.insert(
            "media_capabilities".to_string(),
            crate::main_module::media_capabilities::media_capabilities_json(
                std::env::consts::OS,
                std::env::consts::ARCH,
            ),
        );
        // #4721 (Q05) — per-format/per-operation Office release gates. This is
        // contract-only metadata (live_proof=not-run): legacy routes remain
        // available, new Rust writers are opt-in/shadow-gated, and native MPP
        // writing stays disabled until a verified desktop round trip exists.
        object.insert(
            "office_release_capabilities".to_string(),
            botsecurity_core::office_release_gates::capabilities_json(),
        );
        // #1841 — the Terminal app needs both the PTY routes and the agent VM
        // that hosts the user's workspace. Advertise the real capability so
        // the launcher can hide the app instead of offering a shell that can
        // only answer "not_found".
        object.insert(
            "terminal_available".to_string(),
            serde_json::json!(cfg!(feature = "terminal") && cfg!(feature = "agent-vm")),
        );
        object.insert(
            "fast_available".into(),
            serde_json::json!(cfg!(feature = "chat")),
        );
        // Whether a chat turn can be grounded on a web search. The assistant
        // shows its switch (Settings > Modelo) only when this is true.
        object.insert(
            "web_search_available".to_string(),
            serde_json::json!(cfg!(any(feature = "research", feature = "web-search"))),
        );
        // #1969 — the desktop client resolves peers and home sites through one
        // fixed relay (`peer.generalbots.org`). Publishing it here keeps the
        // host out of the frontend and out of reach of ad-hoc discovery.
        object.insert(
            "peer".to_string(),
            crate::core::peer_network::global().client_manifest(),
        );
        // `compiled_features` is built in botcore::features (#1811), including
        // consent/vibe/agent-vm. Do not append here: a second copy made the
        // manifest disagree with the Cargo feature set.
        // #1747 — tell the desktop/wizard why terminal, browser and VM actions
        // cannot run. `agent_backend_unavailable` is the operator reason
        // (`null` when available); `agent_runtime_state` is the stable code
        // the UI branches on (unsupported, wsl_missing, distro_missing,
        // runtime_not_installed, ready).
        #[cfg(feature = "agent-vm")]
        {
            let runtime = botagent::runtime_state::agent_runtime();
            object.insert(
                "agent_backend_unavailable".to_string(),
                serde_json::json!(runtime.reason),
            );
            object.insert(
                "agent_runtime_state".to_string(),
                serde_json::json!(runtime.state.code()),
            );
        }
        #[cfg(not(feature = "agent-vm"))]
        object.insert(
            "agent_runtime_state".to_string(),
            serde_json::json!("unsupported"),
        );
    }
    Json(value)
}

pub async fn get_workspace_manifest() -> Json<serde_json::Value> {
    Json(crate::core::product::get_workspace_manifest())
}
