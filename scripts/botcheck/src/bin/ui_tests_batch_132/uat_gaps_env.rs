use super::support::{find_index, read, require_text};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const ENV_JS: &str = "botui/ui/suite/tests/webtest-uat-gaps/00_env.js";

#[derive(Clone, Debug, Default)]
struct MemoryStore {
    data: BTreeMap<String, Value>,
}

impl MemoryStore {
    fn with_seed(seed: &[(&str, Value)]) -> Self {
        let mut data = BTreeMap::new();
        for (key, value) in seed {
            data.insert((*key).to_string(), value.clone());
        }
        Self { data }
    }

    fn get_item(&self, key: &str) -> Option<Value> {
        self.data.get(key).cloned()
    }

    fn set_item(&mut self, key: &str, value: &str) {
        self.data
            .insert(key.to_string(), Value::String(value.to_string()));
    }

    fn remove_item(&mut self, key: &str) {
        self.data.remove(key);
    }
}

fn gb_store_get(store: &MemoryStore, key: &str, fallback: Value) -> Value {
    match store.get_item(key) {
        None => fallback,
        Some(Value::String(raw)) => match serde_json::from_str::<Value>(&raw) {
            Ok(parsed) => parsed,
            Err(_) => fallback,
        },
        Some(other) => other,
    }
}

fn gb_t(key: &str, fallback: Option<&str>) -> String {
    match fallback {
        None => key.to_string(),
        Some(value) => value.to_string(),
    }
}

#[test]
fn uat_gaps_env_source_declares_store_and_sandbox_contracts() {
    let src = read(ENV_JS);
    require_text(
        &src,
        r#"var h = require("../webtest-apps/00_harness");"#,
        "env reuses webtest-apps harness",
    );
    require_text(&src, "function makeStore(seed)", "store factory");
    require_text(&src, "var data = Object.assign({}, seed || {});", "seed copied");
    require_text(
        &src,
        "return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null;",
        "missing store key returns null",
    );
    require_text(
        &src,
        "setItem: function (key, value) { data[key] = String(value); },",
        "setItem coerces to string",
    );
    require_text(
        &src,
        "removeItem: function (key) { delete data[key]; },",
        "removeItem deletes",
    );
    require_text(
        &src,
        "function baseSandbox(doc, store, extra)",
        "sandbox factory",
    );
    require_text(&src, "function loadAll(sandbox, paths)", "module loader");
    require_text(
        &src,
        "paths.forEach(function (relativePath) { h.loadScript(relativePath, sandbox); });",
        "loadAll runs scripts in order",
    );
    require_text(&src, "return sandbox;", "loadAll returns sandbox");
    require_text(&src, "h: h,", "harness exported");
    require_text(&src, "makeStore: makeStore,", "store factory exported");
    require_text(&src, "baseSandbox: baseSandbox,", "baseSandbox exported");
    require_text(&src, "loadAll: loadAll,", "loadAll exported");
}

#[test]
fn uat_gaps_env_sandbox_defaults_and_self_reference() {
    let src = read(ENV_JS);
    for default in [
        "window: null,",
        "document: doc,",
        "localStorage: store ? store.api : makeStore().api,",
        "gbT: function (key, fallback) { return fallback === undefined ? key : fallback; },",
        "gbFormatDate: function () { return \"stub-date\"; },",
        "gbFormatDateTime: function () { return \"stub-date-time\"; },",
        "gbLogError: function () {},",
        "navigator: { clipboard: { writeText: function () { return Promise.resolve(); } } },",
        "setTimeout: function () { return 0; },",
        "clearTimeout: function () {},",
        "setInterval: function () { return 0; },",
        "clearInterval: function () {},",
    ] {
        require_text(&src, default, "sandbox default present");
    }
    require_text(
        &src,
        "sandbox.gbStoreGet = function (key, fallback) {",
        "gbStoreGet helper defined",
    );
    require_text(
        &src,
        "try { return JSON.parse(raw); } catch (e) { return fallback; }",
        "gbStoreGet falls back on invalid JSON",
    );
    let extra_at = find_index(&src, "if (extra) {", "extra overrides");
    let window_at = find_index(&src, "sandbox.window = sandbox;", "window self reference");
    assert!(
        extra_at < window_at,
        "extra overrides must run before window self-reference is restored"
    );
    assert_eq!(gb_t("only-key", None), "only-key");
    assert_eq!(gb_t("only-key", Some("Fallback")), "Fallback");
    assert_eq!(gb_t("notes.add", Some("Add note")), "Add note");
}

#[test]
fn uat_gaps_env_memory_store_get_set_remove_and_seed_copy() {
    let seed = [("gb-sticky-notes", json!("[]")), ("count", json!(3))];
    let mut store = MemoryStore::with_seed(&seed);
    assert_eq!(store.get_item("gb-sticky-notes"), Some(json!("[]")));
    assert_eq!(store.get_item("count"), Some(json!(3)));
    assert_eq!(store.get_item("missing"), None);
    store.set_item("count", "7");
    assert_eq!(store.get_item("count"), Some(json!("7")));
    store.remove_item("count");
    assert_eq!(store.get_item("count"), None);
    let original = MemoryStore::with_seed(&seed);
    assert_eq!(original.get_item("count"), Some(json!(3)));
}

#[test]
fn uat_gaps_env_gb_store_get_parses_json_and_keeps_fallback() {
    let mut store = MemoryStore::with_seed(&[("json", json!("{\"a\":1}")), ("bad", json!("{oops"))]);
    assert_eq!(
        gb_store_get(&store, "json", json!("fallback")),
        json!({"a": 1})
    );
    assert_eq!(
        gb_store_get(&store, "bad", json!("fallback")),
        json!("fallback")
    );
    assert_eq!(
        gb_store_get(&store, "absent", json!([])),
        json!([])
    );
    store.set_item("note", "call the accountant");
    assert_eq!(
        gb_store_get(&store, "note", json!("fallback")),
        json!("fallback"),
        "raw non-JSON string falls back"
    );
    store.set_item("raw-json", "\"hello\"");
    assert_eq!(
        gb_store_get(&store, "raw-json", json!("fallback")),
        json!("hello")
    );
}
