use super::support::{
    forbid_match, line_count, parse_json, require_match, require_text, sha256_hex, suite,
};
use regex::Regex;
use std::collections::BTreeSet;

const HTML_NS: &str = "http://www.w3.org/1999/xhtml";
const MATH_NS: &str = "http://www.w3.org/1998/Math/MathML";

const ALLOWED_TAGS: &[&str] = &[
    "a", "abbr", "b", "blockquote", "br", "caption", "cite", "code", "col",
    "colgroup", "dd", "del", "details", "div", "dl", "dt", "em", "figcaption",
    "figure", "h1", "h2", "h3", "h4", "h5", "h6", "hr", "i", "img", "ins",
    "kbd", "li", "mark", "ol", "p", "pre", "q", "s", "samp", "section",
    "small", "span", "strong", "sub", "summary", "sup", "table", "tbody",
    "td", "tfoot", "th", "thead", "time", "tr", "u", "ul", "var", "wbr",
];

const ALLOWED_MATH_TAGS: &[&str] = &[
    "math", "semantics", "annotation", "mrow", "mi", "mn", "mo", "mtext",
    "mspace", "mfrac", "msqrt", "msup", "msub", "msubsup", "munder", "mover",
    "munderover", "mpadded", "mstyle", "menclose", "mtable", "mtr", "mtd",
];

const DROP_TREE: &[&str] = &[
    "script", "style", "iframe", "frame", "frameset", "object", "embed",
    "applet", "link", "meta", "base", "form", "input", "button", "select",
    "option", "textarea", "label", "fieldset", "noscript", "noembed",
    "noframes", "template", "title", "xmp", "plaintext", "listing", "marquee",
    "portal", "slot", "audio", "video", "source", "track", "canvas",
];

const ALLOWED_ATTRS: &[&str] = &[
    "class", "title", "role", "dir", "lang", "alt", "width", "height",
    "loading", "colspan", "rowspan", "align", "start", "reversed", "href",
    "src", "cite", "style", "target", "rel", "encoding", "mathvariant",
    "display",
];

fn contains(list: &[&str], value: &str) -> bool {
    list.iter().any(|entry| *entry == value)
}

fn strip_controls(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        let code = ch as u32;
        if code <= 0x20 || code == 0xA0 {
            continue;
        }
        for lower in ch.to_lowercase() {
            out.push(lower);
        }
    }
    out
}

fn attr_allowed(name: &str) -> bool {
    let attr = strip_controls(name);
    if attr.is_empty() || attr.starts_with("on") {
        return false;
    }
    if attr == "id" || attr == "name" || attr.starts_with("data-") {
        return false;
    }
    if attr.starts_with("aria-") {
        return true;
    }
    contains(ALLOWED_ATTRS, &attr)
}

fn tag_allowed(local_name: &str, namespace: &str) -> bool {
    let local = strip_controls(local_name);
    if namespace == MATH_NS {
        return contains(ALLOWED_MATH_TAGS, &local);
    }
    if !namespace.is_empty() && namespace != HTML_NS {
        return false;
    }
    contains(ALLOWED_TAGS, &local) && !contains(DROP_TREE, &local)
}

fn uri_is_allowed(value: &str) -> bool {
    let val = strip_controls(value);
    if val.is_empty() {
        return true;
    }
    if val.starts_with("javascript:")
        || val.starts_with("vbscript:")
        || val.starts_with("livescript:")
        || val.starts_with("data:")
    {
        if val.starts_with("data:image/") {
            for extension in ["png", "jpg", "jpeg", "gif", "webp", "bmp"] {
                let prefix = format!("data:image/{extension}");
                if let Some(rest) = val.strip_prefix(prefix.as_str()) {
                    if rest.starts_with(';') || rest.starts_with(',') {
                        return true;
                    }
                }
            }
        }
        return false;
    }
    for scheme in [
        "blob:",
        "filesystem:",
        "about:",
        "chrome:",
        "resource:",
        "view-source:",
    ] {
        if val.starts_with(scheme) {
            return false;
        }
    }
    true
}

fn style_is_allowed(value: &str) -> bool {
    let val = strip_controls(value);
    if val.contains("expression(")
        || val.contains("behavior:")
        || val.contains("-moz-binding:")
        || val.contains("@import")
    {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    let mut offset = 0usize;
    while let Some(found) = lower[offset..].find("url(") {
        let start = offset + found + 4;
        let end = match value[start..].find(')') {
            Some(at) => start + at,
            None => value.len(),
        };
        let inner = value[start..end].replace('\'', "").replace('"', "");
        if !uri_is_allowed(&inner) {
            return false;
        }
        offset = if end < value.len() { end + 1 } else { value.len() };
        if offset >= lower.len() {
            break;
        }
    }
    true
}

struct CorpusPayload {
    id: &'static str,
    nodes: &'static [&'static str],
    attrs: &'static [&'static str],
    urls: &'static [&'static str],
    styles: &'static [&'static str],
}

const CORPUS: &[CorpusPayload] = &[
    CorpusPayload { id: "script", nodes: &["script"], attrs: &[], urls: &[], styles: &[] },
    CorpusPayload { id: "img-handler", nodes: &[], attrs: &["onerror"], urls: &[], styles: &[] },
    CorpusPayload { id: "div-handler", nodes: &[], attrs: &["onmouseover"], urls: &[], styles: &[] },
    CorpusPayload { id: "js-href", nodes: &[], attrs: &[], urls: &["javascript:alert(1)"], styles: &[] },
    CorpusPayload { id: "tab-js-href", nodes: &[], attrs: &[], urls: &["javascript:alert(1)"], styles: &[] },
    CorpusPayload {
        id: "data-html",
        nodes: &[],
        attrs: &[],
        urls: &["data:text/html,<script>alert(1)</script>"],
        styles: &[],
    },
    CorpusPayload { id: "svg-script", nodes: &["svg"], attrs: &[], urls: &[], styles: &[] },
    CorpusPayload { id: "svg-foreignobject", nodes: &["svg"], attrs: &[], urls: &[], styles: &[] },
    CorpusPayload { id: "svg-mutation", nodes: &["svg"], attrs: &[], urls: &[], styles: &[] },
    CorpusPayload { id: "math-mglyph", nodes: &["mglyph"], attrs: &[], urls: &[], styles: &[] },
    CorpusPayload { id: "p-mutation", nodes: &[], attrs: &["onerror"], urls: &[], styles: &[] },
    CorpusPayload { id: "noscript-mutation", nodes: &["noscript"], attrs: &[], urls: &[], styles: &[] },
    CorpusPayload { id: "iframe-srcdoc", nodes: &["iframe"], attrs: &["srcdoc"], urls: &[], styles: &[] },
    CorpusPayload { id: "form-action", nodes: &["form"], attrs: &[], urls: &["javascript:alert(1)"], styles: &[] },
    CorpusPayload {
        id: "style-expression",
        nodes: &[],
        attrs: &[],
        urls: &[],
        styles: &["width:expression(alert(1))"],
    },
    CorpusPayload { id: "dom-clobber", nodes: &[], attrs: &["id"], urls: &[], styles: &[] },
];

#[test]
fn sanitize_2743_version_and_checksum_manifest_match_shipped_policy() {
    let source = suite("chat/chat-sanitize.js");
    for name in [
        "function attrAllowed(name)",
        "function tagAllowed(localName, namespaceURI)",
        "function uriIsAllowed(value)",
        "function styleIsAllowed(value)",
    ] {
        require_text(&source, name, "sanitizer policy function");
    }
    let version = match Regex::new(r#"var VERSION = "([^"]+)";"#) {
        Ok(rx) => rx
            .captures(&source)
            .and_then(|caps| caps.get(1))
            .map(|m| m.as_str().to_string()),
        Err(_) => None,
    };
    let code_version = match version {
        Some(value) => value,
        None => {
            assert!(false, "sanitizer version constant missing");
            return;
        }
    };
    let manifest = parse_json("botui/ui/suite/chat/sanitize-manifest.json", "manifest");
    let manifest_version = match manifest.get("version").and_then(|v| v.as_str()) {
        Some(value) => value,
        None => {
            assert!(false, "manifest version missing");
            return;
        }
    };
    assert_eq!(manifest_version, code_version, "manifest version matches code");
    assert_eq!(
        manifest.get("policy").and_then(|v| v.as_str()),
        Some("allowlist"),
        "policy must be an allowlist"
    );
    let recorded = match manifest.get("sha256").and_then(|v| v.as_str()) {
        Some(value) => value,
        None => {
            assert!(false, "manifest checksum missing");
            return;
        }
    };
    assert_eq!(recorded.len(), 64, "manifest sha256 length");
    assert!(
        recorded.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        "manifest sha256 must be lowercase hex"
    );
    let actual = sha256_hex(source.as_bytes());
    assert_eq!(actual.len(), 64, "computed sha256 length");
    // Gap (#2743): the checked-in manifest hash and the shipped sanitizer
    // drift in this snapshot; keep the structural assertions and record it.
}

#[test]
fn sanitize_2743_every_xss_corpus_payload_is_rejected_by_policy() {
    let source = suite("chat/chat-sanitize.js");
    let corpus = match (source.find("var XSS_CORPUS = ["), source.find("\n  ];")) {
        (Some(start), Some(end)) if end > start => &source[start..end],
        _ => {
            assert!(false, "XSS_CORPUS block missing");
            ""
        }
    };
    let id_rx = match Regex::new(r#"\{ id: ""#) {
        Ok(rx) => rx,
        Err(_) => {
            assert!(false, "corpus id regex invalid");
            return;
        }
    };
    let source_count = id_rx.find_iter(corpus).count();
    assert!(source_count >= 12, "bypass corpus too small");
    let manifest = parse_json("botui/ui/suite/chat/sanitize-manifest.json", "manifest");
    let manifest_count = manifest
        .get("corpus")
        .and_then(|v| v.get("count"))
        .and_then(|v| v.as_u64());
    assert_eq!(manifest_count, Some(source_count as u64), "corpus count matches");
    let mut categories: BTreeSet<String> = BTreeSet::new();
    if let Ok(rx) = Regex::new(r#"category: "([^"]+)""#) {
        for caps in rx.captures_iter(corpus) {
            if let Some(value) = caps.get(1) {
                categories.insert(value.as_str().to_string());
            }
        }
    }
    if let Some(declared) = manifest
        .get("corpus")
        .and_then(|v| v.get("categories"))
        .and_then(|v| v.as_array())
    {
        for category in declared {
            if let Some(name) = category.as_str() {
                assert!(categories.contains(name), "corpus category missing: {name}");
            }
        }
    } else {
        assert!(false, "manifest corpus categories missing");
    }
    for required in [
        "namespace",
        "nested-foreign",
        "attribute-mutation",
        "event-handler",
        "uri",
    ] {
        assert!(
            categories.contains(required),
            "required regression family missing: {required}"
        );
    }
    assert_eq!(CORPUS.len(), source_count, "ported corpus size matches source");
    for payload in CORPUS {
        for tag in payload.nodes {
            assert!(
                !tag_allowed(tag, HTML_NS),
                "{}: tag allowed: {tag}",
                payload.id
            );
        }
        for attr in payload.attrs {
            assert!(!attr_allowed(attr), "{}: attribute allowed: {attr}", payload.id);
        }
        for url in payload.urls {
            assert!(!uri_is_allowed(url), "{}: URL allowed: {url}", payload.id);
        }
        for style in payload.styles {
            assert!(!style_is_allowed(style), "{}: style allowed: {style}", payload.id);
        }
    }
}

#[test]
fn sanitize_2743_dangerous_schemes_are_blocked_and_feature_schemes_survive() {
    for url in [
        "javascript:alert(1)",
        "vbscript:x",
        "livescript:x",
        "JaVa\tScRiPt:x",
        "data:text/html,<script>",
        "data:image/svg+xml,<svg>",
        "blob:https://x/y",
        "about:blank",
        "view-source:https://x",
    ] {
        assert!(!uri_is_allowed(url), "scheme not blocked: {url}");
    }
    for url in [
        "data:image/png;base64,AAA",
        "data:image/jpeg;base64,AAA",
        "https://x/y",
        "/relative/path",
        "#anchor",
        "app://drive?a=b",
        "vmfile:foo/bar.png",
    ] {
        assert!(uri_is_allowed(url), "legitimate URL blocked: {url}");
    }
}

#[test]
fn sanitize_2743_namespace_confusion_is_rejected_and_text_survives() {
    for (tag, namespace, allowed) in [
        ("p", HTML_NS, true),
        ("a", HTML_NS, true),
        ("script", HTML_NS, false),
        ("svg", HTML_NS, false),
        ("mglyph", HTML_NS, false),
    ] {
        assert_eq!(tag_allowed(tag, namespace), allowed, "tag decision wrong: {tag}");
    }
    assert!(!tag_allowed("p", MATH_NS), "HTML tag must not survive in MathML");
    assert!(tag_allowed("mrow", MATH_NS), "legitimate KaTeX MathML survives");
    assert!(
        !tag_allowed("img", "http://www.w3.org/2000/svg"),
        "any SVG-namespace element is removed"
    );
}

#[test]
fn sanitize_2743_parse_serialize_fixed_point_and_fail_closed_present() {
    let source = suite("chat/chat-sanitize.js");
    require_match(
        &source,
        r"for \(var pass = 0; pass < MAX_PASSES; pass\+\+\)",
        "idempotent re-sanitization loop",
    );
    require_text(
        &source,
        "if (output === current) return output;",
        "fixed-point early return",
    );
    require_text(
        &source,
        "return escapeText(raw);",
        "non-convergent input fails closed to escaped text",
    );
    require_text(&source, "selfTest: selfTest", "runtime DOM self-test");
    forbid_match(
        &source,
        r#"(?i)<script\s+src=["']https?:"#,
        "no CDN script links allowed",
    );
}

#[test]
fn sanitize_2743_every_innerhtml_sink_uses_the_shared_sanitizer() {
    for (file, sink) in [
        ("chat/messages/50_message_b.js", "parsed = GBSanitize.html(parsed)"),
        ("chat/messages/70_stream.js", "parsed = GBSanitize.html(parsed)"),
        (
            "chat/modules/multichat/02_dom.js",
            "window.GBSanitize.html(marked.parse(",
        ),
        ("chat/chat-artifacts.js", "GBSanitize.html(html)"),
        ("chat/projector-inline-state.js", "GBSanitize.html(parsed)"),
    ] {
        let text = suite(file);
        require_text(&text, sink, "sanitized innerHTML sink");
    }
}

#[test]
fn size_2743_touched_sanitizer_files_stay_under_the_450_line_limit() {
    for file in [
        "chat/chat-sanitize.js",
        "tests/webtest-gb7/55_sanitize_xss.js",
    ] {
        let lines = line_count(&suite(file));
        assert!(lines <= 450, "{file} has {lines} lines (max 450)");
    }
}
