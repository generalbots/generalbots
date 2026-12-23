//! Run the shipped Browser navigation module with controllable responses and timers.

use rquickjs::{Context, Runtime};

const NAV: &str = include_str!("../../../../../botui/ui/suite/browser/browser-nav.js");
const SCENARIO: &str = r#"
const page = { historyIndex: -1, history: [], url: "" };
const controls = { "btn-back": {}, "btn-forward": {}, "browser-url": {} };
const iframe = { removeAttribute() {}, getAttribute() {}, setAttribute() {} };
const errors = [];
const timers = new Set();
function setTimeout(cb) { timers.add(cb); return cb; }
function clearTimeout(cb) { timers.delete(cb); }
class URL {
    constructor(path) {
        this.pathname = this.href = path;
        this.origin = path.startsWith("/") ? window.location.origin : "https://external.example";
    }
}
let finish;
const body = new Promise(resolve => { finish = resolve; });
async function fetch() { return { ok: false, json: () => body }; }
const nav = window.GBBrowserNav.create({
    root: { querySelector: () => ({}) },
    state: { pages: [page], activePage: 0 },
    q: id => controls[id], t: (key, fallback) => fallback, updateTabs() {},
    core: {
        ensureIframe: () => iframe, clearNotice() {}, setPageLoading() {}, setPageStatus() {},
        setPageInfo() {}, setSecurityInfo() {}, defaultContext() {},
        titleFromUrl: url => url, isUrl: () => true,
        showEmbedFailure: (host, kind) => errors.push(kind),
    }
});
function check(condition, message) { if (!condition) throw Error(message); }
async function run() {
    nav.goHome();
    check(controls["btn-back"].disabled, "initial Home has no previous page");
    await nav.navigateTo("/suite/a");
    await nav.navigateTo("/suite/b");
    nav.goHome();
    nav.goHome();
    check(controls["btn-forward"].disabled && !controls["btn-back"].disabled, "Home controls");
    nav.goBack();
    check(page.url === "/suite/b", "Back restores the last address");
    nav.goForward();
    check(controls["browser-url"].value === "", "Forward restores Home");
    await nav.navigateTo("/suite/c");
    nav.goBack();
    check(page.url === "", "Back restores Home");
    nav.goBack();
    nav.goHome();
    check(page.history.join("|") === "/suite/a|/suite/b|", "new Home replaces forward history");
    check(controls["btn-forward"].disabled, "Forward disabled");

    const pending = nav.navigateTo("https://external.example/");
    await Promise.resolve();
    await nav.navigateTo("/suite/a");
    const timeout = page.timer;
    finish({ message: "late error" });
    await pending;
    check(!errors.length, "stale error must not cover the new page");
    check(timers.has(timeout), "new page retains its timeout");
}
run().then(() => { globalThis.result = "ok"; }, error => { globalThis.result = String(error); });
"#;

#[test]
fn home_history_and_superseded_requests() -> Result<(), String> {
    let runtime = Runtime::new().map_err(|error| error.to_string())?;
    let context = Context::full(&runtime).map_err(|error| error.to_string())?;
    let setup = "var window = { location: { origin: 'https://workspace.example' } };";
    context
        .with(|ctx| {
            ctx.eval::<(), _>(setup)?;
            ctx.eval::<(), _>(NAV)?;
            ctx.eval::<(), _>(SCENARIO)
        })
        .map_err(|error| format!("load navigation scenario: {error}"))?;
    for _ in 0..100 {
        if !runtime.is_job_pending() {
            break;
        }
        runtime.execute_pending_job().map_err(|error| error.to_string())?;
    }
    let result = context
        .with(|ctx| ctx.eval::<String, _>("globalThis.result || 'unfinished'"))
        .map_err(|error| error.to_string())?;
    assert_eq!(result, "ok");
    Ok(())
}

const PREVIEW_SCENARIO: &str = r#"
const page = { historyIndex: -1, history: [], url: "", loading: false };
const controls = { "btn-back": {}, "btn-forward": {}, "browser-url": {} };
const iframe = {
    src: "about:blank",
    onload: null,
    onerror: null,
    contentDocument: { title: "Reports" },
    attrs: {},
    removeAttribute(name) { delete this.attrs[name]; },
    getAttribute(name) { return this.attrs[name] || null; },
    setAttribute(name, value) { this.attrs[name] = value; },
    contentWindow: { location: { href: "about:blank", origin: window.location.origin } }
};
const host = {
    querySelector(selector) { return selector === "iframe.browser-canvas" ? iframe : null; }
};
const root = {
    querySelector(selector) {
        if (selector.indexOf(".browser-page") === 0) return host;
        return {};
    }
};
function setTimeout(cb) { return cb; }
function clearTimeout() {}
class URL {
    constructor(input) {
        var text = String(input);
        if (/^https?:\/\//.test(text)) {
            var schemeEnd = text.indexOf("://") + 3;
            var slash = text.indexOf("/", schemeEnd);
            if (slash === -1) {
                this.origin = text;
                this.pathname = "/";
                this.href = text + "/";
            } else {
                this.origin = text.slice(0, slash);
                this.pathname = text.slice(slash).split("?")[0];
                this.href = text;
            }
        } else {
            this.origin = "https://workspace.example";
            this.href = this.origin + (text.charAt(0) === "/" ? text : "/" + text);
            this.pathname = this.href.slice(this.origin.length).split("?")[0];
        }
    }
}
const errors = [];
const nav = window.GBBrowserNav.create({
    root: root,
    state: { pages: [page], activePage: 0 },
    q: id => controls[id],
    t: (key, fallback) => fallback,
    updateTabs() {},
    core: {
        ensureIframe: () => iframe,
        clearNotice() {},
        setPageLoading(target, loading) { target.loading = loading; },
        setPageStatus() {},
        setPageInfo() {},
        setSecurityInfo() {},
        defaultContext() {},
        titleFromUrl: url => url,
        isUrl: () => true,
        showEmbedFailure: (element, kind) => errors.push(kind),
    }
});
function check(condition, message) { if (!condition) throw Error(message); }
async function run() {
    var preview = "/api/vibe/projects/111/vm-preview?port=31100&path=%2Freports%2Fview.html";
    await nav.navigateTo(preview);
    check(iframe.src === "https://workspace.example" + preview, "preview opens same-origin iframe");
    check(page.history.length === 1 && page.history[0] === preview, "preview visit recorded");
    if (iframe.onload) iframe.onload();
    check(!page.loading, "initial preview load clears loading");

    var nested = "https://workspace.example/api/vibe/projects/111/vm-preview?port=31100&path=%2Freports%2Fnext.html%3Fpage%3D2";
    iframe.contentWindow.location.href = nested;
    nav.reload();
    check(iframe.src === nested, "refresh reloads the current nested preview URL");
    if (iframe.onload) iframe.onload();
    check(!page.loading, "refreshed preview load clears loading");
    check(errors.length === 0, "no failure notice: " + errors.join(","));
}
run().then(() => { globalThis.result = "ok"; }, error => { globalThis.result = String(error); });
"#;

#[test]
fn preview_navigation_and_refresh_keep_the_nested_proxy_route() -> Result<(), String> {
    let runtime = Runtime::new().map_err(|error| error.to_string())?;
    let context = Context::full(&runtime).map_err(|error| error.to_string())?;
    let setup = "var window = { location: { origin: 'https://workspace.example' } };";
    context
        .with(|ctx| {
            ctx.eval::<(), _>(setup)?;
            ctx.eval::<(), _>(NAV)?;
            ctx.eval::<(), _>(PREVIEW_SCENARIO)
        })
        .map_err(|error| format!("load preview navigation scenario: {error}"))?;
    for _ in 0..100 {
        if !runtime.is_job_pending() {
            break;
        }
        runtime.execute_pending_job().map_err(|error| error.to_string())?;
    }
    let result = context
        .with(|ctx| ctx.eval::<String, _>("globalThis.result || 'unfinished'"))
        .map_err(|error| error.to_string())?;
    assert_eq!(result, "ok");
    Ok(())
}
