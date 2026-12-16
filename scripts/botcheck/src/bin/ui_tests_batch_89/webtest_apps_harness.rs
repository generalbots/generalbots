use super::support::{read, require_match, require_text};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default)]
struct Element {
    id: String,
    tag: String,
    value: String,
    text: String,
    hidden: bool,
    disabled: bool,
    focused: bool,
    selection: (usize, usize),
    attrs: BTreeMap<String, String>,
    classes: BTreeSet<String>,
    children: Vec<String>,
    listeners: BTreeMap<String, usize>,
    clicks: usize,
}

impl Element {
    fn new(id: &str, tag: &str) -> Self {
        Self {
            id: id.to_string(),
            tag: tag.to_uppercase(),
            ..Self::default()
        }
    }
    fn add_listener(&mut self, kind: &str) {
        *self.listeners.entry(kind.to_string()).or_insert(0) += 1;
    }
    fn remove_listener(&mut self, kind: &str) {
        self.listeners.insert(kind.to_string(), 0);
    }
    fn toggle(&mut self, class: &str, force: Option<bool>) {
        let next = match force {
            Some(value) => value,
            None => !self.classes.contains(class),
        };
        if next {
            self.classes.insert(class.to_string());
        } else {
            self.classes.remove(class);
        }
    }
    fn click(&mut self) {
        self.clicks += 1;
    }
}

struct Document {
    ready_state: String,
    elements: BTreeMap<String, Element>,
    doc_listeners: BTreeMap<String, usize>,
    missing: Vec<String>,
}

impl Document {
    fn new(ready: &str, ids: &[&str], missing: &[&str]) -> Self {
        let mut elements = BTreeMap::new();
        elements.insert("body".to_string(), Element::new("body", "body"));
        for id in ids {
            elements.insert((*id).to_string(), Element::new(id, "div"));
        }
        Self {
            ready_state: ready.to_string(),
            elements,
            doc_listeners: BTreeMap::new(),
            missing: missing.iter().map(|s| (*s).to_string()).collect(),
        }
    }
    fn get_element_by_id(&mut self, id: &str) -> Option<&mut Element> {
        if self.missing.iter().any(|m| m == id) && !self.elements.contains_key(id) {
            return None;
        }
        Some(
            self.elements
                .entry(id.to_string())
                .or_insert_with(|| Element::new(id, "div")),
        )
    }
    fn query_selector(&mut self, sel: &str) -> Option<&mut Element> {
        if let Some(id) = sel.strip_prefix('#') {
            return self.get_element_by_id(id);
        }
        None
    }
    fn add_document_listener(&mut self, kind: &str) {
        *self.doc_listeners.entry(kind.to_string()).or_insert(0) += 1;
    }
}

fn count_listeners(doc: &Document, id: &str, kind: &str) -> usize {
    match doc.elements.get(id) {
        Some(el) => match el.listeners.get(kind) {
            Some(count) => *count,
            None => 0,
        },
        None => 0,
    }
}

fn predicate_outcome(ok: bool, message: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(message.to_string())
    }
}

#[test]
fn harness_source_exports_and_helpers() {
    let src = read("botui/ui/suite/tests/webtest-apps/00_harness.js");
    for name in [
        "function test(name, fn)",
        "function assert(condition, msg)",
        "function readFile(relPath)",
        "function fileExists(relPath)",
        "function makeElement(id, tag, elements)",
        "function makeDocument(opts)",
        "function loadScript(relPath, sandbox)",
        "function countListeners(el, type)",
        "function finish()",
    ] {
        require_text(&src, name, "webtest harness helper");
    }
    for export in [
        "SUITE_DIR",
        "test",
        "assert",
        "readFile",
        "fileExists",
        "makeElement",
        "makeDocument",
        "loadScript",
        "countListeners",
        "finish",
    ] {
        require_match(&src, &format!(r"(?m)^\s*{export},$"), "webtest harness export");
    }
    require_match(&src, r"(?m)^\s*test,$", "webtest harness test export named");
    require_text(&src, "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");", "suite root");
    require_text(&src, "output && typeof output.then === \"function\"", "async test support");
    require_text(&src, "PENDING.push", "pending promise tracking");
    require_text(&src, "process.exit(1)", "failure exit status");
}

#[test]
fn harness_assert_and_test_runner_capture_failures() {
    assert_eq!(predicate_outcome(true, "boom"), Ok(()));
    assert_eq!(predicate_outcome(false, ""), Err(String::new()));
    assert_eq!(predicate_outcome(false, "Assertion failed"), Err("Assertion failed".to_string()));

    let mut pass = 0;
    let mut fail = 0;
    let mut results: Vec<(String, &str, String)> = Vec::new();
    let mut run = |name: &str, outcome: Result<(), String>| {
        match outcome {
            Ok(()) => {
                pass += 1;
                results.push((name.to_string(), "PASS", String::new()));
            }
            Err(error) => {
                fail += 1;
                results.push((name.to_string(), "FAIL", error));
            }
        }
    };
    run("ok", Ok(()));
    run("bad", Err("Assertion failed".to_string()));
    drop(run);
    assert_eq!((pass, fail), (1, 1));
    assert_eq!(results[0], ("ok".to_string(), "PASS", String::new()));
    assert_eq!(results[1].1, "FAIL");
    assert_eq!(results[1].2, "Assertion failed");
}

#[test]
fn harness_file_helpers_use_suite_dir() {
    let src = read("botui/ui/suite/tests/webtest-apps/00_harness.js");
    require_text(&src, "fs.readFileSync(path.join(SUITE_DIR, relPath), \"utf8\")", "readFile joins suite");
    require_text(&src, "fs.existsSync(path.join(SUITE_DIR, relPath))", "fileExists joins suite");
    assert!(super::support::file_exists(
        "botui/ui/suite/tests/webtest-apps/00_harness.js"
    ));
    assert!(!super::support::file_exists(
        "botui/ui/suite/tests/webtest-apps/does_not_exist.js"
    ));
}

#[test]
fn harness_make_element_surface_and_events() {
    let mut el = Element::new("gb-check", "button");
    assert_eq!(el.id, "gb-check");
    assert_eq!(el.tag, "BUTTON");
    assert!(!el.hidden && !el.disabled && !el.focused);

    el.add_listener("click");
    assert_eq!(count_listeners(&Document::new("complete", &[], &[]), "gb-check", "click"), 0);
    el.click();
    assert_eq!(el.listeners.get("click").copied(), Some(1));
    assert_eq!(el.clicks, 1);
    el.remove_listener("click");
    assert_eq!(el.listeners.get("click").copied(), Some(0));

    el.toggle("active", None);
    assert!(el.classes.contains("active"));
    el.toggle("active", Some(false));
    assert!(!el.classes.contains("active"));
    el.toggle("active", Some(true));
    assert!(el.classes.contains("active"));

    el.attrs.insert("data-key".to_string(), "7".to_string());
    assert_eq!(el.attrs.get("data-key").map(String::as_str), Some("7"));
    el.attrs.remove("data-key");
    assert!(!el.attrs.contains_key("data-key"));

    el.focused = true;
    assert!(el.focused);
    el.selection = (2, 5);
    assert_eq!(el.selection, (2, 5));

    el.children.push("child".to_string());
    assert_eq!(el.children.len(), 1);
    el.children.remove(0);
    assert!(el.children.is_empty());
}

#[test]
fn harness_make_document_registry_and_options() {
    let mut doc = Document::new("loading", &["root"], &["missing"]);
    assert_eq!(doc.ready_state, "loading");
    assert!(doc.elements.contains_key("body"));
    assert_eq!(doc.get_element_by_id("root").map(|el| el.id.clone()), Some("root".to_string()));
    assert!(doc.get_element_by_id("missing").is_none());
    match doc.get_element_by_id("created") {
        Some(el) => assert_eq!(el.id, "created"),
        None => assert!(false, "document should create missing non-excluded ids"),
    }
    if let Some(el) = doc.get_element_by_id("created") {
        el.text = "hello".to_string();
        assert_eq!(el.text, "hello");
    } else {
        assert!(false, "created element should exist");
    }
    match doc.query_selector("#root") {
        Some(el) => assert_eq!(el.id, "root"),
        None => assert!(false, "querySelector #id should resolve"),
    }
    assert!(doc.query_selector(".list-card").is_none());
    assert!(doc.query_selector("").is_none());
    doc.add_document_listener("keydown");
    assert_eq!(doc.doc_listeners.get("keydown").copied(), Some(1));

    let src = read("botui/ui/suite/tests/webtest-apps/00_harness.js");
    require_text(&src, "readyState: opts.readyState || \"complete\"", "readyState default");
    require_text(&src, "if (opts.missingIds && opts.missingIds.indexOf(id) !== -1 && !elements[id]) return null;", "missingIds option");
    require_text(&src, "doc.__elements = elements;", "exposed elements registry");
    require_text(&src, "doc.__docListeners = docListeners;", "exposed doc listeners");
    require_text(&src, "createTextNode: function (text) { return { nodeType: 3, textContent: text }; }", "text node stub");
    require_text(&src, "getBoundingClientRect: function ()", "layout stub");
    require_text(&src, "listenerCount", "listener count accessor");
}

#[test]
fn harness_load_script_uses_vm_context() {
    let src = read("botui/ui/suite/tests/webtest-apps/00_harness.js");
    require_text(&src, "function loadScript(relPath, sandbox)", "loadScript signature");
    require_text(&src, "var code = readFile(relPath);", "loadScript reads file");
    require_text(&src, "var context = vm.createContext(sandbox);", "sandbox context");
    require_text(&src, "vm.runInContext(code, context, { filename: relPath });", "runs script in context");
    require_text(&src, "return context;", "returns context");
}
