use super::support::{forbid_text, require_match, require_text, suite};

#[test]
fn oauth_callback_success_ui_contract() {
    let form = suite("chat/modules/72_surface_forms.js");
    let renderer = suite("chat/chat-render.js");

    require_text(&form, "gb_oauth_status=connected", "form sends connected status");
    require_match(&renderer, r#"params\.get\("gb_oauth_status"\)"#, "status param read");
    require_match(&renderer, r#"status === "connected""#, "connected branch");
    require_match(&renderer, r#"status === "error""#, "error branch");
    require_match(&renderer, r#"params\.delete\("gb_oauth_status"\)"#, "status param removed");
    require_match(&renderer, r#"setAttribute\("role", "status"\)"#, "banner is live status");
    require_match(&renderer, r"Provider connected successfully\.", "success message");
    require_match(&renderer, r"Provider connection was not completed\.", "error message");
    require_match(&renderer, r#"retry\.href = "/integrations""#, "retry returns to integrations");
    require_match(
        &renderer,
        r#"state && String\(state\.provider_id \|\| ""\) === providerId"#,
        "only matching provider clears resume state",
    );
    require_match(
        &renderer,
        r#"window\.sessionStorage\.removeItem\("gb_oauth_resume"\)"#,
        "resume state consumed",
    );
    forbid_text(&renderer, "retry.href = \"http", "retry stays same-origin");
}
