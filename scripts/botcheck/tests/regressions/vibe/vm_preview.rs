//! Offline Rust botcheck regression for issue #4513.
//!
//! Exercises the real preview HTML transformer and emitted request shim in
//! QuickJS for root and nested app documents, including a recording upstream
//! for early and subsequent requests. No browser, Node, Python or server runs.

#[path = "../../../../../botserver/crates/botvibe/src/projects_api/preview_html.rs"]
mod preview_html;

#[path = "../../../../../botserver/crates/botvibe/src/projects_api/preview_html_markup.rs"]
mod preview_html_markup;

use rquickjs::{Context, Runtime};
use serde_json::Value;

const PROJECT_ID: &str = "11111111-1111-4111-8111-111111111111";

fn proxy_base() -> String {
    format!("/api/vibe/projects/{PROJECT_ID}/vm-preview?port=31100&path=")
}

fn proxied(base: &str, destination: &str) -> String {
    format!("{base}{}", preview_html::urlencode_path(destination))
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex_value(bytes[i + 1]), hex_value(bytes[i + 2])) {
                out.push(high * 16 + low);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn target_and_hash(base: &str, url: &str) -> (String, String) {
    match url.strip_prefix(base) {
        Some(rest) => match rest.find('#') {
            Some(index) => (
                percent_decode(&rest[..index]),
                rest[index..].to_string(),
            ),
            None => (percent_decode(rest), String::new()),
        },
        None => (url.to_string(), String::new()),
    }
}

#[test]
fn static_attributes_resolve_against_root_and_nested_documents() {
    let base = proxy_base();
    let root_html = r##"<!doctype html><html><head>
<script>window.__early = '<link href="literal.css">';</script>
<style>.hero { background: url("img/hero.png"); }</style>
<textarea><img src="literal-textarea.png"></textarea>
</head><body>
<link rel="stylesheet" href="style.css">
<img src='img/logo.png'>
<a href="?page=2">Next</a>
<a href="/top.png">Top</a>
<a href="#section">Section</a>
<a href="mailto:team@example.com">Mail</a>
<a href="tel:+15551234567">Call</a>
<a href="javascript:void(0)">JS</a>
<a href="/api/vibe/projects/other/vm-preview?port=1&amp;path=%2F">Existing</a>
<p>src="not-an-attribute.png"</p>
<!-- <img src="commented.png"> -->
</body></html>"##;
    let root = preview_html::transform_preview_html(root_html, &base, "/");
    assert!(root.contains(&format!("href=\"{}\"", proxied(&base, "/style.css"))));
    assert!(root.contains(&format!("src='{}'", proxied(&base, "/img/logo.png"))));
    assert!(root.contains(&format!("href=\"{}\"", proxied(&base, "/?page=2"))));
    assert!(root.contains(&format!("href=\"{}\"", proxied(&base, "/top.png"))));
    assert!(root.contains("href=\"#section\""));
    assert!(root.contains("href=\"mailto:team@example.com\""));
    assert!(root.contains("href=\"tel:+15551234567\""));
    assert!(root.contains("href=\"javascript:void(0)\""));
    assert!(root.contains(
        "href=\"/api/vibe/projects/other/vm-preview?port=1&amp;path=%2F\""
    ));
    assert!(root.contains("window.__early = '<link href=\"literal.css\">';"));
    assert!(root.contains(".hero { background: url(\"img/hero.png\"); }"));
    assert!(root.contains("<textarea><img src=\"literal-textarea.png\"></textarea>"));
    assert!(root.contains("<p>src=\"not-an-attribute.png\"</p>"));
    assert!(root.contains("<!-- <img src=\"commented.png\"> -->"));

    let head_end = root.find("<head>").map(|index| index + "<head>".len());
    let shim_at = root.find("<script>/* gb vm-preview proxy shim */");
    let early_at = root.find("window.__early");
    assert!(head_end.is_some() && shim_at.is_some() && early_at.is_some());
    assert!(
        shim_at == head_end && shim_at < early_at,
        "shim must be the first child of head and run before head scripts"
    );
    assert_eq!(root.matches("/* gb vm-preview proxy shim */").count(), 1);
    assert!(root.contains("var docPath = \"/\";"));

    let nested_html = r##"<html><head>
<script>var marker = 'href="items?page=2"';</script>
</head><body>
<link rel="stylesheet" href="style.css">
<img src="img/logo.png">
<a href="?page=2">Next</a>
<a href="./local.css">Local</a>
<a href="../shared.css">Up</a>
<a href="/top.png">Top</a>
<a href="#part">Frag</a>
<a href="mailto:help@example.com">Mail</a>
<a href="page.html#part">Other</a>
<a href="items?first=1&amp;second=2&amp;lang=pt">Query entities</a>
<a href="&#x2F;top.png">Encoded root</a>
<a href="a&amp;b.png">Encoded path</a>
<a href="page.html#a&amp;b">Encoded hash</a>
</body></html>"##;
    let nested =
        preview_html::transform_preview_html(nested_html, &base, "/reports/view.html?tab=summary");
    assert!(nested.contains(&format!("href=\"{}\"", proxied(&base, "/reports/style.css"))));
    assert!(nested.contains(&format!("src=\"{}\"", proxied(&base, "/reports/img/logo.png"))));
    assert!(nested.contains(&format!(
        "href=\"{}\"",
        proxied(&base, "/reports/view.html?page=2")
    )));
    assert!(nested.contains(&format!("href=\"{}\"", proxied(&base, "/reports/local.css"))));
    assert!(nested.contains(&format!("href=\"{}\"", proxied(&base, "/shared.css"))));
    assert!(nested.contains(&format!("href=\"{}\"", proxied(&base, "/top.png"))));
    assert!(nested.contains("href=\"#part\""));
    assert!(nested.contains("href=\"mailto:help@example.com\""));
    assert!(nested.contains(&format!(
        "href=\"{}#part\"",
        proxied(&base, "/reports/page.html")
    )));
    assert!(nested.contains(&format!(
        "href=\"{}\"",
        proxied(&base, "/reports/items?first=1&second=2&lang=pt")
    )));
    assert!(nested.contains(&format!("href=\"{}\"", proxied(&base, "/top.png"))));
    assert!(nested.contains(&format!("href=\"{}\"", proxied(&base, "/reports/a&b.png"))));
    assert!(nested.contains("var marker = 'href=\"items?page=2\"';"));
    assert!(nested.contains("var docPath = \"/reports/view.html?tab=summary\";"));
    let nested_head_end = nested
        .find("<head>")
        .map(|index| index + "<head>".len());
    let nested_shim_at = nested.find("<script>/* gb vm-preview proxy shim */");
    let nested_script_at = nested.find("<script>var marker");
    assert!(nested_shim_at == nested_head_end && nested_shim_at < nested_script_at);
    assert_eq!(nested.matches("/* gb vm-preview proxy shim */").count(), 1);
}

const HARNESS_JS: &str = r##"
globalThis.recorded = [];
globalThis.window = globalThis;
globalThis.fetch = function(input, init) {
  globalThis.recorded.push({
    kind: "fetch",
    url: input,
    method: (init && init.method) || "GET",
    body: (init && init.body) || null
  });
  return { ok: true };
};
function FakeXHR() {}
FakeXHR.prototype.open = function(method, url) {
  globalThis.recorded.push({ kind: "xhr", url: url, method: method, body: null });
};
FakeXHR.prototype.send = function() {};
globalThis.XMLHttpRequest = FakeXHR;
"##;

const SCENARIO_JS: &str = r##"
window.fetch("/init", { method: "POST", body: "boot=1" });
window.fetch("items?page=2", { method: "POST", body: "x=1&y=2" });
window.fetch("/api/data?first=1&second=2");
window.fetch("/top.png");
window.fetch("style.css");
window.fetch("#frag");
window.fetch("mailto:team@example.com");
window.fetch("https://cdn.example/app.js");
window.fetch("/api/vibe/projects/222/vm-preview?port=1&path=%2F");
var xhr = new XMLHttpRequest();
xhr.open("PUT", "items?page=2");
JSON.stringify(globalThis.recorded);
"##;

fn script_bodies(html: &str) -> Vec<&str> {
    let mut bodies = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find("<script>") {
        let after = &rest[start + "<script>".len()..];
        let end = after.find("</script>").unwrap_or(after.len());
        bodies.push(&after[..end]);
        rest = &after[end..];
    }
    bodies
}

fn run_scripts_with_harness(scripts: &[&str]) -> Vec<Value> {
    let runtime = Runtime::new().expect("quickjs runtime");
    runtime.set_memory_limit(64 * 1024 * 1024);
    let context = Context::full(&runtime).expect("quickjs context");
    let raw = context.with(|ctx| -> Result<String, String> {
        ctx.eval::<(), _>(HARNESS_JS)
            .map_err(|error| format!("load harness: {error}"))?;
        for script in scripts {
            ctx.eval::<(), _>(*script)
                .map_err(|error| format!("load preview script: {error}"))?;
        }
        ctx.eval::<String, _>("JSON.stringify(globalThis.recorded)")
            .map_err(|error| format!("recorded json: {error}"))
    });
    let raw = raw.expect("quickjs scripts");
    let parsed: Value = serde_json::from_str(&raw).expect("recorded json");
    match parsed {
        Value::Array(items) => items,
        _ => {
            assert!(false, "recorded requests must be a JSON array");
            Vec::new()
        }
    }
}

fn run_shim(document_path: &str) -> Vec<Value> {
    let base = proxy_base();
    let shim = preview_html::preview_shim(&base, document_path);
    let script = shim
        .strip_prefix("<script>")
        .and_then(|value| value.strip_suffix("</script>"))
        .unwrap_or("");
    assert!(!script.is_empty(), "shim script body must be present");

    let runtime = Runtime::new().expect("quickjs runtime");
    runtime.set_memory_limit(64 * 1024 * 1024);
    let context = Context::full(&runtime).expect("quickjs context");
    let raw = context.with(|ctx| -> Result<String, String> {
        ctx.eval::<(), _>(HARNESS_JS)
            .map_err(|error| format!("load harness: {error}"))?;
        ctx.eval::<(), _>(script)
            .map_err(|error| format!("load preview shim: {error}"))?;
        ctx.eval::<String, _>(SCENARIO_JS)
            .map_err(|error| format!("run scenario: {error}"))
    });
    let raw = raw.expect("quickjs scenario");
    let parsed: Value = serde_json::from_str(&raw).expect("recorded json");
    match parsed {
        Value::Array(items) => items,
        _ => {
            assert!(false, "recorded requests must be a JSON array");
            Vec::new()
        }
    }
}

fn assert_request(
    entries: &[Value],
    index: usize,
    kind: &str,
    method: &str,
    body: Option<&str>,
    base: &str,
    expected_url: Option<&str>,
    expected_target: &str,
) {
    let entry = &entries[index];
    assert_eq!(entry["kind"].as_str(), Some(kind), "request {index} kind");
    assert_eq!(
        entry["method"].as_str(),
        Some(method),
        "request {index} method"
    );
    match body {
        Some(expected) => assert_eq!(
            entry["body"].as_str(),
            Some(expected),
            "request {index} body"
        ),
        None => assert_eq!(entry["body"], Value::Null, "request {index} body"),
    }
    match expected_url {
        Some(url) => assert_eq!(entry["url"].as_str(), Some(url), "request {index} URL"),
        None => {
            let (target, _) = target_and_hash(base, entry["url"].as_str().unwrap_or(""));
            assert_eq!(target, expected_target, "request {index} target");
        }
    }
}

#[test]
fn shim_routes_early_and_follow_up_requests_for_root_and_nested_documents() {
    let base = proxy_base();
    for (document_path, relative_style, relative_items) in [
        ("/", "/style.css", "/items?page=2"),
        ("/reports/view.html?tab=summary", "/reports/style.css", "/reports/items?page=2"),
    ] {
        let entries = run_shim(document_path);
        assert_eq!(entries.len(), 10, "all recorded requests");
        assert_request(
            &entries,
            0,
            "fetch",
            "POST",
            Some("boot=1"),
            &base,
            None,
            "/init",
        );
        assert_request(
            &entries,
            1,
            "fetch",
            "POST",
            Some("x=1&y=2"),
            &base,
            None,
            relative_items,
        );
        assert_request(
            &entries,
            2,
            "fetch",
            "GET",
            None,
            &base,
            None,
            "/api/data?first=1&second=2",
        );
        assert_request(&entries, 3, "fetch", "GET", None, &base, None, "/top.png");
        assert_request(
            &entries,
            4,
            "fetch",
            "GET",
            None,
            &base,
            None,
            relative_style,
        );
        assert_request(&entries, 5, "fetch", "GET", None, &base, Some("#frag"), "");
        assert_request(
            &entries,
            6,
            "fetch",
            "GET",
            None,
            &base,
            Some("mailto:team@example.com"),
            "",
        );
        assert_request(
            &entries,
            7,
            "fetch",
            "GET",
            None,
            &base,
            Some("https://cdn.example/app.js"),
            "",
        );
        assert_request(
            &entries,
            8,
            "fetch",
            "GET",
            None,
            &base,
            Some("/api/vibe/projects/222/vm-preview?port=1&path=%2F"),
            "",
        );
        assert_request(
            &entries,
            9,
            "xhr",
            "PUT",
            None,
            &base,
            None,
            relative_items,
        );
    }
}

#[test]
fn early_inline_head_request_runs_after_shim_and_is_proxied() {
    let base = proxy_base();
    let html = r##"<!doctype html><html><head><script>
window.fetch("/init", { method: "POST", body: "boot=1" });
window.fetch("items?page=2", { method: "POST", body: "x=1&y=2" });
</script><link rel="stylesheet" href="style.css"></head><body>
<script>window.fetch("later?first=1&second=2");</script>
</body></html>"##;
    let transformed = preview_html::transform_preview_html(html, &base, "/reports/view.html?tab=summary");
    let scripts = script_bodies(&transformed);
    assert!(scripts.len() >= 3, "shim plus head and body scripts");
    assert!(scripts[0].contains("gb vm-preview proxy shim"));
    assert!(scripts[1].contains("window.fetch(\"/init\""));
    let entries = run_scripts_with_harness(&scripts);
    assert_eq!(entries.len(), 3, "early and subsequent requests");
    assert_request(
        &entries,
        0,
        "fetch",
        "POST",
        Some("boot=1"),
        &base,
        None,
        "/init",
    );
    assert_request(
        &entries,
        1,
        "fetch",
        "POST",
        Some("x=1&y=2"),
        &base,
        None,
        "/reports/items?page=2",
    );
    assert_request(
        &entries,
        2,
        "fetch",
        "GET",
        None,
        &base,
        None,
        "/reports/later?first=1&second=2",
    );
}

#[test]
fn proxy_handler_passes_the_actual_document_path_to_the_transformer() {
    let handler =
        include_str!("../../../../../botserver/crates/botvibe/src/projects_api/workspace_preview.rs");
    assert!(handler.contains("resp.url()"));
    assert!(handler.contains("let document_path = match url.query() {"));
    assert!(handler.contains("format!(\"{}?{query}\", url.path())"));
    assert!(handler.contains("serve_inject_preview(text, project_id, port, &document_path)"));
    assert!(handler.contains("format!(\"http://127.0.0.1:{port}{requested_path}\")"));
}
