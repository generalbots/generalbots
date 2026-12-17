//! Rust port of botui/ui/suite/tests/webtest-ui-mobile-office/02_fixture.js.
//! The JS file builds the shared DOM/VM fixture used by the mobile runtime
//! tests. This port pins the fixture source contracts and mirrors its default
//! state, timer, storage, media-query and uid helpers in pure Rust.

use super::support::{require_text, suite};
use std::collections::BTreeMap;

const FIXTURE: &str = "tests/webtest-ui-mobile-office/02_fixture.js";
const MODULES: [&str; 2] = ["docs/modules/19_mobile.js", "slides/modules/99_mobile.js"];
const FIXED_ISO: &str = "2026-01-15T12:00:00.000Z";

#[derive(Clone, Copy)]
struct Timer {
    id: u32,
}

struct Fixture {
    store: BTreeMap<String, String>,
    timers: Vec<Timer>,
    timer_delays: Vec<u32>,
    timer_id: u32,
    gb_t_calls: Vec<(String, Option<String>)>,
    match_media_calls: Vec<String>,
    keyboard_px: u32,
    selection_text: String,
    caret_rect: bool,
    pointer_fine: bool,
    width: Option<u32>,
    uuid_counter: u32,
}

impl Fixture {
    fn new() -> Self {
        Self {
            store: BTreeMap::new(),
            timers: Vec::new(),
            timer_delays: Vec::new(),
            timer_id: 0,
            gb_t_calls: Vec::new(),
            match_media_calls: Vec::new(),
            keyboard_px: 320,
            selection_text: String::new(),
            caret_rect: false,
            pointer_fine: false,
            width: None,
            uuid_counter: 0,
        }
    }

    fn get_item(&self, key: &str) -> Option<String> {
        self.store.get(key).cloned()
    }

    fn set_item(&mut self, key: &str, value: &str) {
        self.store.insert(key.to_string(), value.to_string());
    }

    fn remove_item(&mut self, key: &str) {
        self.store.remove(key);
    }

    fn clear(&mut self) {
        self.store.clear();
    }

    fn gb_t(&mut self, key: &str, fallback: Option<&str>) -> String {
        self.gb_t_calls
            .push((key.to_string(), fallback.map(|value| value.to_string())));
        match fallback {
            Some(value) => value.to_string(),
            None => key.to_string(),
        }
    }

    fn match_media(&mut self, query: &str) -> bool {
        self.match_media_calls.push(query.to_string());
        let coarse = query.contains("pointer: coarse");
        let narrow = query.contains("max-width: 760px");
        if coarse {
            !self.pointer_fine
        } else if narrow {
            match self.width {
                Some(width) => width <= 760,
                None => true,
            }
        } else {
            false
        }
    }

    fn set_selection(&mut self, text: &str, rect: bool) {
        self.selection_text = text.to_string();
        self.caret_rect = rect;
    }

    fn set_timeout(&mut self, delay: u32) -> u32 {
        self.timer_id += 1;
        self.timers.push(Timer { id: self.timer_id });
        self.timer_delays.push(delay);
        self.timer_id
    }

    fn clear_timeout(&mut self, id: u32) {
        self.timers.retain(|timer| timer.id != id);
    }

    fn flush_one(&mut self) -> Option<u32> {
        if self.timers.is_empty() {
            return None;
        }
        Some(self.timers.remove(0).id)
    }

    fn flush_timers(&mut self, limit: Option<usize>) -> usize {
        let cap = match limit {
            Some(value) => value,
            None => 50,
        };
        let mut count = 0usize;
        while !self.timers.is_empty() && count < cap {
            self.timers.remove(0);
            count += 1;
        }
        count
    }

    fn random_uuid(&mut self) -> String {
        self.uuid_counter += 1;
        format!("{:08}-0000-4000-8000-000000000000", self.uuid_counter)
    }
}

#[test]
fn mobile_office_fixture_modules_fixed_clock_and_app_shapes() {
    let source = suite(FIXTURE);
    for needle in [
        "var MODULES = [\"docs/modules/19_mobile.js\", \"slides/modules/99_mobile.js\"];",
        "var FIXED_NOW = Date.UTC(2026, 0, 15, 12, 0, 0);",
        "function FixedDate() {}",
        "FixedDate.now = function () { return FIXED_NOW; };",
        "FixedDate.prototype.toISOString = function () { return \"2026-01-15T12:00:00.000Z\"; };",
        "function docsApp(doc) {",
        "var app = dom.el(\"div\", { id: \"docs-app\" });",
        "var main = dom.el(\"div\", { class: \"docs-main\" });",
        "var toggle = dom.el(\"button\", { id: \"docsSidebarToggle\" });",
        "var close = dom.el(\"button\", { id: \"docsSidebarClose\" });",
        "var backdrop = dom.el(\"div\", { id: \"docsSidebarBackdrop\" });",
        "var scroller = dom.el(\"div\", { id: \"docs-content\" });",
        "var article = dom.el(\"article\", { class: \"docs-doc-view\", contenteditable: \"true\" });",
        "function slidesApp(doc, opts) {",
        "var toolbarRow = dom.el(\"div\", { class: \"slides-toolbar-row-main\" });",
        "var toolbarLeft = dom.el(\"div\", { class: \"toolbar-left\" });",
        "var sidebar = dom.el(\"div\", { class: \"slides-sidebar\" });",
        "var tabs = dom.el(\"div\", { class: \"sidebar-tabs\" });",
        "var scroll = dom.el(\"div\", { class: \"sl-canvas-scroll\" });",
        "scroll.clientWidth = opts.scrollWidth === undefined ? 504 : opts.scrollWidth;",
        "var canvas = dom.el(\"div\", { class: \"sl-canvas\" });",
        "module.exports = { MODULES, FIXED_NOW, create, docsApp, slidesApp, FixedDate };",
    ] {
        require_text(&source, needle, "mobile-office fixture shape");
    }
    assert_eq!(MODULES.len(), 2, "two shipped mobile IIFEs");
    for module in MODULES {
        assert!(
            super::support::exists(&format!("botui/ui/suite/{module}")),
            "fixture module exists: {module}"
        );
    }
    assert!(
        FIXED_ISO.starts_with("2026-01-15T12:00:00"),
        "fixed ISO clock constant"
    );
}

#[test]
fn mobile_office_fixture_sandbox_stubs_and_loader_contract() {
    let source = suite(FIXTURE);
    for needle in [
        "function create(opts) {",
        "var apps = opts.apps || [\"docs\", \"slides\"];",
        "doc.readyState = opts.readyState || \"loading\";",
        "keyboardPx: opts.keyboardPx === undefined ? 320 : opts.keyboardPx,",
        "selectionText: \"\",",
        "caretRect: null,",
        "selection: null,",
        "function PointerEvent(type, options) {",
        "function MouseEvent(type, options) {",
        "localStorage: {",
        "getItem: function (key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },",
        "setItem: function (key, value) { store[key] = String(value); },",
        "removeItem: function (key) { delete store[key]; },",
        "clear: function () { Object.keys(store).forEach(function (key) { delete store[key]; }); },",
        "crypto: {",
        "randomUUID: function () {",
        "return String(uuidCounter).padStart(8, \"0\") + \"-0000-4000-8000-000000000000\";",
        "matchMedia: function (query) {",
        "if (opts.throwMatchMedia) throw new Error(\"matchMedia unavailable\");",
        "var coarse = query.indexOf(\"pointer: coarse\") >= 0;",
        "var narrow = query.indexOf(\"max-width: 760px\") >= 0;",
        "return fallback === undefined ? key : fallback;",
        "SlideCanvas: opts.slideCanvas === false ? undefined : { scale: 1 },",
        "fx.setSelection = function (text, rect) {",
        "fx.event = function (options) {",
        "fx.flushOne = function () {",
        "fx.flushTimers = function (limit) {",
        "var cap = limit === undefined ? 50 : limit;",
        "var sandbox = {",
        "gbT: win.gbT,",
        "Date: FixedDate,",
        "console: { log: function () {}, warn: function () {}, error: function () {} },",
        "return name === \"--gb-vv-bottom\" ? fx.keyboardPx + \"px\" : \"\";",
        "setTimeout: function (fn, delay) {",
        "clearTimeout: function (id) {",
        "PointerEvent: PointerEvent,",
        "MouseEvent: MouseEvent,",
        "fx.ctx = h.loadModules(MODULES, sandbox);",
        "fx.sandbox = sandbox;",
        "fx.win = win;",
        "fx.keyboard = function (px) { fx.keyboardPx = px; return fx; };",
        "fx.hasWindowListener = function (type) { return !!(windowListeners[type] || []).length; };",
        "fx.hasDocListener = function (type) { return !!(doc._listeners[type] || []).length; };",
    ] {
        require_text(&source, needle, "mobile-office fixture sandbox contract");
    }
}

#[test]
fn mobile_office_fixture_pure_model_defaults_and_helpers() {
    let mut fx = Fixture::new();
    assert_eq!(fx.keyboard_px, 320, "default keyboard px");
    assert_eq!(fx.selection_text, "", "default selection text");
    assert!(!fx.caret_rect, "default caret rect is null");

    assert_eq!(fx.get_item("k"), None);
    fx.set_item("k", "v");
    assert_eq!(fx.get_item("k"), Some("v".to_string()));
    fx.remove_item("k");
    assert_eq!(fx.get_item("k"), None);
    fx.set_item("a", "1");
    fx.clear();
    assert_eq!(fx.get_item("a"), None);

    assert_eq!(fx.gb_t("drive-upload", Some("Upload")), "Upload");
    assert_eq!(fx.gb_t("only-key", None), "only-key");
    assert_eq!(fx.gb_t_calls.len(), 2, "gbT calls recorded");

    assert!(fx.match_media("(pointer: coarse)"), "coarse default true");
    fx.pointer_fine = true;
    assert!(!fx.match_media("(pointer: coarse)"), "fine pointer false");
    assert!(fx.match_media("(max-width: 760px)"), "narrow default true");
    fx.width = Some(761);
    assert!(!fx.match_media("(max-width: 760px)"), "wide viewport false");
    assert!(!fx.match_media("(prefers-color-scheme: dark)"), "other queries false");
    assert_eq!(fx.match_media_calls.len(), 5, "matchMedia calls recorded");

    let first = fx.set_timeout(10);
    let second = fx.set_timeout(0);
    assert_eq!(fx.timer_delays, vec![10, 0], "timer delay log");
    assert_eq!(fx.flush_one(), Some(first), "flushOne preserves order");
    assert_eq!(fx.flush_one(), Some(second));
    assert_eq!(fx.flush_one(), None);

    for _ in 0..55 {
        fx.set_timeout(1);
    }
    assert_eq!(fx.flush_timers(None), 50, "flushTimers default cap 50");
    assert_eq!(fx.timers.len(), 5, "remaining timers kept");
    assert_eq!(fx.flush_timers(Some(2)), 2, "explicit flush limit");
    let pending = fx.set_timeout(3);
    fx.clear_timeout(pending);
    assert_eq!(fx.timers.len(), 3, "clearTimeout removes matching id");

    assert_eq!(
        fx.random_uuid(),
        "00000001-0000-4000-8000-000000000000",
        "first deterministic uid"
    );
    assert_eq!(
        fx.random_uuid(),
        "00000002-0000-4000-8000-000000000000",
        "second deterministic uid"
    );

    fx.set_selection("selected", true);
    assert_eq!(fx.selection_text, "selected");
    assert!(fx.caret_rect);
    fx.set_selection("", false);
    assert_eq!(fx.selection_text, "");
    assert!(!fx.caret_rect);
}
