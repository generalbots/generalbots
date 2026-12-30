use super::super::support::{require_match, require_text, suite};
use super::translator::*;
use super::*;

#[test]
fn setup_source_exports_the_human_vocabulary_helpers() {
    let source = suite(MODULE);
    for needle in [
        "window.GBMailSetup",
        "guardTranslator: guardTranslator",
        "decorateStatusRegion: decorateStatusRegion",
        "senderState: senderState",
        "installNotificationGuard: installNotificationGuard",
        "hasFieldName: hasFieldName",
        "data-mail-setup-action",
    ] {
        require_text(&source, needle, "mail setup exports the tested surface");
    }
    require_match(
        &source,
        r"Add account error\|Sign-in error",
        "toast guard matches account errors",
    );
}

#[test]
fn missing_sender_expired_auth_and_permission_each_get_one_human_next_action() {
    let _source = suite(MODULE);
    for code in FAILURE_CODES {
        let info = describe(code);
        assert_eq!(info.code, *code, "{code} keeps its canonical code");
        assert_eq!(info.tone, "error");
        assert_human_state(&info, code);
    }
    assert_eq!(describe("missing_sender").action, "add-account");
    assert_eq!(describe("auth_expired").action, "retry");
    assert_eq!(describe("permission").action, "add-account");
}

#[test]
fn raw_server_field_names_are_mapped_and_never_echoed() {
    let samples = [
        (
            "The mail account is not configured: set smtp_server, smtp_port, username, password in Settings › Mail.",
            "missing_sender",
        ),
        (
            "Nenhuma conta de e-mail selecionada: configure uma conta (smtp_server, smtp_port, username, password) em Configurações › Mail.",
            "missing_sender",
        ),
        (
            "OAuth2 token expired: auth_mode = oauth2, reconnect in Settings › Mail.",
            "auth_expired",
        ),
        ("403 permission denied for this mailbox", "permission"),
        ("Unknown or expired session token", "auth_expired"),
        (
            "DB connection error: password_encrypted could not be read",
            "load_failed",
        ),
        (
            "Could not reach the mail server mail.pragmatismo.com.br on port 587. Check your connection and retry.",
            "server_unreachable",
        ),
        (
            "Não foi possível contactar o servidor de e-mail. Nada foi enviado.",
            "server_unreachable",
        ),
    ];
    for (raw, expected) in samples {
        let info = describe(raw);
        let label: String = raw.chars().take(30).collect();
        assert_eq!(info.code, expected, "classified {raw:?}");
        assert_human_state(&info, &label);
        assert!(!has_field_name(&format!("{} {}", info.message, info.detail)));
    }
}

#[test]
fn unresolved_placeholders_and_raw_service_answers_are_replaced() {
    let placeholder = text_of(&describe("Failed to send email: { $message }"));
    assert_clean(&placeholder, "unresolved send template");
    assert!(!placeholder.contains('$'));

    let technical = text_of(&describe(
        "The mail account is not configured: set { $keys } in Settings › Mail.",
    ));
    assert_clean(&technical, "unexpanded keys template");
    assert!(!technical.contains("not configured"), "technical sentence is replaced");
    assert!(!technical.contains("smtp"), "no server field leaks into setup copy");

    let internal = describe("EmailError(\"Task join error: panicked at src/x.rs:1\")");
    assert_human_state(&internal, "internal service answer");
    assert_eq!(internal.code, "unknown");
}

#[test]
fn shared_catalog_old_technical_strings_are_guarded() {
    let raw_catalog = [
        (
            "mail-ui-no-account",
            "No mail account is selected: set up an account (smtp_server, smtp_port, username, password) in Settings › Mail.",
        ),
        (
            "mail-ui-not-configured",
            "The mail account is not configured: set { $keys } in Settings › Mail.",
        ),
        (
            "mail-ui-auth-failed",
            "The mail server smtp.example.com rejected the credentials: check the username and password settings of this account.",
        ),
        (
            "mail-ui-oauth-not-connected",
            "The mail account has no OAuth2 token: reconnect the account in Settings › Mail (auth_mode = oauth2).",
        ),
        (
            "mail-ui-unreachable",
            "Could not reach the mail server on port 587: check the smtp_server and smtp_port settings of this account.",
        ),
        ("error-email-send-failed", "Failed to send email: { $message }"),
    ];
    let mut base = GuardedTranslator::raw(&raw_catalog);
    base.guarded = true;
    for &(key, fallback) in raw_catalog.iter() {
        let output = base.call(key, fallback);
        assert_clean(&output, key);
        assert!(
            output.chars().count() >= 15,
            "{key} still returns a sentence: {output}"
        );
    }
    let raw_cause = base.call_with_cause(
        "error-email-send-failed",
        raw_catalog[5].1,
        "The mail account is not configured: set smtp_server, smtp_port, username, password",
    );
    assert_clean(&raw_cause, "guarded send cause");
    assert!(
        raw_cause.contains("Add an email account"),
        "missing sender cause is reported as setup: {raw_cause}"
    );
    let clean_cause = base.call_with_cause(
        "error-email-send-failed",
        raw_catalog[5].1,
        "At least one recipient is required",
    );
    assert_clean(&clean_cause, "clean recipient cause");
    assert!(clean_cause.contains("At least one recipient is required"));
    let unrelated = base.call("mail-ui-something-else", "Fallback sentence");
    assert_eq!(unrelated, "Fallback sentence");
}

#[test]
fn loading_the_module_guards_the_page_translator_idempotently() {
    let _source = suite(MODULE);
    let base = GuardedTranslator::raw(&[(
        "mail-ui-no-account",
        "No mail account is selected: set up an account (smtp_server, smtp_port, username, password).",
    )]);
    let first = base.guard();
    assert!(first.guarded, "installing wraps gbT");
    assert_clean(
        &first.call("mail-ui-no-account", "fallback"),
        "page translator output",
    );
    let second = first.guard();
    assert!(second.guarded, "reloading never nests a second guard");
    assert_eq!(
        second.original_id, first.original_id,
        "reloading keeps one original translator"
    );
}
