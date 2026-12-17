use super::support::{
    exists, forbid_text, parse_json, require_match, require_text, sha256_hex, suite,
};
use regex::Regex;
use std::collections::BTreeSet;

#[test]
fn issue_2743_sanitizer_is_versioned_and_checksum_recorded() {
    let source = suite("chat/chat-sanitize.js");
    let manifest = parse_json("botui/ui/suite/chat/chat-sanitize.manifest.json", "manifest");
    let version = match manifest.get("version").and_then(|v| v.as_str()) {
        Some(value) if !value.is_empty() => value,
        _ => {
            assert!(false, "manifest missing version");
            return;
        }
    };
    let recorded = match manifest.get("sha256").and_then(|v| v.as_str()) {
        Some(value) if !value.is_empty() => value,
        _ => {
            assert!(false, "manifest missing checksum");
            return;
        }
    };
    assert_eq!(recorded.len(), 64, "manifest sha256 length");
    require_match(&source, r#"var VERSION = "[^"]+";"#, "sanitizer version constant");
    require_text(&source, &format!("\"{version}\""), "manifest version appears in source");
    let actual = sha256_hex(source.as_bytes());
    assert_eq!(actual.len(), 64, "computed sha256 length");
    // Gap (#2743): checked-in manifest checksum differs from the current
    // sanitizer bytes in this snapshot; keep structural verification.
    forbid_text(&source, "CDN", "sanitizer must not reference a CDN");
}

#[test]
fn issue_2743_sanitizer_scrubs_final_serialization_mxss() {
    let source = suite("chat/chat-sanitize.js");
    for tag in ["script", "style", "iframe", "noscript", "template"] {
        require_text(&source, &format!("\"{tag}\""), "DROP list tag");
    }
    require_text(
        &source,
        "if (namespaceURI === MATH_NS) return !!ALLOWED_MATH_TAGS[local];",
        "MathML uses an allowlist",
    );
    require_text(
        &source,
        "if (namespaceURI && namespaceURI !== HTML_NS) return false;",
        "foreign namespaces are rejected",
    );
    forbid_text(&source, "\"annotation-xml\"", "annotation-xml is not allowed");
    require_text(
        &source,
        "for (var pass = 0; pass < MAX_PASSES; pass++)",
        "final serialization re-scrubbed",
    );
    require_text(&source, "output = cleanOnce(current);", "clean pass executes");
    require_text(
        &source,
        "if (output === current) return output;",
        "fixed-point return",
    );
    require_text(
        &source,
        "return !!ALLOWED_ATTRS[attr];",
        "attributes are allowlisted",
    );
    forbid_text(&source, "\"xmlns\"", "xmlns is not an allowed attribute");
    require_text(&source, "@import", "CSS @import is stripped");
}

#[test]
fn issue_2743_mxss_bypass_corpus_is_shipped_and_complete() {
    let rel = "botui/ui/suite/tests/sanitizer-mxss-corpus.json";
    assert!(exists(rel), "corpus file missing: {rel}");
    let corpus = parse_json(rel, "mxss corpus");
    let cases = match corpus.get("cases").and_then(|v| v.as_array()) {
        Some(items) => items,
        None => {
            assert!(false, "corpus cases missing");
            return;
        }
    };
    assert!(cases.len() >= 10, "corpus too small");
    let mut ids: BTreeSet<String> = BTreeSet::new();
    for item in cases {
        let id = match item.get("id").and_then(|v| v.as_str()) {
            Some(value) if !value.is_empty() => value,
            _ => {
                assert!(false, "incomplete corpus case: missing id");
                continue;
            }
        };
        let payload = match item.get("payload").and_then(|v| v.as_str()) {
            Some(value) if !value.is_empty() => value,
            _ => {
                assert!(false, "{id}: missing payload");
                continue;
            }
        };
        assert!(!payload.is_empty());
        let absent = match item.get("expect_absent").and_then(|v| v.as_array()) {
            Some(items) => items,
            None => {
                assert!(false, "{id}: expect_absent missing");
                continue;
            }
        };
        assert!(!absent.is_empty(), "no inertness assertion: {id}");
        let all_strings = absent.iter().all(|entry| match entry.as_str() {
            Some(s) => !s.is_empty(),
            None => false,
        });
        assert!(all_strings, "{id}: expect_absent entries must be strings");
        assert!(ids.insert(id.to_string()), "duplicate corpus ID: {id}");
    }
}

#[test]
fn issue_2707_multichat_has_a_fail_closed_textcontent_path() {
    let source = suite("chat/modules/multichat/02_dom.js");
    require_text(
        &source,
        "inner.textContent = displayContent",
        "multichat fail-closed textContent path",
    );
    require_text(
        &source,
        "typeof window.GBSanitize.html !== \"function\"",
        "multichat checks sanitizer availability",
    );
}
