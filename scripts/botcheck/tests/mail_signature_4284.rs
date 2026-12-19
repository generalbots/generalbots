//! Rust botcheck regression contract for Mail issue #4284.
//!
//! The default signature insert action must distinguish a missing default
//! signature from a failed request, announce both in the active composer,
//! keep the draft and selection intact, replace its own separator instead of
//! stacking blank lines, and ignore a late response from a previous composer.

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

fn between<'a>(source: &'a str, start: &str, end: &str, label: &str) -> &'a str {
    let from = source
        .find(start)
        .unwrap_or_else(|| panic!("{label}: missing start {start:?}"));
    let rest = &source[from..];
    let length = rest
        .find(end)
        .unwrap_or_else(|| panic!("{label}: missing end {end:?}"));
    &rest[..length]
}

#[test]
fn signature_responses_distinguish_none_from_failure() {
    let panels = read("botui/ui/suite/mail/modules/02_panels_compose.js");
    let payload = between(
        &panels,
        "function readSignaturePayload(",
        "function clearStatusNode(",
        "signature payload",
    );
    for needle in [
        "if (!response) return Promise.resolve({ kind: \"error\" });",
        "if (status === 404) return Promise.resolve({ kind: \"none\" });",
        "if (status < 200 || status >= 300 || response.ok === false) return Promise.resolve({ kind: \"error\" });",
        "if (typeof response.json !== \"function\") return Promise.resolve({ kind: \"error\" });",
        "response.json()",
        "Array.isArray(data)",
        "if (data.signature === null) return { kind: \"none\" };",
        "var signature = data.signature && typeof data.signature === \"object\" ? data.signature : data;",
        "signature.error || signature.error_code || data.error || data.error_code",
        "? { kind: \"error\" }",
        ": { kind: \"none\" }",
        "return { kind: \"valid\", signature: signature };",
        "function () { return { kind: \"error\" }; }",
    ] {
        require(payload, needle, "signature response classification");
    }
    let insert = between(
        &panels,
        "function insertSignature()",
        "function showTemplateSelector()",
        "signature insert",
    );
    require(
        insert,
        ".catch(function () {",
        "disconnected client rejection is handled",
    );
    require(
        insert,
        "composeTr(\"mail-signature-load-failed\", \"The signature could not be loaded.\")",
        "service errors announce a localized failure",
    );
    require(
        insert,
        "composeTr(\"mail-signature-none\", \"No default signature is set. Choose a default in Signatures, then insert it again.\")",
        "missing default explains how to select one",
    );
    reject(
        &panels,
        "console.warn(\"Failed to load signature:\"",
        "silent console-only failure",
    );
}

#[test]
fn signature_failure_preserves_draft_selection_and_offers_retry() {
    let panels = read("botui/ui/suite/mail/modules/02_panels_compose.js");
    let insert = between(
        &panels,
        "function insertSignature()",
        "function showTemplateSelector()",
        "signature insert",
    );
    assert_eq!(
        insert.matches("addSignatureToBody(").count(),
        1,
        "only the valid result mutates the draft body"
    );
    let valid_at = insert
        .find("if (result.kind === \"valid\")")
        .expect("valid branch");
    let add_at = insert
        .find("addSignatureToBody(body, result.signature);")
        .expect("valid body insertion");
    assert!(
        add_at > valid_at,
        "the draft body changes only after a valid signature response"
    );
    reject(insert, "body.innerHTML", "failure path rewrites the draft");
    reject(insert, "body.textContent", "failure path clears the draft");
    for needle in [
        "var savedSelection = saveComposeSelection(body);",
        "if (savedSelection) lastSignatureSelection = savedSelection;",
        "restoreComposeSelection(composeSelection() || selection, savedSelection);",
        "showSignatureStatus(",
    ] {
        require(insert, needle, "draft and selection preservation");
    }
    let status = between(
        &panels,
        "function showSignatureStatus(",
        "function removeSignatureContent(",
        "signature status",
    );
    for needle in [
        "status.setAttribute(\"role\", \"status\");",
        "status.setAttribute(\"aria-live\", \"polite\");",
        "status.setAttribute(\"data-signature-status\", kind || \"error\");",
        "status.appendChild(signatureRetryButton());",
        "window.showNotification(message, kind === \"none\" ? \"warning\" : \"error\");",
    ] {
        require(status, needle, "accessible signature status");
    }
    let retry = between(
        &panels,
        "function signatureRetryButton()",
        "function showSignatureStatus(",
        "signature retry",
    );
    for needle in [
        "composeTr(\"action-retry\", \"Retry\")",
        "data-mail-signature-retry",
        "button.textContent = label;",
        "if (lastSignatureSelection) restoreComposeSelection(composeSelection(), lastSignatureSelection);",
        "insertSignature();",
    ] {
        require(retry, needle, "signature retry");
    }
    reject(retry, "resetComposeModel", "retry wipes the composer");
    let templates = read("botui/ui/suite/mail/mail-templates.js");
    let status_markup = templates
        .split("id=\"compose-status\"")
        .nth(1)
        .and_then(|rest| rest.split('>').next())
        .expect("compose status markup");
    require(status_markup, "role=\"status\"", "compose status role");
    require(status_markup, "aria-live=\"polite\"", "compose status live region");
    require(
        &templates,
        "data-i18n-aria-label=\"mail-command-insert-signature\"",
        "insert signature command accessible name is localized",
    );
}

#[test]
fn repeated_insertion_replaces_one_marked_signature_and_separator() {
    let panels = read("botui/ui/suite/mail/modules/02_panels_compose.js");
    let remove = between(
        &panels,
        "function removeSignatureContent(",
        "function addSignatureToBody(",
        "signature removal",
    );
    for needle in [
        "child.getAttribute(\"data-gb-signature\") !== null",
        "child.getAttribute(\"data-gb-signature-separator\") !== null",
        "if (isSignature || isSeparator)",
        "if (child.parentNode) child.parentNode.removeChild(child);",
        "clean(child);",
    ] {
        require(remove, needle, "signature replacement");
    }
    let add = between(
        &panels,
        "function addSignatureToBody(",
        "function insertSignature()",
        "signature insertion",
    );
    let remove_at = add.find("removeSignatureContent(body);").expect("removal first");
    let sanitize_at = add
        .find("window.GBMailSanitize.html(sig.content_html)")
        .expect("sanitizer");
    let separator_at = add
        .find("separator.setAttribute(\"data-gb-signature-separator\", \"1\");")
        .expect("marked separator");
    let separator_append = add
        .find("body.appendChild(separator);")
        .expect("separator append");
    let holder_append = add.find("body.appendChild(holder);").expect("holder append");
    assert!(
        remove_at < sanitize_at && sanitize_at < separator_at,
        "replacement removes the old block, sanitizes, then marks the new separator"
    );
    assert!(
        separator_at < separator_append && separator_append < holder_append,
        "one marked separator and one holder are appended"
    );
    assert_eq!(
        add.matches("body.appendChild(").count(),
        2,
        "each click appends exactly one separator and one signature block"
    );
    assert_eq!(
        add.matches("document.createElement(\"br\")").count(),
        1,
        "each click creates one separator break"
    );
    reject(add, "body.innerHTML", "typed content is cleared");
    reject(add, "body.textContent", "typed content is cleared");
    reject(add, "body.removeChild", "typed content is removed");
}

#[test]
fn late_signature_response_cannot_reach_a_reopened_composer() {
    let panels = read("botui/ui/suite/mail/modules/02_panels_compose.js");
    let current = between(
        &panels,
        "function signatureRequestIsCurrent(",
        "function readSignaturePayload(",
        "signature request ownership",
    );
    for needle in [
        "if (requestId !== signatureRequestSerial) return false;",
        "if (composeSessionToken() !== session) return false;",
        "if (document.getElementById(\"compose-body\") !== body) return false;",
        "if (modal && typeof modal.open === \"boolean\" && !modal.open) return false;",
    ] {
        require(current, needle, "stale signature guard");
    }
    let insert = between(
        &panels,
        "function insertSignature()",
        "function showTemplateSelector()",
        "signature insert",
    );
    for needle in [
        "var requestId = ++signatureRequestSerial;",
        "var session = composeSessionToken();",
    ] {
        require(insert, needle, "request identity capture");
    }
    assert!(
        insert.matches("signatureRequestIsCurrent(requestId, session, body)").count() >= 2,
        "classified and rejected responses both drop stale requests"
    );
    let reset = between(
        &panels,
        "function resetSignatureInsertionState()",
        "function composeSelection()",
        "signature reset",
    );
    for needle in [
        "signatureRequestSerial += 1;",
        "lastSignatureSelection = null;",
        "status.removeAttribute(\"data-signature-status\")",
    ] {
        require(reset, needle, "composer reset clears signature state");
    }
    let close_handler = between(
        &panels,
        "modal.addEventListener(\"close\", function () {",
        "var opener = window.__mailComposeOpener;",
        "composer close handler",
    );
    require(
        close_handler,
        "window.__mailComposeSession = (window.__mailComposeSession || 0) + 1;",
        "composer close advances the session",
    );
    require(
        close_handler,
        "resetSignatureInsertionState();",
        "composer close clears pending signature state",
    );
    let compose = read("botui/ui/suite/mail/modules/01_compose.js");
    for needle in [
        "function bumpComposeSession()",
        "window.__mailComposeSession",
        "composeSendAttempt = null; bumpComposeSession();",
        "function resetComposeModel() {",
        "if (typeof window.resetSignatureInsertionState === \"function\") window.resetSignatureInsertionState();",
        "function closeCompose() {",
        "bumpComposeSession();",
    ] {
        require(&compose, needle, "composer session token");
    }
    let close = between(
        &compose,
        "function closeCompose()",
        "function minimizeCompose()",
        "compose close",
    );
    require(close, "bumpComposeSession();", "closeCompose advances the session");
}

#[test]
fn signature_strings_and_cache_bust_cover_all_locales() {
    let locales = [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ];
    for locale in locales {
        let email = read(&format!("botlib/locales/{locale}/email.ftl"));
        for key in [
            "mail-signature-load-failed = ",
            "mail-signature-none = ",
            "mail-command-insert-signature = ",
        ] {
            let line = email
                .lines()
                .find(|line| line.starts_with(key))
                .unwrap_or_else(|| panic!("{locale}: missing {key}"));
            assert!(
                line.split_once(" = ").is_some_and(|(_, text)| !text.trim().is_empty()),
                "{locale}: empty {key} message"
            );
        }
        let common = read(&format!("botlib/locales/{locale}/common.ftl"));
        let retry = common
            .lines()
            .find(|line| line.starts_with("action-retry = "))
            .unwrap_or_else(|| panic!("{locale}: missing action-retry"));
        assert!(
            retry.split_once(" = ").is_some_and(|(_, text)| !text.trim().is_empty()),
            "{locale}: empty action-retry message"
        );
    }
    let html = read("botui/ui/suite/mail/mail.html");
    for script in [
        "/suite/mail/mail-templates.js?v=7",
        "/suite/mail/modules/01_compose.js?v=11",
        "/suite/mail/modules/02_panels_compose.js?v=9",
    ] {
        require(&html, script, "Mail signature script cache bust");
    }
}
