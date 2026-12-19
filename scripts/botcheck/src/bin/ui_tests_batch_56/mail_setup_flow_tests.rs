use super::super::support::{locale, matches, LOCALES};
use super::region::*;
use super::translator::*;
use super::*;

#[test]
fn first_run_sender_states_are_distinguished() {
    let loading = sender_state(&SenderInput {
        loading: true,
        error: None,
        load_failed: false,
        accounts: vec![],
        selected: String::new(),
    });
    assert_eq!(loading.code, "loading");
    assert_eq!(loading.tone, "status");
    assert_eq!(loading.action, "none");
    assert_clean(&loading.message, "loading message");

    let empty = sender_state(&SenderInput {
        loading: false,
        error: None,
        load_failed: false,
        accounts: vec![],
        selected: String::new(),
    });
    assert_eq!(empty.code, "missing_sender");
    assert_eq!(empty.action, "add-account");

    let unselected = sender_state(&SenderInput {
        loading: false,
        error: None,
        load_failed: false,
        accounts: vec!["a1".to_string()],
        selected: String::new(),
    });
    assert_eq!(unselected.code, "account_not_selected");
    assert_eq!(unselected.action, "choose-account");
    assert_clean(
        &format!("{} {}", unselected.message, unselected.detail),
        "choose-account state",
    );

    let ready = sender_state(&SenderInput {
        loading: false,
        error: None,
        load_failed: false,
        accounts: vec!["a1".to_string()],
        selected: "a1".to_string(),
    });
    assert_eq!(ready.code, "ready");
    assert_eq!(ready.action, "none");

    let failed = sender_state(&SenderInput {
        loading: false,
        error: Some("load_failed".to_string()),
        load_failed: false,
        accounts: vec![],
        selected: String::new(),
    });
    assert_eq!(failed.code, "load_failed");
    assert_eq!(failed.action, "retry");
}

#[test]
fn add_account_and_retry_are_reachable_from_a_status_region() {
    let mut missing = Region::default();
    let missing_state = apply_to(&mut missing, "missing_sender");
    assert!(missing.text.contains("Add an email account"));
    assert_eq!(missing.children.len(), 1, "exactly one next action");
    assert_eq!(missing.children[0].text, "Add account");
    assert_eq!(missing.children[0].action, "add-account");
    assert_eq!(missing_state.action, "add-account");
    assert_clean(&missing.children[0].text, "Add account button");

    let mut auth = Region::default();
    apply_to(&mut auth, "auth_expired");
    assert_eq!(auth.children.len(), 1);
    assert_eq!(auth.children[0].text, "Retry");
    assert_eq!(auth.children[0].action, "retry");
    assert_clean(&auth.children[0].text, "Retry button");
}

#[test]
fn composer_status_with_setup_text_gains_exactly_one_next_action() {
    let mut status = Region::default();
    status.set_text(&describe("missing_sender").message);
    decorate_status_region(&mut status);
    assert_eq!(status.children.len(), 1);
    assert_eq!(status.children[0].text, "Add account");
    decorate_status_region(&mut status);
    assert_eq!(status.children.len(), 1, "decorating twice never duplicates");

    status.set_text(&describe("auth_expired").message);
    decorate_status_region(&mut status);
    assert_eq!(status.children.len(), 1);
    assert_eq!(status.children[0].text, "Retry");
    assert_clean(&status.children[0].text, "auto Retry button");

    status.set_text("Ordinary status text");
    decorate_status_region(&mut status);
    assert!(status.children.is_empty(), "unrelated status gets no action");
}

#[test]
fn add_account_toast_never_repeats_server_field_names() {
    let mut seen = Vec::new();
    let toast = guarded_notification(
        "Add account error: Could not connect to imap.example.com: auth_mode = oauth2, smtp_server, smtp_port, username, password",
        "error",
    );
    seen.push(toast);
    assert_eq!(seen.len(), 1);
    assert_clean(&seen[0].0, "add-account toast");
    assert!(
        seen[0].0.contains("expired") || seen[0].0.contains("rejected"),
        "raw connection answer becomes sign-in message: {}",
        seen[0].0
    );
    let success = guarded_notification("Email account added", "success");
    assert_eq!(success.0, "Email account added");
    assert_eq!(success.1, "success");
}

#[test]
fn shipped_catalogs_carry_human_setup_messages_without_server_field_names() {
    for locale_code in LOCALES {
        let errors = locale(locale_code, "errors.ftl");
        let email = locale(locale_code, "email.ftl");
        for field in [
            "smtp_server",
            "smtp_port",
            "auth_mode",
            "imap_server",
            "password_encrypted",
        ] {
            assert!(
                !errors.contains(field),
                "{locale_code} errors.ftl must not name {field}"
            );
        }
        for key in ["mail-ui-no-account", "mail-ui-auth-failed", "mail-ui-unreachable"] {
            assert!(
                matches(&errors, &format!(r"(?m)^{key}\s*=")),
                "{locale_code} defines {key}"
            );
        }
        for key in [
            "mail-setup-missing-sender",
            "mail-setup-auth-expired",
            "mail-setup-permission",
        ] {
            assert!(
                matches(&email, &format!(r"(?m)^{key}\s*=")),
                "{locale_code} defines {key}"
            );
        }
    }
}
