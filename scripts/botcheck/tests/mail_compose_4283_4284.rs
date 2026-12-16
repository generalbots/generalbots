//! Rust botcheck regression contracts for Mail issue #4283 (format toggles)
//! and #4284 (default signature failure/retry handling).

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn require(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing {needle:?}");
}

fn reject(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: forbidden {needle:?}");
}

#[test]
fn compose_marks_toggle_instead_of_nesting() {
    let compose = read("botui/ui/suite/mail/modules/01_compose.js");
    for needle in [
        "MAIL_FORMAT_TAGS",
        "function formatSpec(",
        "function isMarkNode(",
        "function splitPath(",
        "function stripMark(",
        "function mergeMarks(",
        "function insertNodeAtOffset(",
        "function updateFormatButtons(",
        "function formatText(command)",
        "if (!insideBody(range.startContainer, body)",
        "if (!(event.ctrlKey || event.metaKey) || event.altKey) return;",
        "if (key === \"b\" ?",
        "formatText(command);",
        "window.formatText = formatText;",
        "mailFormatHistory",
        "preventDefault(); event.stopPropagation();",
    ] {
        if needle == "if (key === \"b\" ?" {
            require(
                &compose,
                "key === \"b\" ? \"bold\" : key === \"i\" ? \"italic\" : key === \"u\" ? \"underline\"",
                "keyboard shortcuts",
            );
        } else {
            require(&compose, needle, "compose formatting");
        }
    }
    reject(&compose, "range.surroundContents(el)", "compose formatting");
    reject(&compose, "range.extractContents()", "compose formatting");
    require(
        &compose,
        "button.setAttribute(\"aria-pressed\", active[name] ? \"true\" : \"false\");",
        "compose formatting",
    );
    let templates = read("botui/ui/suite/mail/mail-templates.js");
    for command in ["mail.bold", "mail.italic", "mail.underline"] {
        let marker = format!("data-gb-command=\"{command}\"");
        let at = templates.find(&marker).expect("format button marker");
        let button_end = templates[at..]
            .find("</button>")
            .map(|offset| at + offset)
            .unwrap_or(templates.len());
        assert!(
            templates[at..button_end].contains("aria-pressed=\"false\""),
            "{command} exposes aria-pressed before formatting"
        );
    }
    let toolbar = read("botui/ui/suite/mail/partials/05_compose_toolbar.html");
    assert!(
        toolbar.matches("aria-pressed=\"false\"").count() >= 3,
        "standalone compose toolbar exposes pressed state"
    );
}

#[test]
fn signature_failure_is_announced_retryable_and_stale_safe() {
    let panels = read("botui/ui/suite/mail/modules/02_panels_compose.js");
    for needle in [
        "status === 404",
        "response.ok === false",
        "mail-signature-load-failed",
        "mail-signature-none",
        "showNotification",
        "data-mail-signature-retry",
        "data-gb-signature-separator",
        "function removeSignatureContent(",
        "GBMailSanitize.html(sig.content_html)",
        "function restoreComposeSelection(",
        "function signatureRequestIsCurrent(",
        "composeSessionToken() !== session",
        "signatureRequestSerial",
    ] {
        require(&panels, needle, "signature fallback");
    }
    reject(
        &panels,
        "console.warn(\"Failed to load signature:\"",
        "signature fallback",
    );
    let compose = read("botui/ui/suite/mail/modules/01_compose.js");
    for needle in [
        "function bumpComposeSession()",
        "window.__mailComposeSession",
        "bumpComposeSession();",
    ] {
        require(&compose, needle, "compose session token");
    }
}

#[test]
fn signature_none_catalog_is_localized_in_every_locale() {
    let locales = [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ];
    for locale in locales {
        let catalog = read(&format!("botlib/locales/{locale}/email.ftl"));
        require(&catalog, "mail-signature-load-failed = ", locale);
        let line = catalog
            .lines()
            .find(|line| line.starts_with("mail-signature-none = "))
            .unwrap_or_else(|| panic!("{locale}: missing mail-signature-none"));
        assert!(
            line.split_once(" = ").is_some_and(|(_, text)| !text.trim().is_empty()),
            "{locale}: empty signature-none message"
        );
    }
}

#[test]
fn mail_modules_stay_below_the_line_limit() {
    for relative in [
        "botui/ui/suite/mail/modules/01_compose.js",
        "botui/ui/suite/mail/modules/02_panels_compose.js",
        "botui/ui/suite/mail/mail-templates.js",
    ] {
        let lines = read(relative).lines().count();
        assert!(lines <= 450, "{relative} has {lines} lines (limit 450)");
    }
}
