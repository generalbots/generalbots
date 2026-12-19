use super::support::{require_match, require_text, suite};

#[test]
fn oauth_acceptance_source_contract() {
    let callback = read_callback();
    let mod_rs = super::support::read("botserver/crates/botintegrations/src/oauth/mod.rs");
    let form = suite("chat/modules/72_surface_forms.js");

    // Legacy JS asserted these patterns in callback.rs; #3628 moved the
    // local-path guard into oauth/mod.rs with a stricter contract. The port
    // checks the current equivalents and keeps the provider-scope checks.
    reject_hostile_returns(&mod_rs);
    require_text(
        &callback,
        "let return_to = safe_return_to(payload.get(\"r\").and_then(Value::as_str));",
        "callback uses safe_return_to",
    );
    require_text(
        &mod_rs,
        "pub(crate) const DEFAULT_RETURN_TO: &str = \"/integrations\";",
        "default integration catalog path",
    );
    require_match(
        &callback,
        r#"value\.starts_with\("https://"\) \|\| value\.starts_with\("http://localhost"\)"#,
        "state base restricted to trusted origin",
    );
    require_match(&form, r"encodeURIComponent\(resumeTarget\)", "resume target encoded");
    require_text(&form, "gb_oauth_resume=", "resume marker carried");
    require_text(&form, "gb_oauth_status=connected", "connected status carried");
}

fn read_callback() -> String {
    super::support::read("botserver/crates/botintegrations/src/oauth/callback.rs")
}

fn reject_hostile_returns(mod_rs: &str) {
    require_match(mod_rs, r"chars\.next\(\) == Some\('/'\)", "only a leading slash accepted");
    require_match(mod_rs, r"DEFAULT_RETURN_TO\.to_string\(\)", "fallback to catalog");
}
