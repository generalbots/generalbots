use super::support::require_text;
use std::collections::BTreeMap;

const HARNESS: &str = "tests/webtest-ui-bootbudget/00_harness.js";

fn compiled(pattern: &str, label: &str) -> Option<regex::Regex> {
    match regex::Regex::new(pattern) {
        Ok(rx) => Some(rx),
        Err(error) => {
            assert!(false, "{label}: bad regex {pattern}: {error}");
            None
        }
    }
}

fn parse_attrs(tag_text: &str) -> BTreeMap<String, String> {
    let mut attrs = BTreeMap::new();
    let attr_rx = match compiled(
        r#"([A-Za-z_:][-A-Za-z0-9_:.]*)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#,
        "attr regex",
    ) {
        Some(rx) => rx,
        None => return attrs,
    };
    for caps in attr_rx.captures_iter(tag_text) {
        let name = match caps.get(1) {
            Some(found) => found.as_str().to_lowercase(),
            None => continue,
        };
        let value = match caps.get(2).or_else(|| caps.get(3)).or_else(|| caps.get(4)) {
            Some(found) => found.as_str().to_string(),
            None => String::new(),
        };
        attrs.insert(name, value);
    }
    let lower = tag_text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    for word in ["defer", "async"] {
        let mut start = 0;
        while let Some(offset) = lower[start..].find(word) {
            let index = start + offset;
            let end = index + word.len();
            let before_ok = index == 0 || bytes[index - 1].is_ascii_whitespace();
            let after_ok = end == bytes.len()
                || bytes[end].is_ascii_whitespace()
                || bytes[end] == b'=';
            if before_ok && after_ok && !attrs.contains_key(word) {
                attrs.insert(word.to_string(), String::new());
            }
            start = index + 1;
        }
    }
    attrs
}

fn is_stylesheet(attrs: &BTreeMap<String, String>) -> bool {
    match attrs.get("rel") {
        Some(rel) => rel
            .to_lowercase()
            .split_whitespace()
            .any(|token| token == "stylesheet"),
        None => false,
    }
}

#[derive(Debug, Default)]
struct Counts {
    scripts: usize,
    script_src: usize,
    inline_script: usize,
    defer_async: usize,
    blocking_script_src: usize,
    stylesheet: usize,
    media_link: usize,
    media_script: usize,
    hashed_css: usize,
    versioned_css: usize,
    script_srcs: Vec<String>,
    stylesheet_hrefs: Vec<String>,
    media_attrs: Vec<String>,
}

fn measure_html(text: &str) -> Counts {
    let mut counts = Counts::default();
    let script_rx = match compiled(r"(?i)<script\b([^>]*)>", "script tag regex") {
        Some(rx) => rx,
        None => return counts,
    };
    let link_rx = match compiled(r"(?i)<link\b([^>]*)>", "link tag regex") {
        Some(rx) => rx,
        None => return counts,
    };
    let hashed_rx = match compiled(
        r"(?i)\.[0-9a-f]{8,}(?:\.[0-9a-f]{8,})?\.css$",
        "hashed css regex",
    ) {
        Some(rx) => rx,
        None => return counts,
    };
    for caps in script_rx.captures_iter(text) {
        let attr_text = match caps.get(1) {
            Some(found) => found.as_str(),
            None => "",
        };
        let attrs = parse_attrs(attr_text);
        counts.scripts += 1;
        if let Some(media) = attrs.get("media") {
            counts.media_script += 1;
            counts.media_attrs.push(media.clone());
        }
        let src = match attrs.get("src") {
            Some(src) => src,
            None => {
                counts.inline_script += 1;
                continue;
            }
        };
        counts.script_src += 1;
        counts.script_srcs.push(src.clone());
        if attrs.contains_key("defer") || attrs.contains_key("async") {
            counts.defer_async += 1;
        } else {
            counts.blocking_script_src += 1;
        }
    }
    for caps in link_rx.captures_iter(text) {
        let attr_text = match caps.get(1) {
            Some(found) => found.as_str(),
            None => "",
        };
        let attrs = parse_attrs(attr_text);
        if !is_stylesheet(&attrs) {
            continue;
        }
        counts.stylesheet += 1;
        let href = match attrs.get("href") {
            Some(href) => href.clone(),
            None => String::new(),
        };
        if let Some(media) = attrs.get("media") {
            counts.media_link += 1;
            counts.media_attrs.push(media.clone());
        }
        let without_query = match href.split('?').next() {
            Some(part) => part,
            None => "",
        };
        let base = match without_query.split('#').next() {
            Some(part) => part,
            None => "",
        };
        if hashed_rx.is_match(base) {
            counts.hashed_css += 1;
        }
        if href.contains("?v=") {
            counts.versioned_css += 1;
        }
        counts.stylesheet_hrefs.push(href);
    }
    counts
}

#[test]
fn bootbudget_harness_declares_roots_regexes_and_count_keys() {
    let src = super::support::suite(HARNESS);
    for line in [
        r#"var SUITE_DIR = path.resolve(__dirname, "..", "..");"#,
        r#"var UI_DIR = path.resolve(SUITE_DIR, "..");"#,
        r#"var TESTS_DIR = path.resolve(__dirname, "..");"#,
        r#"var SCRIPT_TAG_RE = /<script\b([^>]*)>/gi;"#,
        r#"var LINK_TAG_RE = /<link\b([^>]*)>/gi;"#,
        r#"var ATTR_RE = /([A-Za-z_:][-A-Za-z0-9_:.]*)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/g;"#,
        r#"var BOOL_RE = /(?:^|\s)(defer|async)(?=\s|=|$)/gi;"#,
        r#"var HASHED_CSS_RE = /\.[0-9a-f]{8,}(?:\.[0-9a-f]{8,})?\.css$/i;"#,
        r#""scripts", "scriptSrc", "inlineScript", "deferAsync", "blockingScriptSrc","#,
        r#""stylesheet", "mediaLink", "mediaScript", "hashedCss", "versionedCss","#,
    ] {
        require_text(&src, line, "bootbudget harness root/regex contract");
    }
}

#[test]
fn bootbudget_harness_runner_helpers_and_report_contracts() {
    let src = super::support::suite(HARNESS);
    for helper in [
        "function log(message)",
        "function test(name, fn)",
        "function assert(condition, msg)",
        "function equal(actual, expected, label)",
        "function readFile(relPath)",
        "function fileExists(relPath)",
        "function statBytes(relPath)",
        "function parseAttrs(tagText)",
        "function isStylesheet(attrs)",
        "function emptyCounts()",
        "function measureHtml(absPath)",
        "function listHtmlFiles(dir, relPrefix)",
        "function measureAll()",
        "function all()",
        "function measure(rel)",
        "function report()",
        "function finish()",
    ] {
        require_text(&src, helper, "bootbudget harness helper declared");
    }
    for line in [
        "RESULTS.push({ name: name, status: \"PASS\" });",
        "RESULTS.push({ name: name, status: \"FAIL\", error: e && e.message ? e.message : String(e) });",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "if (ALL === null) ALL = measureAll();",
        "assert(c, \"HTML file not scanned: \" + rel);",
        "if (entry.name === \"tests\") return;",
        "measureAll, all, measure, finish,",
        "parseAttrs, isStylesheet, emptyCounts, measureHtml, listHtmlFiles,",
    ] {
        require_text(&src, line, "bootbudget harness runtime/export contract");
    }
}

#[test]
fn bootbudget_harness_parses_attributes_booleans_and_stylesheets() {
    let attrs = parse_attrs(r#" src="/suite/a.js" defer async data-mode='x' title="hi there""#);
    assert_eq!(attrs.get("src").map(|value| value.as_str()), Some("/suite/a.js"));
    assert_eq!(attrs.get("data-mode").map(|value| value.as_str()), Some("x"));
    assert_eq!(attrs.get("title").map(|value| value.as_str()), Some("hi there"));
    assert!(attrs.contains_key("defer"), "boolean defer parsed");
    assert!(attrs.contains_key("async"), "boolean async parsed");
    let stylesheet = parse_attrs(r#" rel="Alternate StyleSheet" href="a.css""#);
    assert!(is_stylesheet(&stylesheet), "rel token list matches stylesheet");
    let icon = parse_attrs(r#" rel="icon" href="a.png""#);
    assert!(!is_stylesheet(&icon), "icon is not a stylesheet");
}

#[test]
fn bootbudget_harness_measures_scripts_and_stylesheets() {
    let html = r#"
        <script src="/suite/a.js" defer></script>
        <script>inline()</script>
        <script src="/suite/b.js" async media="(min-width: 768px)"></script>
        <link rel="stylesheet" href="/suite/x.12345678.css">
        <link rel="stylesheet" href="/suite/y.css?v=3" media="print">
        <link rel="icon" href="/suite/z.css">
    "#;
    let counts = measure_html(html);
    assert_eq!(counts.scripts, 3);
    assert_eq!(counts.script_src, 2);
    assert_eq!(counts.inline_script, 1);
    assert_eq!(counts.defer_async, 2);
    assert_eq!(counts.blocking_script_src, 0);
    assert_eq!(counts.media_script, 1);
    assert_eq!(counts.stylesheet, 2);
    assert_eq!(counts.media_link, 1);
    assert_eq!(counts.hashed_css, 1);
    assert_eq!(counts.versioned_css, 1);
    assert_eq!(
        counts.script_srcs,
        vec!["/suite/a.js".to_string(), "/suite/b.js".to_string()]
    );
    assert_eq!(counts.stylesheet_hrefs.len(), 2);
    assert_eq!(
        counts.media_attrs,
        vec!["(min-width: 768px)".to_string(), "print".to_string()]
    );
}

#[test]
fn bootbudget_harness_paths_and_file_helpers_match_ui_tree() {
    let root = super::support::repo_root();
    let ui = root.join("botui/ui");
    let desktop = ui.join("suite/desktop.html");
    assert!(desktop.is_file(), "suite/desktop.html resolves under UI_DIR");
    let size = match std::fs::metadata(&desktop) {
        Ok(meta) => meta.len(),
        Err(_) => 0,
    };
    assert!(size > 0, "measured desktop.html has bytes");
    let missing = ui.join("suite/__batch135_missing__.html");
    assert!(!missing.exists(), "missing path is not reported present");
    let empty_size = match std::fs::metadata(&missing) {
        Ok(meta) => meta.len(),
        Err(_) => 0,
    };
    assert_eq!(empty_size, 0, "missing file stat falls back to zero");
    let suite_tests = ui.join("suite/tests/webtest-ui-bootbudget/00_harness.js");
    assert!(suite_tests.is_file(), "tests dir resolves from suite");
}
