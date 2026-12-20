use super::support::{require_match, require_text, suite};

#[test]
fn oauth_resume_persistence_contract() {
    let source = suite("chat/modules/72_surface_forms.js");
    require_match(
        &source,
        r"window\.sessionStorage\.setItem\(resumeKey, JSON\.stringify\(resumeState\)\)",
        "resume state stored in session storage",
    );
    require_match(
        &source,
        r#"provider_id: String\(profile\.id \|\| ""\)"#,
        "provider id persisted",
    );
    require_text(
        &source,
        "var resumeTarget = resumePath + \"?gb_oauth_resume=\"",
        "resume target carries marker",
    );
    require_text(
        &source,
        "var resumePath = \"/suite/partials/chat.html\"",
        "default chat partial resume path",
    );
    require_match(&source, r"window\.location\.pathname", "current chat pathname preserved");
    require_match(&source, r"encodeURIComponent\(resumeTarget\)", "resume target encoded");
    require_match(&source, r"session storage", "session storage fallback documented");
}
