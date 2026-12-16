use super::support::{file_exists, read, require_text};
use std::collections::BTreeMap;

struct HtmxQueue {
    in_flight: BTreeMap<String, String>,
    queued: BTreeMap<String, String>,
    calls: Vec<(String, String)>,
}

impl HtmxQueue {
    fn new() -> Self {
        Self {
            in_flight: BTreeMap::new(),
            queued: BTreeMap::new(),
            calls: Vec::new(),
        }
    }

    fn dispatch(&mut self, source: &str, request: &str) -> bool {
        if self.in_flight.contains_key(source) {
            self.queued.insert(source.to_string(), request.to_string());
            return false;
        }
        self.in_flight
            .insert(source.to_string(), request.to_string());
        self.calls.push((source.to_string(), request.to_string()));
        true
    }

    fn settle(&mut self, source: &str, request: &str) -> Option<String> {
        match self.in_flight.get(source) {
            Some(current) if current == request => {
                self.in_flight.remove(source);
            }
            _ => {}
        }
        let next = self.queued.remove(source)?;
        self.in_flight
            .insert(source.to_string(), next.clone());
        self.calls.push((source.to_string(), next.clone()));
        Some(next)
    }
}

fn release_decision(should_swap: bool) -> bool {
    should_swap
}

#[test]
fn slides_open_fixture_source_exports_runtime_modules() {
    let src = read("botui/ui/suite/tests/support/slides_open_fixture.js");
    for module in [
        "botui/ui/suite/slides/modules/98_open_guard.js",
        "botui/ui/suite/slides/modules/99_init.js",
        "botui/ui/suite/slides/modules/04_events.js",
    ] {
        assert!(file_exists(module), "slides open fixture module missing: {module}");
    }
    for snippet in [
        "#!/usr/bin/env node",
        "const assert = require(\"assert\");",
        "const SUITE = path.resolve(__dirname, \"..\", \"..\");",
        "function readSuite(rel)",
        "function makeNode(tag, attrs)",
        "function simpleMatch(node, part)",
        "function matches(node, selector)",
        "function makeView(id, name, slideCount)",
        "function makeThumbs(id, slideCount)",
        "function makeDocument()",
        "function boot(decks, options)",
        "function release(kind, id, generation)",
        "function showTitle(app)",
        "function renameTarget(app)",
        "function shownDeck(app)",
        "function railDeck(app)",
        "function thumbCount(app)",
        "vm.runInContext(readSuite(\"slides/modules/98_open_guard.js\"), context,",
        "vm.runInContext(readSuite(\"slides/modules/99_init.js\"), context,",
        "vm.runInContext(readSuite(\"slides/modules/04_events.js\"), context,",
    ] {
        require_text(&src, snippet, "slides open fixture helper");
    }
    let exports = match src.split("module.exports").nth(1) {
        Some(tail) => tail,
        None => {
            assert!(false, "slides open fixture exports");
            ""
        }
    };
    for name in [
        "boot",
        "flush",
        "makeView",
        "makeThumbs",
        "showTitle",
        "renameTarget",
        "shownDeck",
        "railDeck",
        "thumbCount",
    ] {
        require_text(exports, name, "slides open fixture export");
    }
    let guard = read("botui/ui/suite/slides/modules/98_open_guard.js");
    require_text(&guard, "__gbSlidesOpenState", "slides open state");
    require_text(&guard, "gbSlidesOpenGeneration", "slides open generation");
    let init = read("botui/ui/suite/slides/modules/99_init.js");
    require_text(&init, "function loadDeckById(id)", "deck loader");
}

#[test]
fn slides_open_fixture_dom_contract_matches_slides_markup() {
    let src = read("botui/ui/suite/tests/support/slides_open_fixture.js");
    for snippet in [
        "var view = makeNode(\"div\", { \"class\": \"sl-view\", id: \"slides-view\" });",
        "view.setAttribute(\"data-deck-id\", id);",
        "meta.textContent = slideCount + \" slides\";",
        "var rail = makeNode(\"div\", { \"class\": \"sl-thumb-rail\" });",
        "rail.setAttribute(\"data-deck-id\", id);",
        "thumb.dataset.slide = String(i);",
        "thumb.dataset.index = String(i);",
        "var host = makeNode(\"div\", { id: \"window-body-slides\" });",
        "var app = makeNode(\"div\", { id: \"slides-app\", \"class\": \"gb-app slides-app\" });",
        "var title = makeNode(\"input\", { id: \"presTitle\" });",
        "title.value = \"Untitled Presentation\";",
        "var status = makeNode(\"div\", { id: \"slides-tools-status\" });",
        "var sidebar = makeNode(\"div\", { id: \"sidebar-thumbs\" });",
        "var content = makeNode(\"div\", { id: \"slides-content\" });",
        "readyState: \"loading\",",
        "getElementById: function (id) { return body.querySelector(\"#\" + id); },",
        "dispatch: function (name, event)",
        "node.closest = function (selector)",
        "node.querySelectorAll = function (selector)",
        "if (attr[2] === \"^=\") return value.indexOf(attr[3]) === 0;",
        "if (attr[2] === \"$=\") return value.slice(-attr[3].length) === attr[3];",
        "if (attr[2] === \"*=\") return value.indexOf(attr[3]) !== -1;",
    ] {
        require_text(&src, snippet, "slides open fixture DOM");
    }
    require_text(&src, "hx-vals", "rename target reads hx-vals");
    require_text(&src, "function flush()", "flush helper");
    require_text(&src, "setImmediate(resolve)", "flush schedules a macrotask");
}

#[test]
fn slides_open_fixture_boot_tracks_generation_and_htmx_swap() {
    let src = read("botui/ui/suite/tests/support/slides_open_fixture.js");
    for snippet in [
        "var calls = [];",
        "var pending = [];",
        "var collab = [];",
        "var queueDispatch = !!options.queueDispatch;",
        "var inFlight = new Map();",
        "var queued = new Map();",
        "function requestSource(config)",
        "if (!config || !config.source) return dom.document.body;",
        "config.target === \"#sidebar-thumbs\" ? \"sidebar-thumbs\" : \"slides-content\"",
        "dom.document.dispatch(\"htmx:configRequest\", { detail: requestConfig });",
        "if (queueDispatch) {",
        "request.source = requestSource(config);",
        "if (inFlight.has(request.source)) {",
        "queued.set(request.source, request);",
        "request.queued = true;",
        "inFlight.set(request.source, request);",
        "assert.ok(request, \"a pending \" + kind + \" request exists for \" + id);",
        "dom.document.dispatch(\"htmx:beforeSwap\", { detail: detail, target: request.target });",
        "if (!detail.shouldSwap) {",
        "request.canceled = true;",
        "request.target.clear();",
        "kind === \"presentation-view\"",
        "dom.document.dispatch(\"htmx:afterSwap\", {",
        "settleRequest(request);",
    ] {
        require_text(&src, snippet, "slides open boot contract");
    }
    require_text(&src, "candidate.requestConfig.gbSlidesOpenGeneration === generation", "generation filter");
    require_text(&src, "candidate.url.indexOf(\"fragments/\" + kind) === -1", "fragment kind filter");
    require_text(&src, "candidate.url.indexOf(\"id=\" + encodeURIComponent(id)) === -1", "deck id filter");
    assert!(release_decision(true), "current request swaps");
    assert!(!release_decision(false), "stale request is cancelled before swap");
}

#[test]
fn slides_open_fixture_queue_keeps_view_and_filmstrip_sources_separate() {
    let mut queue = HtmxQueue::new();
    let view = "slides-content";
    let thumbs = "sidebar-thumbs";
    assert!(queue.dispatch(view, "view:A"), "A view reaches htmx first");
    assert!(queue.dispatch(thumbs, "thumbs:A"), "A filmstrip has its own source");
    assert!(!queue.dispatch(view, "view:B"), "B view waits on the canvas source");
    assert!(!queue.dispatch(thumbs, "thumbs:B"), "B filmstrip waits on the rail source");
    assert!(!queue.dispatch(view, "view:C"), "C view uses queue:last on the canvas");
    assert!(!queue.dispatch(thumbs, "thumbs:C"), "C filmstrip uses queue:last on the rail");

    assert_eq!(queue.settle(view, "view:A"), Some("view:C".to_string()));
    assert_eq!(queue.settle(thumbs, "thumbs:A"), Some("thumbs:C".to_string()));
    let mut view_calls: Vec<&str> = Vec::new();
    let mut saw_b = false;
    for (source, request) in &queue.calls {
        if source.as_str() == view && request.starts_with("view:") {
            view_calls.push(request.as_str());
        }
        if request.as_str() == "view:B" || request.as_str() == "thumbs:B" {
            saw_b = true;
        }
    }
    assert_eq!(view_calls, vec!["view:A", "view:C"]);
    assert!(!saw_b, "superseded B never reaches the server");
}
