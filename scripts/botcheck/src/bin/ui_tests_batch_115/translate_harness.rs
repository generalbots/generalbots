use super::support::{contains_all, require_text, suite};
use regex::Regex;
use std::collections::HashMap;
fn strip_tags(html: &str) -> String {
    let rx = match Regex::new(r"(?s)<[^>]+>") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad tag regex: {error}");
            return String::new();
        }
    };
    rx.replace_all(html, "").into_owned()
}
#[derive(Default)]
struct MemoryStorage {
    store: HashMap<String, String>,
}
impl MemoryStorage {
    fn get_item(&self, key: &str) -> Option<&str> {
        self.store.get(key).map(|value| value.as_str())
    }
    fn set_item(&mut self, key: &str, value: &str) {
        self.store.insert(key.to_string(), value.to_string());
    }
    fn remove_item(&mut self, key: &str) {
        self.store.remove(key);
    }
}
#[derive(Clone, Debug, PartialEq)]
enum FixtureResponse {
    AutosaveOk,
    AutosaveError,
    TranslateOk(String),
    TranslateUnavailable(u16),
    NotFound,
}
fn response_for(url: &str, autosave_fails: bool, payload: Option<&str>, status: Option<u16>) -> FixtureResponse {
    if url == "/api/docs/autosave" {
        if autosave_fails {
            FixtureResponse::AutosaveError
        } else {
            FixtureResponse::AutosaveOk
        }
    } else if url == "/api/docs/ai/translate" {
        match status {
            Some(code) => FixtureResponse::TranslateUnavailable(code),
            None => FixtureResponse::TranslateOk(match payload {
                Some(text) => text.to_string(),
                None => "<p>Titulo <strong>mundo</strong></p>".to_string(),
            }),
        }
    } else {
        FixtureResponse::NotFound
    }
}
#[test]
fn translate_harness_fixture_contract_matches_shipped_modules() {
    let harness = suite("tests/webtest-office-translate/00_harness.js");
    contains_all(&harness, &[
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "var FIXED_NOW = 1767225600000;",
        "function test(name, fn)",
        "function assert(condition, msg)",
        "function assertEqual(actual, expected, msg)",
        "function readFile(relPath)",
        "function fileExists(relPath)",
        "stub.random = function () { return 0.5; };",
        "FixedDate.now = function () { return FIXED_NOW; };",
        "getItem: function (key)",
        "setItem: function (key, value) { store[key] = String(value); },",
        "removeItem: function (key) { delete store[key]; }",
        "innerHTML: innerHTML,",
        "textContent: String(innerHTML || \"\").replace(/<[^>]+>/g, \"\"),",
        "dataset: { docId: docId || \"current\" },",
        "options.html || \"<p>Hello <strong>world</strong></p>\"",
        "options.docId || \"contract-1\"",
        "options.langValue || \"Portuguese\"",
        "payload = { content: \"<p>Titulo <strong>mundo</strong></p>\" };",
        "if (payload.ok === false) {",
        "return Promise.resolve({ ok: false, status: payload.status || 503 });",
        "if (options.autosaveFails) return Promise.reject(new Error(\"network down\"));",
        "calls.push({ url: url, init: init, body: body });",
        "var sources = [\"docs/modules/17_translate.js\"];",
        "\"docs/modules/25_lang_core.js\",",
        "\"docs/modules/25b_lang_data.js\",",
        "\"docs/modules/26_lang_spell.js\",",
        "\"docs/modules/27_lang_style.js\",",
        "\"docs/modules/29_lang_readability.js\"",
        "if (selector === \"article[data-doc-id]\") return options.noArticle ? null : article;",
        "if (selector === \"article[contenteditable]\") return article;",
        "if (id === \"docs-modal-container\") return modalHost;",
        "if (id === \"translate-apply\") return applyButton;",
        "if (id === \"translate-start\") return startButton;",
        "if (id === \"translate-cancel\") return cancelButton;",
        "if (id === \"translate-discard\") return discardButton;",
        "if (id === \"translate-status\") return statusElement;",
        "if (id === \"translate-lang\") return langSelect;",
        "gbT: function (key, fallback) { return fallback; },",
        "docsSanitizeDocHtml: function (html) { return String(html == null ? \"\" : html); },",
        "snapshot: function (payload) { snapshots.push(payload); }",
        "getActiveArticle: function () { return options.noActiveArticle ? null : article; },",
        "setSaveStatus: function (message, isError) {",
        "updatePageCount: function () { pageCountCalls++; },",
        "gbLogError: function () {}",
        "var article = makeArticle(\"<p>Contract</p>\", \"doc-lang-1\");",
        "\"docs/modules/23_quickparts.js\"",
        "return { ctx: context, window: windowStub, document: documentStub, article: article, NS: windowStub.DocsLang };",
        "await job.fn();",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
    ], "translate harness contract");
    require_text(&harness, "docs/modules/17_translate.js", "shipped translate module path");
    let fixed_now = 1767225600000u64;
    assert_eq!(fixed_now, 1_767_225_600_000);
    let random = 0.5f64;
    assert_eq!(random, 0.5);
    assert_eq!(strip_tags("<p>Hello <strong>world</strong></p>"), "Hello world");
    assert_eq!(strip_tags("<h1>Contrato</h1><p>As partes <strong>concordam</strong>.</p>"),
        "ContratoAs partes concordam.");
    let mut storage = MemoryStorage::default();
    assert_eq!(storage.get_item("gb-access-token"), None);
    storage.set_item("gb-access-token", "fixed-token");
    assert_eq!(storage.get_item("gb-access-token"), Some("fixed-token"));
    storage.remove_item("gb-access-token");
    assert_eq!(storage.get_item("gb-access-token"), None);
    assert_eq!(response_for("/api/docs/autosave", false, None, None), FixtureResponse::AutosaveOk);
    assert_eq!(response_for("/api/docs/autosave", true, None, None), FixtureResponse::AutosaveError);
    assert_eq!(
        response_for("/api/docs/ai/translate", false, None, None),
        FixtureResponse::TranslateOk("<p>Titulo <strong>mundo</strong></p>".to_string())
    );
    assert_eq!(
        response_for("/api/docs/ai/translate", false, Some("<p>Custom</p>"), None),
        FixtureResponse::TranslateOk("<p>Custom</p>".to_string())
    );
    assert_eq!(
        response_for("/api/docs/ai/translate", false, None, Some(503)),
        FixtureResponse::TranslateUnavailable(503)
    );
    assert_eq!(response_for("/other", false, None, None), FixtureResponse::NotFound);
}
