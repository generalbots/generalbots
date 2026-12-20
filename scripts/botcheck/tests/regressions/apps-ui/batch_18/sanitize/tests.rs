use super::super::support::{list_dir, load};
use super::*;
use regex::Regex;

#[test]
fn hostile_corpus_self_test_passes() {
    assert!(HOSTILE_CORPUS.len() >= 8, "self-test covers remote img/link/@font-face/pixel cases");
    let mut failures: Vec<String> = Vec::new();
    for item in HOSTILE_CORPUS {
        let scrubbed = strip_remote(item.html);
        let cleaned = html(item.html);
        for token in item.forbidden {
            let token = *token;
            if has_token(&scrubbed, token) {
                failures.push(format!("{}: {token} survived stripRemote -> {scrubbed}", item.id));
            }
            if has_token(&cleaned, token) {
                failures.push(format!("{}: {token} survived html() -> {cleaned}", item.id));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "hostile HTML self-test: {} cases, {} failures: {:?}",
        HOSTILE_CORPUS.len(),
        failures.len(),
        failures
    );
}

#[test]
fn fragment_cleaning_keeps_chrome_handlers_and_drops_pixels() {
    let fragment = r#"<div class="mail-content-view"><button onclick="reply()">Reply</button><div class="mail-body"><p>Hi</p><img src="https://tracking.inflection.io/px.gif"></div></div>"#;
    let cleaned = clean_fragment(fragment);
    assert!(
        !cleaned.contains("tracking.inflection.io") && cleaned.contains(r#"onclick="reply()""#),
        "pre-swap fragment loses the pixel but keeps mail chrome handlers: {cleaned}"
    );
}

#[test]
fn inline_handler_values_are_html_and_js_escaped() {
    let attr = escape_js_attr("O'Brien <img src=https://cdn.openai.com/x.png>");
    assert!(
        attr.contains("\\'") && attr.contains("&lt;img") && !attr.contains("<img"),
        "inline-handler values are HTML/JS escaped without breaking apostrophes: {attr}"
    );
}

#[test]
fn shared_policy_and_fail_closed_source_contract() {
    let source = load("botui/ui/suite/mail/modules/00_mail_sanitize.js");
    assert!(source.contains("root.GBSanitize") && source.contains("shared.html(scrubbed)"),
        "shared GBSanitize policy is reused when available");
    assert!(source.contains("escapeText(scrubbed)"), "fails closed when GBSanitize is absent");
    assert!(source.contains("root.GBMailSanitize = API"), "GBMailSanitize is exposed on window");
}

#[test]
fn chrome_files_have_no_external_urls() {
    let external = match Regex::new(r#"(?i)(?:https?:)?//[^\s"')>]+"#) {
        Ok(regex) => regex,
        Err(error) => {
            assert!(false, "external url regex: {error}");
            return;
        }
    };
    let mut relatives: Vec<String> = vec!["mail.html".to_string()];
    for name in list_dir("botui/ui/suite/mail/partials") {
        relatives.push(format!("partials/{name}"));
    }
    relatives.push("mail.css".to_string());
    for name in list_dir("botui/ui/suite/mail/mail") {
        relatives.push(format!("mail/{name}"));
    }
    for relative in relatives {
        let text = load(&format!("botui/ui/suite/mail/{relative}"));
        let matches: Vec<&str> = external.find_iter(&text).map(|m| m.as_str()).collect();
        assert!(
            matches.is_empty(),
            "{relative} has no external URL -> {}",
            matches.join(", ")
        );
    }
}

#[test]
fn page_load_order_includes_both_sanitizers_first() {
    let mail_html = load("botui/ui/suite/mail/mail.html");
    let content_html = load("botui/ui/suite/mail/partials/03_content.html");
    for (name, text) in [("mail.html", mail_html), ("partials/03_content.html", content_html)] {
        assert!(text.contains("chat/chat-sanitize.js"), "{name} loads the shared sanitizer");
        assert!(text.contains("modules/00_mail_sanitize.js"), "{name} loads the Mail sanitizer");
        let sanitizer_at = text.find("modules/00_mail_sanitize.js").unwrap_or(usize::MAX);
        let compose_at = text.find("modules/02_panels_compose.js").unwrap_or(0);
        assert!(
            sanitizer_at < compose_at,
            "{name} loads the Mail sanitizer before HTML insertion code"
        );
    }
}

#[test]
fn signature_and_suggestion_insertion_use_sanitizers() {
    let compose = load("botui/ui/suite/mail/modules/02_panels_compose.js");
    assert!(
        compose.contains("GBMailSanitize.html(sig.content_html)"),
        "signature HTML is sanitized before insertion"
    );
    let extras = load("botui/ui/suite/mail/modules/05_init_extras.js");
    assert!(
        extras.contains("GBMailSanitize.escapeText")
            && extras.contains("GBMailSanitize.escapeJsAttr"),
        "API-produced suggestion text is escaped before insertion"
    );
}
