use super::support::{require_json, require_text, suite, suite_exists};

const MODULES: &[&str] = &[
    "integrations/modules/01_state.js",
    "integrations/modules/02_source_kind.js",
    "integrations/modules/03_details_fields.js",
    "integrations/modules/03b_connect_form.js",
    "integrations/modules/03_details_panel.js",
];

#[test]
fn integrations_connect_harness_loads_the_five_shipped_modules() {
    let harness = suite("tests/webtest-integrations-connect/00_harness.js");
    require_text(&harness, "\"use strict\";", "strict harness");
    require_text(&harness, "var fs = require(\"fs\");", "fs import");
    require_text(&harness, "var path = require(\"path\");", "path import");
    require_text(&harness, "var vm = require(\"vm\");", "vm import");
    require_text(
        &harness,
        r#"var SUITE_DIR = path.resolve(__dirname, "..", "..");"#,
        "suite directory resolves to botui/ui/suite",
    );
    require_text(&harness, "var MODULES = [", "module list");
    for module in MODULES {
        require_text(&harness, &format!("\"{module}\","), "harness module entry");
        assert!(suite_exists(module), "{module} must exist");
    }
    require_text(&harness, "vm.runInContext(readSuite(relPath), context, { filename: relPath });", "modules evaluated in order");
    require_text(&harness, "assert(namespace && typeof namespace.renderDetails === \"function\"", "namespace check");
}

#[test]
fn integrations_connect_harness_exports_runner_and_reporting_contract() {
    let harness = suite("tests/webtest-integrations-connect/00_harness.js");
    for needle in [
        "function test(name, fn)",
        "async function testAsync(name, fn)",
        "function assert(condition, message)",
        "function assertEqual(actual, expected, message)",
        "function readSuite(relPath)",
        "function catalog()",
        "function decode(value)",
        "function stripTags(html)",
        "function attribute(tag, name)",
        "function hasAttribute(tag, name)",
        "function inputTags(html)",
        "function elementFromTag(tag)",
        "function buildForm(html)",
        "function load(options)",
        "function makeRoot()",
        "function report()",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "INTEGRATIONS CONNECT FORM / OFFLINE RESULTS (#3235)",
        "module.exports = {",
    ] {
        require_text(&harness, needle, "harness contract");
    }
    for export in [
        "fs: fs,",
        "path: path,",
        "test: test,",
        "testAsync: testAsync,",
        "assert: assert,",
        "assertEqual: assertEqual,",
        "catalog: catalog,",
        "decode: decode,",
        "stripTags: stripTags,",
        "attribute: attribute,",
        "hasAttribute: hasAttribute,",
        "inputTags: inputTags,",
        "buildForm: buildForm,",
        "makeRoot: makeRoot,",
        "load: load,",
        "report: report,",
    ] {
        require_text(&harness, export, &format!("harness exports {export}"));
    }
}

#[test]
fn integrations_connect_fixture_is_captured_for_four_providers() {
    let fixture = require_json(
        "botui/ui/suite/tests/webtest-integrations-connect/catalog-fixture.json",
    );
    let providers = super::support::array_of(&fixture, "providers", "catalog fixture");
    assert_eq!(providers.len(), 4, "captured providers");
    let ids: Vec<String> = providers
        .iter()
        .map(|entry| super::support::string_of(entry, "id", "provider"))
        .collect();
    assert_eq!(ids.join(","), "whatsapp,msteams,twilio,weather");
}

#[test]
fn integrations_connect_harness_helpers_match_dom_decoding_contract() {
    let fixture = r#"<label class="integrations-field"><input type="password" name="api_key" required aria-label="Access Token, secret, Required"></label>"#;
    let decoded = decode("a &lt;b&gt; &quot;c&quot; &#39;d&#39; &amp; e");
    assert_eq!(decoded, "a <b> \"c\" 'd' & e");
    let stripped = strip_tags("<span>Access Token</span><span>Secret</span>");
    assert_eq!(stripped, "Access Token Secret");
    assert_eq!(
        attribute(r#"<input type="password" name="api_key">"#, "name"),
        Some("api_key".to_string())
    );
    assert_eq!(attribute(r#"<input type="password" name="api_key">"#, "missing"), None);
    assert!(has_attribute(
        r#"<input type="password" name="api_key" required aria-label="x">"#,
        "required"
    ));
    assert!(!has_attribute(
        r#"<input type="password" name="api_key">"#,
        "required"
    ));
    assert_eq!(input_tags(fixture).len(), 1);
}

fn decode(value: &str) -> String {
    value
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in decode(html).chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    let mut normalized = String::new();
    let mut previous_space = true;
    for ch in out.chars() {
        if ch.is_whitespace() {
            if !previous_space {
                normalized.push(' ');
                previous_space = true;
            }
        } else {
            normalized.push(ch);
            previous_space = false;
        }
    }
    normalized.trim().to_string()
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(decode(&rest[..end]))
}

fn has_attribute(tag: &str, name: &str) -> bool {
    let bytes = tag.as_bytes();
    let mut search_from = 0;
    while let Some(found) = tag[search_from..].find(name) {
        let at = search_from + found;
        let before_ok = at > 0 && bytes[at - 1].is_ascii_whitespace();
        let after = at + name.len();
        let after_ok = after < bytes.len()
            && matches!(bytes[after], b' ' | b'/' | b'>' | b'=' | b'\t' | b'\n' | b'\r');
        if before_ok && after_ok {
            return true;
        }
        search_from = after;
    }
    false
}

fn input_tags(html: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find("<input") {
        let candidate = &rest[start..];
        let end = match candidate.find('>') {
            Some(index) => index + 1,
            None => break,
        };
        tags.push(candidate[..end].to_string());
        rest = &candidate[end..];
    }
    tags
}
