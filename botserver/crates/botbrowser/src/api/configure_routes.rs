use super::*;

pub fn configure_routes() -> Router<SessionMap> {
    Router::new()
        .route("/api/browser/session", post(create_session))
        .route("/api/browser/session/:id/navigate", post(handle_navigate))
        .route("/api/browser/session/:id/click", post(handle_click))
        .route("/api/browser/session/:id/fill", post(handle_fill))
        .route(
            "/api/browser/session/:id/screenshot",
            get(handle_screenshot),
        )
        .route("/api/browser/session/:id/extract", get(handle_extract))
        .route("/api/browser/session/:id/execute", post(handle_execute))
        .route("/api/browser/session/:id/state", get(handle_state))
        .route("/api/browser/session/:id/agent", post(handle_agent))
        .route("/api/browser/session/:id/agent/ws", get(handle_agent_ws))
        .route("/api/browser/session/:id/stream", get(handle_stream))
        .route("/api/browser/proxy", get(handle_proxy))
        .route("/api/browser/session/:id", delete(handle_close))
        // #1843 — shared container/VM tab strip.
        .route("/api/browser/tabs", get(list_tabs).post(open_tab))
        .route("/api/browser/tabs/:id", delete(close_tab))
        .route("/api/browser/tabs/:id/navigate", post(handle_navigate))
        .route(
            "/api/browser/tabs/:id/screenshot",
            get(handle_screenshot).post(handle_screenshot),
        )
        .route("/api/browser/tabs/:id/back", post(handle_back))
        .route("/api/browser/tabs/:id/forward", post(handle_forward))
        .route("/api/browser/tabs/:id/refresh", post(handle_refresh))
        // #4728 — bookmarks, session history and deterministic fixture.
        .route(
            "/api/browser/bookmarks",
            get(list_bookmarks).post(add_bookmark),
        )
        .route("/api/browser/bookmarks/:id", delete(remove_bookmark))
        .route(
            "/api/browser/history",
            get(list_history)
                .post(record_visit)
                .delete(clear_history),
        )
        .route("/api/browser/history/:id", delete(remove_history_entry))
        .route(
            "/api/browser/fixtures/seed",
            post(seed_fixture),
        )
        .route("/api/browser/fixture", post(seed_fixture))
        .route(
            "/api/browser/vm/:vm/tabs",
            get(list_vm_tabs).post(open_vm_tab),
        )
        .route("/api/browser/vm/:vm/tabs/:id/attach", post(attach_vm_tab))
        .route("/api/browser/vm/:vm/tabs/:id", delete(close_vm_tab))
}
