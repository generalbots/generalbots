use super::support::{find_index, read, require_match};

#[test]
fn oauth_callback_error_and_cancel_contract() {
    let source = read("botserver/crates/botintegrations/src/oauth/callback.rs");

    let cancel_branch = find_index(
        &source,
        "if let Some(error) = query.error {",
        "provider cancellation/error has an explicit branch",
    );
    let missing_code = find_index(
        &source,
        "let code = query.code.ok_or_else(|| {",
        "missing-code validation follows error handling",
    );
    let success_redirect = find_index(
        &source,
        "Redirect::to(&target).into_response()",
        "success redirect helper exists",
    );

    let cancel_block = &source[cancel_branch..missing_code];
    require_match(cancel_block, r"redirect_to_catalog\(", "cancel returns to catalog");
    require_match(cancel_block, r#""denied""#, "access_denied outcome");
    require_match(cancel_block, r#""failed""#, "other provider error outcome");

    // Legacy JS contract asserted a BAD_REQUEST validation slice here before
    // the cancel branch was changed to a catalog redirect (#3523). Current
    // missing-code validation keeps BAD_REQUEST + Validation and follows it.
    let validation_block = &source[missing_code..];
    require_match(validation_block, r"StatusCode::BAD_REQUEST", "missing code is bad request");
    require_match(
        validation_block,
        r#"IntegrationError::Validation\("missing code"\.to_string\(\)\)"#,
        "missing code validation error",
    );
    assert!(missing_code > cancel_branch, "code exchange follows error handling");
    assert!(
        success_redirect > missing_code,
        "success redirect is after callback validation"
    );
}
