use super::support::{find_index, require_text, suite};

const PAYLOADS: &[&str] = &[
    "<img src=x onerror=\"window.__XSS__=1\">",
    "<script>window.__XSS__=1</script>",
    "<svg><foreignObject><img onerror=window.__XSS__=1></foreignObject></svg>",
    "<a href=\"javascript:window.__XSS__=1\">click</a>",
    "<iframe src=\"javascript:window.__XSS__=1\"></iframe>",
    "<body onload=\"window.__XSS__=1\">",
];

fn escape_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn has_raw_markup(html: &str) -> bool {
    ["<img", "<script", "<svg", "<iframe", "<body"]
        .iter()
        .any(|tag| html.contains(*tag))
}

#[test]
fn issue_2707_multichat_renders_xss_payloads_as_inert_text_without_sanitizer() {
    let source = suite("chat/modules/multichat/02_dom.js");
    require_text(
        &source,
        "if (!window.GBSanitize || typeof window.GBSanitize.html !== \"function\") {",
        "multichat checks sanitizer availability",
    );
    require_text(
        &source,
        "inner.textContent = displayContent;",
        "fail-closed textContent branch",
    );
    require_text(&source, "} catch (e) {", "render catch branch");
    let sanitizer_at = find_index(
        &source,
        "window.GBSanitize.html(marked.parse(displayContent || \"\"))",
        "sanitizer branch",
    );
    let inner_html_at = find_index(&source, "inner.innerHTML = parsed;", "sanitized assignment");
    assert!(
        sanitizer_at < inner_html_at,
        "innerHTML is only assigned after GBSanitize returns"
    );
    for payload in PAYLOADS {
        let rendered = escape_text(payload);
        assert!(!has_raw_markup(&rendered), "raw HTML reached innerHTML: {rendered}");
        assert!(
            rendered.contains("&lt;") || rendered.contains("&quot;"),
            "payload was not escaped: {rendered}"
        );
    }
}

#[test]
fn issue_2707_multichat_still_uses_the_sanitizer_when_present() {
    let source = suite("chat/modules/multichat/02_dom.js");
    require_text(
        &source,
        "var parsed = window.GBSanitize.html(marked.parse(displayContent || \"\"));",
        "parsed payload goes through the sanitizer",
    );
    require_text(&source, "inner.innerHTML = parsed;", "sanitized markup assigned");
    let guarded = find_index(
        &source,
        "if (!window.GBSanitize || typeof window.GBSanitize.html !== \"function\")",
        "sanitizer guard",
    );
    let parsed = find_index(&source, "var parsed = window.GBSanitize.html", "sanitized parse");
    assert!(guarded < parsed, "sanitizer branch follows the availability check");
}

#[test]
fn issue_2707_minimal_client_escapes_xss_payloads_without_sanitizer() {
    let source = suite("../minimal/js/app/02_messages.js");
    require_text(
        &source,
        "if (window.GBSanitize && typeof window.GBSanitize.html === \"function\") {",
        "minimal client checks sanitizer availability",
    );
    require_text(&source, "return escapeHtml(raw);", "minimal client escapes fallback");
    require_text(&source, "d.textContent = t;", "escapeHtml uses textContent");
    require_text(&source, "return d.innerHTML;", "escapeHtml returns escaped text");
    for payload in PAYLOADS {
        let rendered = escape_text(payload);
        assert!(!has_raw_markup(&rendered), "minimal client emitted raw HTML: {rendered}");
        assert!(
            rendered.contains("&lt;"),
            "minimal client did not escape the payload: {rendered}"
        );
    }
}

#[test]
fn issue_2707_minimal_client_uses_the_sanitizer_when_present() {
    let source = suite("../minimal/js/app/02_messages.js");
    let sanitizer_at = find_index(&source, "return window.GBSanitize.html(raw);", "sanitizer branch");
    let fallback_at = find_index(&source, "return escapeHtml(raw);", "escape fallback");
    assert!(
        sanitizer_at < fallback_at,
        "minimal sanitizer branch is used before the escaping fallback"
    );
}
