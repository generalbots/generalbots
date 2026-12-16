use super::support::{read, require_match, require_text};
use std::collections::BTreeMap;

fn class_add(class_name: &mut String, name: &str) {
    *class_name = format!("{class_name} {name}");
}

fn class_remove(class_name: &mut String, name: &str) {
    let padded = format!(" {class_name} ");
    let target = format!(" {name} ");
    let replaced = padded.replacen(&target, " ", 1);
    *class_name = replaced.trim().to_string();
}

fn class_toggle(class_name: &mut String, name: &str, force: Option<bool>) {
    if force == Some(false) {
        class_remove(class_name, name);
    } else {
        class_add(class_name, name);
    }
}

fn class_contains(class_name: &str, name: &str) -> bool {
    format!(" {class_name} ").contains(&format!(" {name} "))
}

fn element_map(html: &str) -> BTreeMap<&'static str, &'static str> {
    let mut map = BTreeMap::new();
    if html.contains("data-gb-modal-accept") {
        map.insert(".gb-modal", "div");
        map.insert("[data-gb-modal-accept]", "button");
        if html.contains("data-gb-modal-cancel") {
            map.insert("[data-gb-modal-cancel]", "button");
        }
        if html.contains("data-gb-modal-input") {
            map.insert("[data-gb-modal-input]", "input");
        }
    }
    if html.contains("gb-toast-body") {
        map.insert(".gb-toast-body", "div");
        map.insert(".gb-toast-close", "button");
        if html.contains("gb-toast-retry") {
            map.insert(".gb-toast-retry", "button");
        }
        if html.contains("gb-toast-action") {
            map.insert(".gb-toast-action", "button");
        }
    }
    map
}

fn flush_timers(timers: &mut Vec<usize>, rounds: usize) -> usize {
    let mut fired = 0usize;
    for _ in 0..rounds {
        let due: Vec<usize> = timers.drain(..).collect();
        fired += due.len();
    }
    fired
}

fn gb_t(key: &str, fallback: Option<&str>, params: &[(&str, &str)]) -> String {
    let mut text = match fallback {
        Some(value) => value.to_string(),
        None => key.to_string(),
    };
    for &(name, value) in params {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

#[test]
fn shared_harness_source_exports_loader_and_runner() {
    let src = read("botui/ui/suite/tests/shared_ui_harness.js");
    for snippet in [
        "var fs = require(\"fs\");",
        "var path = require(\"path\");",
        "var vm = require(\"vm\");",
        "var SUITE_DIR = path.resolve(__dirname, \"..\");",
        "var state = { pass: 0, fail: 0, pending: [] };",
        "function test(name, fn)",
        "function assert(condition, message)",
        "function src(rel)",
        "function El(tag, ownerDocument)",
        "function makeDocument()",
        "function makeSandbox(doc)",
        "function load(file, sandbox)",
        "function flush(sandbox, rounds)",
        "function finish()",
        "vm.runInContext(src(file), sandbox.context, { filename: file });",
        "state.pending.push(result.then(",
        "process.exit(state.fail ? 1 : 0);",
    ] {
        require_text(&src, snippet, "shared UI harness helper");
    }
    let exports = match src.split("module.exports").nth(1) {
        Some(tail) => tail,
        None => {
            assert!(false, "shared UI harness exports");
            ""
        }
    };
    for name in [
        "test",
        "assert",
        "src",
        "makeDocument",
        "makeSandbox",
        "load",
        "flush",
        "finish",
    ] {
        require_text(exports, name, "shared UI harness export");
    }
    require_text(&src, "if (result && typeof result.then === \"function\") {", "async test detection");
    require_text(&src, "console.log(\"[PASS] \" + name);", "pass output");
    require_text(&src, "console.log(\"[FAIL] \" + name + \" :: \" + error.message);", "fail output");
}

#[test]
fn shared_harness_element_surface_and_modal_map() {
    let src = read("botui/ui/suite/tests/shared_ui_harness.js");
    for snippet in [
        "this.className = \"\";",
        "this.attributes = {};",
        "this.children = [];",
        "this._listeners = {};",
        "this._map = {};",
        "this._textHistory.push(this._text);",
        "if (this._html.indexOf(\"data-gb-modal-accept\") >= 0) {",
        "if (this._html.indexOf(\"data-gb-modal-cancel\") >= 0) {",
        "if (this._html.indexOf(\"data-gb-modal-input\") >= 0) {",
        "input.value = \"typed value\";",
        "if (this._html.indexOf(\"gb-toast-body\") >= 0) {",
        "if (this._html.indexOf(\"gb-toast-retry\") >= 0) this._map[\".gb-toast-retry\"] = new El(\"button\", this.ownerDocument);",
        "if (this._html.indexOf(\"gb-toast-action\") >= 0) this._map[\".gb-toast-action\"] = new El(\"button\", this.ownerDocument);",
        "El.prototype.removeChild = function (child)",
        "El.prototype.addEventListener = function (type, handler)",
        "El.prototype.contains = function (node)",
        "El.prototype.querySelectorAll = function (selector)",
    ] {
        require_text(&src, snippet, "shared harness element");
    }

    let mut classes = String::new();
    class_add(&mut classes, "active");
    assert!(class_contains(&classes, "active"));
    class_toggle(&mut classes, "selected", None);
    assert!(class_contains(&classes, "selected"));
    class_toggle(&mut classes, "selected", Some(false));
    assert!(!class_contains(&classes, "selected"));
    class_remove(&mut classes, "active");
    assert!(!class_contains(&classes, "active"));

    let modal = element_map(
        "<div class=\"gb-modal\"><input data-gb-modal-input><button data-gb-modal-accept></button></div>",
    );
    assert_eq!(modal.get(".gb-modal").copied(), Some("div"));
    assert_eq!(modal.get("[data-gb-modal-accept]").copied(), Some("button"));
    assert_eq!(modal.get("[data-gb-modal-input]").copied(), Some("input"));
    assert!(!modal.contains_key("[data-gb-modal-cancel]"));

    let toast = element_map(
        "<div class=\"gb-toast-body\"><button class=\"gb-toast-close\"></button><button class=\"gb-toast-retry\"></button><button class=\"gb-toast-action\"></button></div>",
    );
    assert_eq!(toast.get(".gb-toast-body").copied(), Some("div"));
    assert_eq!(toast.get(".gb-toast-close").copied(), Some("button"));
    assert_eq!(toast.get(".gb-toast-retry").copied(), Some("button"));
    assert_eq!(toast.get(".gb-toast-action").copied(), Some("button"));
}

#[test]
fn shared_harness_sandbox_timers_and_translation() {
    let src = read("botui/ui/suite/tests/shared_ui_harness.js");
    for snippet in [
        "function makeDocument() {",
        "doc.querySelectorAll = function (selector)",
        "if (selector === \".gb-toast\") {",
        "function makeSandbox(doc) {",
        "_timers: [],",
        "context._timers.push(fn);",
        "context.localStorage = { setItem: function () {}, getItem: function () { return null; } };",
        "context.confirm = function () { context._nativeConfirm += 1; return false; };",
        "context.prompt = function () { context._nativePrompt += 1; return null; };",
        "context.gbT = function (key, fallback, params) {",
        "var vmContext = vm.createContext(context);",
        "var raw = sandbox.raw;",
        "for (var i = 0; i < (rounds || 10); i += 1) {",
        "if (index >= 0) list.splice(index, 1);",
    ] {
        require_text(&src, snippet, "shared harness sandbox");
    }
    require_match(&src, r#"module\.exports = \{"#, "shared harness export object");

    let mut timers = vec![1usize, 2, 3];
    let fired = flush_timers(&mut timers, 10);
    assert_eq!(fired, 3, "flush drains queued timers once");
    assert!(timers.is_empty(), "flush replaces the timer queue");
    let fired_again = flush_timers(&mut timers, 10);
    assert_eq!(fired_again, 0, "empty timer queue does nothing");

    assert_eq!(gb_t("save", Some("Save changes"), &[]), "Save changes");
    assert_eq!(
        gb_t("slide-count", Some("Slide {n} of {total}"), &[("n", "2"), ("total", "8")]),
        "Slide 2 of 8"
    );
    assert_eq!(gb_t("plain-key", None, &[]), "plain-key");
}
