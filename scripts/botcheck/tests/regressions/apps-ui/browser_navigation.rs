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
