//! Offline regression for issue #4536.
//!
//! A successful HTTP response is not a session.  The signup page must keep
//! awaiting-verification/setup responses on the form and only redirect when
//! the server reports a ready account with a non-empty token.

#![cfg(any(
    feature = "runner",
    feature = "site",
    feature = "tools",
    feature = "audit"
))]

use std::fs;

#[test]
fn signup_completion_requires_ready_state_and_token() {
    let source = fs::read_to_string("../../botui/ui/login/js/cloud-auth.js")
        .expect("cloud auth source must be available");
    assert!(source.contains("const canCompleteSignup"));
    assert!(source.contains("signupState.ready && typeof data.token === 'string'"));
    assert!(source.contains("data.ready === true && typeof data.token === 'string'"));
    assert!(source.contains("if (!canCompleteSignup)"));
    assert!(source.contains("signupState && signupState.verificationRequired"));
}

#[test]
fn signup_resume_classifies_verification_as_not_ready() {
    let source = fs::read_to_string("../../botui/ui/login/js/signup-resume.js")
        .expect("signup resume source must be available");
    assert!(source.contains("state === \"awaiting_verification\""));
    assert!(source.contains("var ready = data.ready === true && state === \"ready\""));
}
