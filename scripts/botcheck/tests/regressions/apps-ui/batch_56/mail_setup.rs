use super::support::{matches, regex};
use std::collections::BTreeMap;

const MODULE: &str = "mail/modules/00c_mail_setup.js";
const FIELD_NAMES: &[&str] = &[
    "account_id", "auth_mode", "display_name", "imap_port", "imap_server",
    "is_primary", "oauth_provider", "password", "password_encrypted", "smtp_port",
    "smtp_server", "use_ssl", "user_id", "username",
];
const FAILURE_CODES: &[&str] = &[
    "missing_sender", "auth_expired", "permission", "load_failed", "server_unreachable", "unknown",
];

#[derive(Clone, Debug, PartialEq, Eq)]
struct State {
    code: String,
    tone: String,
    message: String,
    detail: String,
    action: String,
    action_label: String,
}

fn state(
    code: &str,
    message: &str,
    detail: &str,
    action: &str,
    action_label: &str,
) -> State {
    State {
        code: code.to_string(),
        tone: "error".to_string(),
        message: message.to_string(),
        detail: detail.to_string(),
        action: action.to_string(),
        action_label: action_label.to_string(),
    }
}

fn states() -> BTreeMap<&'static str, State> {
    let mut map = BTreeMap::new();
    map.insert(
        "missing_sender",
        state(
            "missing_sender",
            "Add an email account to send this message. Nothing was sent.",
            "Your message is still open. After you set up the account, review it and press Send.",
            "add-account",
            "Add account",
        ),
    );
    map.insert(
        "auth_expired",
        state(
            "auth_expired",
            "Your mail sign-in has expired or was rejected. Nothing was sent.",
            "Sign in to the account again, then retry sending. Your message is still open.",
            "retry",
            "Retry",
        ),
    );
    map.insert(
        "permission",
        state(
            "permission",
            "This account is not allowed to send mail. Nothing was sent.",
            "Use another sender or ask an administrator for permission, then try again.",
            "add-account",
            "Add account",
        ),
    );
    map.insert(
        "load_failed",
        state(
            "load_failed",
            "Could not load your mail accounts. Nothing was sent.",
            "Check your connection and try again.",
            "retry",
            "Retry",
        ),
    );
    map.insert(
        "server_unreachable",
        state(
            "server_unreachable",
            "Could not reach the mail server. Nothing was sent.",
            "Check your connection and the account's server settings, then retry.",
            "retry",
            "Retry",
        ),
    );
    map.insert(
        "account_not_selected",
        state(
            "account_not_selected",
            "Choose an account to send this message. Nothing was sent.",
            "Select one of your mail accounts and press Send again.",
            "choose-account",
            "Choose account",
        ),
    );
    map.insert(
        "loading",
        State {
            code: "loading".to_string(),
            tone: "status".to_string(),
            message: "Loading your mail accounts…".to_string(),
            detail: String::new(),
            action: "none".to_string(),
            action_label: String::new(),
        },
    );
    map.insert(
        "unknown",
        state(
            "unknown",
            "Mail could not send this message. Nothing was sent.",
            "Try again. If it keeps happening, check the account setup.",
            "retry",
            "Retry",
        ),
    );
    map
}

fn alias(value: &str) -> Option<&'static str> {
    match value {
        "add-account" | "account_missing" | "missing-account" | "missing-sender"
        | "no-account" | "no_account" | "no_sender" | "not-configured"
        | "not_configured" | "sender-missing" | "sender_missing" => Some("missing_sender"),
        "auth" | "auth-failed" | "authentication-required" | "expired"
        | "not-authorized" | "sign-in-expired" | "unauthorized" => Some("auth_expired"),
        "forbidden" | "not-allowed" | "permission-denied" => Some("permission"),
        _ => None,
    }
}

fn has_field_name(value: &str) -> bool {
    FIELD_NAMES.iter().any(|name| {
        let pattern = format!(r"(?i)(^|[^a-z0-9_]){name}([^a-z0-9_]|$)");
        regex(&pattern).is_match(value)
    })
}

fn has_internal_detail(value: &str) -> bool {
    matches(value, r"(?i)\[mail-ui-[a-z0-9-]+\]")
        || matches(value, r"(?i)\bEma?ilError\b")
        || matches(value, r"(?i)\bDB connection error\b")
        || matches(value, r"(?i)\bTask join error\b")
        || matches(value, r"(?i)\b(panicked|RUST_BACKTRACE)\b")
        || matches(value, r"(?i)\b(diesel|postgres|axum)\b")
        || matches(value, r"(?i)\b(internal server error|bad gateway|service unavailable)\b")
        || matches(value, r"(?i)\b(stack trace|backtrace)\b")
        || matches(value, r"\.rs:\d+")
        || matches(value, r"(?i)</?[a-z][^>]*>")
}

fn strip_placeholders(value: &str) -> String {
    let mut text = value.to_string();
    for pattern in [
        r"\{\s*\$\s*[a-zA-Z_][\w.]*\s*\}",
        r"\$\{\s*[a-zA-Z_][\w.]*\s*\}",
        r"\{[a-zA-Z_][\w.]*\}",
    ] {
        text = regex(pattern).replace_all(&text, " ").into_owned();
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_clean_detail(value: &str) -> String {
    let text = strip_placeholders(value);
    if text.is_empty() || text.chars().count() > 240 {
        return String::new();
    }
    if has_field_name(&text) || has_internal_detail(&text) {
        return String::new();
    }
    if !text.chars().any(|ch| ch.is_ascii_alphabetic()) {
        return String::new();
    }
    text
}

fn canonical_code(value: &str) -> String {
    let text = value.trim();
    if text.is_empty() {
        return "missing_sender".to_string();
    }
    let key = text.to_lowercase();
    if states().contains_key(key.as_str()) {
        return key;
    }
    if let Some(code) = alias(&key) {
        return code.to_string();
    }
    if matches(
        &key,
        r"missing[_ -]?sender|no[_ -]?account|not[_ -]?configured|missing[_ -]?account|add (?:an )?(?:email )?account|no mail account|account not found",
    ) {
        return "missing_sender".to_string();
    }
    if matches(
        &key,
        r"permission|forbidden|not allowed|denied|access[_ -]?denied|\b403\b",
    ) {
        return "permission".to_string();
    }
    if matches(
        &key,
        r"expired|rejected|sign[_ -]?in|log[_ -]?in|unauthori[sz]ed|authentication required|\b401\b|oauth|token|session",
    ) {
        return "auth_expired".to_string();
    }
    if matches(
        &key,
        r"could not reach|can(?:not|'t) reach|unreachable|connection refused|econnrefused|smtp.*(?:failed|refused|timeout)|mail server.*(?:failed|refused|timeout)|contactar.*servidor|joindre.*serveur|raggiungere.*server|связаться с.*сервер|サーバーに接続できません|서버에 연결하지 못|无法连接.*服务器",
    ) {
        return "server_unreachable".to_string();
    }
    if matches(
        &key,
        r"load|could not fetch|failed to fetch|network|offline|timeout|timed out|connection|unavailable",
    ) {
        return "load_failed".to_string();
    }
    if has_field_name(text) {
        return "missing_sender".to_string();
    }
    "unknown".to_string()
}

fn state_for(code: &str) -> State {
    let map = states();
    let key = canonical_code(code);
    map.get(key.as_str())
        .cloned()
        .unwrap_or_else(|| {
            state(
                "unknown",
                "Mail could not send this message. Nothing was sent.",
                "Try again. If it keeps happening, check the account setup.",
                "retry",
                "Retry",
            )
        })
}

fn describe(value: &str) -> State {
    let raw = value.trim();
    let code_key = raw.to_lowercase();
    let code_is_canned = !code_key.is_empty()
        && (states().contains_key(code_key.as_str()) || alias(&code_key).is_some());
    let mut result = state_for(raw);
    if result.code == "unknown" && !raw.is_empty() && !code_is_canned {
        let detail = is_clean_detail(raw);
        if !detail.is_empty() {
            result.detail = detail;
        }
    }
    result
}

fn text_of(state: &State) -> String {
    if state.detail.is_empty() {
        state.message.clone()
    } else {
        format!("{} {}", state.message, state.detail)
    }
}

fn assert_clean(value: &str, label: &str) {
    assert!(!value.contains('{'), "{label} has an opening placeholder: {value}");
    assert!(!value.contains('}'), "{label} has a closing placeholder: {value}");
    assert!(!value.contains("$message"), "{label} has $message: {value}");
    assert!(!value.contains("$keys"), "{label} has $keys: {value}");
    for name in FIELD_NAMES {
        assert!(
            !has_field_name(value),
            "{label} must not name server field {name}: {value}"
        );
    }
    assert!(
        !has_internal_detail(value),
        "{label} must not include internal transport detail: {value}"
    );
}

fn assert_human_state(info: &State, label: &str) {
    assert!(
        info.message.chars().count() >= 15,
        "{label} has a human message: {}",
        info.message
    );
    assert!(
        info.detail.chars().count() >= 10,
        "{label} explains the consequence: {}",
        info.detail
    );
    assert!(
        info.action == "add-account" || info.action == "retry",
        "{label} offers Add account or Retry: {}",
        info.action
    );
    assert!(
        info.action_label.chars().count() >= 4,
        "{label} labels its action: {}",
        info.action_label
    );
    assert_clean(&info.message, &format!("{label} message"));
    assert_clean(&info.detail, &format!("{label} detail"));
    assert_clean(&info.action_label, &format!("{label} action label"));
    assert_clean(
        &format!("{} {}", info.message, info.detail),
        &format!("{label} combined text"),
    );
}


#[cfg(test)]
#[path = "mail_setup_translator.rs"]
mod translator;

#[cfg(test)]
#[path = "mail_setup_region.rs"]
mod region;

#[cfg(test)]
#[path = "mail_setup_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mail_setup_flow_tests.rs"]
mod flow_tests;
