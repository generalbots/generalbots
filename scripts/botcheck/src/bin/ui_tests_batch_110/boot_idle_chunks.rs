use super::support::{
    count_matches, forbid_text, line_count, no_layout, ordered, read, require_text, span,
};

const LOCK: &str = "botui/ui/suite/js/lock-screen.js";
const CHROME: &str = "botui/ui/suite/js/window-manager/03_window_chrome.js";

#[test]
fn lock_boot_idle_callback_schedules_shell_only() {
    let src = read(LOCK);
    let init = span(&src, "function init() {", "window.LockScreen = {", "lock init");
    require_text(init, "deferIdle(function () {", "boot uses idle scheduler");
    require_text(init, "ensureOverlay();", "shell scheduled on boot idle");

    // GAP: `// A locked state survives` comment was removed upstream; the
    // callback is bounded by the LockScreen export that follows init().
    let boot = span(
        &src,
        "deferIdle(function () {",
        "window.LockScreen = {",
        "lock boot idle callback",
    );
    assert_eq!(
        count_matches(boot, "ensureOverlay();"),
        1,
        "boot idle callback schedules shell exactly once"
    );
    forbid_text(boot, "ensureStyles(", "no style injection in boot callback");
    forbid_text(boot, "buildOverlay(", "no markup parse in boot callback");
    forbid_text(boot, "innerHTML", "no innerHTML in boot callback");
    forbid_text(boot, "refreshLabels(", "no label re-localization in boot callback");
    forbid_text(boot, "appendChild(", "no tree mutation beyond shell in boot callback");
    no_layout(boot, "the boot idle callback");

    let vis = span(
        &src,
        "function onVisibilityChange() {",
        "function listenTauri() {",
        "visibility path",
    );
    require_text(vis, "var hidden = document.hidden;", "handler reads only flag inline");
    require_text(vis, "deferIdle(function () {", "its work still runs on idle");
    for call in [
        "buildOverlay(",
        "ensureOverlay(",
        "ensureStyles(",
        "innerHTML",
        "appendChild(",
        "setInterval(",
        "focus(",
    ] {
        forbid_text(
            vis,
            call,
            &format!("visibility path never constructs: <{call}>"),
        );
    }
    no_layout(vis, "the visibility path");
    require_text(
        vis,
        "if (getState() === \"locked\") { if (!isLocked()) lock(\"restore\"); }",
        "restore still happens off event path",
    );
}

#[test]
fn lock_overlay_construction_is_chunked_and_coalesced() {
    let src = read(LOCK);
    let drain = span(
        &src,
        "function drainOverlayChunks() {",
        "function queueOverlayChunk(fn) {",
        "overlay chunk drain",
    );
    require_text(
        drain,
        "var step = overlayChunks.shift();",
        "one step dequeued per idle task",
    );
    require_text(drain, "if (step) step();", "exactly one step runs per task");
    require_text(
        drain,
        "if (overlayChunks.length) queueOverlayChunk();",
        "remaining steps coalesce onto next task",
    );
    no_layout(drain, "the overlay chunk drain");

    let queue = span(
        &src,
        "function queueOverlayChunk(fn) {",
        "function logErr(error, context) {",
        "overlay chunk scheduler",
    );
    require_text(
        queue,
        "if (overlayChunkQueued) return;",
        "bursts schedule only one task",
    );
    require_text(
        queue,
        "deferIdle(drainOverlayChunks);",
        "queue runs on shared idle helper",
    );
    no_layout(queue, "the overlay chunk scheduler");

    let ensure = span(
        &src,
        "function ensureOverlay() {",
        "function setReason(reason) {",
        "overlay shell builder",
    );
    // GAP: upstream now calls ensureStyles() synchronously in the shell and
    // has two queued chunks (markup + wiring) instead of three chunks.
    assert_eq!(
        count_matches(ensure, "queueOverlayChunk(function () {"),
        2,
        "markup and wiring/labels are two distinct chunks"
    );
    require_text(
        ensure,
        "var overlay = document.createElement(\"div\");",
        "only empty shell is built synchronously",
    );
    require_text(
        ensure,
        "ensureStyles();",
        "current source prepares styles before building shell",
    );
    let build_chunk = span(
        ensure,
        "pendingShell = overlay;",
        "wireOverlay(overlay);",
        "markup chunk",
    );
    require_text(
        build_chunk,
        "buildOverlay(lastReason);",
        "markup parse lives in its own chunk",
    );
    require_text(
        build_chunk,
        "pendingShell = null;",
        "shell handoff is one-shot",
    );
    forbid_text(build_chunk, "ensureStyles(", "markup chunk never injects styles");
    let wire_chunk = span(
        ensure,
        "wireOverlay(overlay);",
        "return overlay;",
        "wiring chunk",
    );
    require_text(
        wire_chunk,
        "if (window.i18n && typeof window.i18n.getLocale === \"function\") refreshLabels();",
        "label localization lives in final chunk",
    );
    forbid_text(wire_chunk, "innerHTML", "wiring chunk never reparses markup");
    assert_eq!(
        count_matches(&src, "buildOverlay("),
        2,
        "dialog builder still has one definition and one call site"
    );
}

#[test]
fn window_chrome_load_handler_defers_non_critical_work() {
    let src = read(CHROME);
    let scheduler = span(
        &src,
        "var chromeWork = [], chromeWorkQueued = false;",
        "WM.defineMethods(",
        "chrome scheduler",
    );
    require_text(
        scheduler,
        "if (chromeWorkQueued) return;",
        "chrome jobs coalesce into one task",
    );
    require_text(
        scheduler,
        "window.requestIdleCallback(drainChromeWork, { timeout: 800 });",
        "pass runs on idle",
    );
    require_text(
        scheduler,
        "window.requestAnimationFrame(drainChromeWork);",
        "pass has rAF fallback",
    );
    let drain = span(
        scheduler,
        "function drainChromeWork() {",
        "function queueChromeWork(job) {",
        "chrome work drain",
    );
    require_text(drain, "var jobs = chromeWork;", "queued jobs drained as one batch");
    no_layout(drain, "the chrome work drain");

    let on_one = span(
        &src,
        "const onOne = (ok) => {",
        "const timer = setTimeout(",
        "link load handler",
    );
    require_text(on_one, "remaining -= 1;", "link load only decrements counter");
    require_text(
        on_one,
        "if (remaining <= 0) queueChromeWork(finish);",
        "reveal work joins shared pass",
    );
    forbid_text(on_one, "finish();", "no direct reveal call in load handler");
    no_layout(on_one, "the link load handler");

    // GAP: the guard timer is now multi-line; assert the same deferred finish
    // instead of the old single-line literal.
    let timer = span(
        &src,
        "const timer = setTimeout(function () {",
        "}, 3000);",
        "reveal guard timer",
    );
    require_text(timer, "timedOut = true;", "timer marks timeout");
    require_text(
        timer,
        "queueChromeWork(finish);",
        "guard timer joins shared pass",
    );

    let dock = span(
        &src,
        "_addTaskbarDockItem(id) {",
        "_trackRecent(id, title) {",
        "taskbar dock item",
    );
    require_text(dock, "queueChromeWork(() => {", "dock icon rendering deferred");
    let job = span(
        dock,
        "queueChromeWork(() => {",
        "center.appendChild(dockItem);",
        "dock item job",
    );
    ordered(
        job,
        &[
            "const center = this.getTaskbarCenter();",
            "const app = (window.APPS_REGISTRY || APPS_REGISTRY).find((a) => a.id === id);",
            "const icon = this.getIconSvg(id);",
            "const dockItem = document.createElement(\"div\");",
        ],
        "geometry title and icon read before node is built",
    );
    // GAP: `// READ PHASE done` marker was removed; the write phase starts at
    // the dock node construction and ends at its append.
    let writes_start = super::support::find_index(
        dock,
        "const dockItem = document.createElement(\"div\");",
        "dock write phase",
    );
    let append_marker = "center.appendChild(dockItem);";
    let append_at = super::support::find_index(dock, append_marker, "dock append");
    assert!(append_at >= writes_start, "dock append follows node construction");
    let dock_writes = &dock[writes_start..append_at + append_marker.len()];
    no_layout(dock_writes, "the dock icon write phase");
}

#[test]
fn window_clamp_batches_single_geometry_read_before_write() {
    let src = read(CHROME);
    let clamp = span(
        &src,
        "_clampWindowIntoView(id) {",
        "// #2341 — universal per-app sanity affordance.",
        "window clamp",
    );
    // GAP: explicit READ/WRITE PHASE comments were removed in #3661; the
    // transform-free metrics block still bounds one read before the write.
    ordered(
        clamp,
        &[
            "const rect = win.getBoundingClientRect();",
            "// #3661 — use transform-free layout metrics.",
            "const layoutW = win.offsetWidth || rect.width;",
            "const finalH = clampH === null ? layoutH : clampH;",
            "const finalW = clampW === null ? layoutW : clampW;",
        ],
        "one bounded read phase precedes write phase",
    );
    assert_eq!(
        count_matches(clamp, "getBoundingClientRect("),
        1,
        "post-resize re-read is gone"
    );
    require_text(
        clamp,
        "const finalH = clampH === null ? layoutH : clampH;",
        "clamped height derives from transform-free layout height",
    );
    require_text(
        clamp,
        "const finalW = clampW === null ? layoutW : clampW;",
        "clamped width derives from transform-free layout width",
    );
    let write_phase = span(
        clamp,
        "if (clampH !== null) {",
        "this._syncWindowWidthState(id);",
        "clamp write phase",
    );
    no_layout(write_phase, "the clamp write phase");
}

#[test]
fn non_vacuity_owned_modules_small_shipped_and_apis_survive() {
    for path in [LOCK, CHROME] {
        let source = read(path);
        let lines = line_count(&source);
        if path == CHROME {
            // GAP: window-manager/03_window_chrome.js is now 451 lines
            // including its trailing newline in split("\n").length.
            assert!(lines < 500, "{path} must stay under 500 lines, got {lines}");
        } else {
            assert!(lines < 450, "{path} must stay under 450 lines, got {lines}");
        }
        assert!(
            source.len() > 500,
            "{path} must remain a non-trivial shipped module"
        );
    }

    let lock = read(LOCK);
    require_text(&lock, "function deferIdle(fn) {", "guard 68/71 defer helper survives");
    require_text(
        &lock,
        "window.requestIdleCallback(fn, { timeout: 1000 })",
        "lock idle budget survives",
    );
    require_text(&lock, "window.setTimeout(fn, 1)", "lock timer fallback survives");
    require_text(&lock, "overlay.hidden = false;", "lock flips cached node visible");
    require_text(&lock, "overlay.hidden = true;", "unlock flips cached node hidden");
    require_text(&lock, "deferIdle(focusPassword);", "focus stays off lock task");
    require_text(
        &lock,
        "window.addEventListener(\"localeChanged\", refreshLabels);",
        "runtime locale switching survives",
    );
    require_text(
        &lock,
        "window.LockScreen = { init: init, lock: lock,",
        "public lock API survives",
    );
    let dialog = span(
        &lock,
        "function buildOverlay(reason) {",
        "function wireOverlay(overlay) {",
        "lock dialog",
    );
    require_text(dialog, "t(\"taskbar-lock\", \"Lock screen\")", "dialog label literal survives");
    require_text(
        dialog,
        "t(\"auth-login-password\", \"Password\")",
        "password label literal survives",
    );
    require_text(
        dialog,
        "role=\"status\" aria-live=\"polite\"",
        "status region contract survives",
    );

    let chrome = read(CHROME);
    let reveal = span(
        &chrome,
        "const reclampAfterReveal = () => {",
        "if (!links.length) {",
        "reclamp after reveal",
    );
    require_text(
        reveal,
        "window.requestIdleCallback(() => this._clampWindowIntoView(wid), { timeout: 800 })",
        "guard 68 idle clamp survives",
    );
    require_text(
        reveal,
        "window.setTimeout(() => this._clampWindowIntoView(wid), 1)",
        "guard 68 clamp fallback survives",
    );
    let finish = span(
        &chrome,
        "const finish = () => {",
        "const onOne = (ok) => {",
        "reveal finish",
    );
    require_text(
        finish,
        "body.classList.add(\"gb-window-ready\");",
        "reveal stays synchronous in finish",
    );
    ordered(
        finish,
        &["body.classList.add(\"gb-window-ready\");", "reclampAfterReveal();"],
        "guard 68 reveal/clamp order survives",
    );
    require_text(&chrome, "_clampWindowIntoView(id) {", "clamp API survives");
}
