use super::support::{require_match, suite};

#[test]
fn oauth_resume_cleanup_contract() {
    let source = suite("chat/chat-render.js");
    require_match(&source, r"gb_oauth_resume", "resume marker read");
    require_match(&source, r"state\.provider_id", "provider id checked against stored state");
    require_match(
        &source,
        r#"sessionStorage\.removeItem\("gb_oauth_resume"\)"#,
        "resume state removed after consumption",
    );
    require_match(&source, r"history\.replaceState", "query cleaned from history");
    require_match(&source, r#"params\.delete\("gb_oauth_resume"\)"#, "resume param removed");
}
