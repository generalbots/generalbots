use super::support::{
    count_matches, forbid_text, ordered, ordered_all, read, require_text, slice_from, span,
};

const THEME: &str = "botui/ui/suite/identity/theme.js";
const SIDEBAR: &str = "botui/ui/suite/js/sidebar_b_events.js";
const VIEWPORT: &str = "botui/ui/suite/js/mobile-viewport.js";
const WCHROME: &str = "botui/ui/suite/js/window-manager/03_window_chrome.js";
const AUTH: &str = "botui/ui/suite/desktop-inline/04_auth_fullscreen_a.js";
const LOCK: &str = "botui/ui/suite/js/lock-screen.js";
const CHAT_INIT: &str = "botui/ui/suite/chat/chat-init_b.js";
const SCROLL: &str = "botui/ui/suite/chat/messages/10_scroll.js";
const I18N: &str = "botui/ui/suite/js/i18n.js";

#[test]
fn scheme_only_change_reuses_sheet_and_skips_redundant_announcements() {
    let owner = read(THEME);
    let paint = span(&owner, "function paint(", "function syncFrame(", "paint");
    let reuse = span(
        paint,
        "if (!hasSheet(state.accent) || old?.dataset.gbThemeId === state.accent)",
        "const link = stylesheet(doc, href(state.accent), \"\");",
        "reuse path",
    );
    require_text(
        reuse,
        "applyAttributes(doc, state);",
        "reused sheet receives current scheme",
    );
    ordered(reuse, "done(true);", "return;", "reuse exits before link append");
    forbid_text(reuse, "appendChild(", "scheme changes do not reload stylesheet");
    forbid_text(paint, "getComputedStyle(", "resolver never snapshots CSS");
    forbid_text(paint, "getPropertyValue(", "resolver never copies tokens inline");

    let update = span(&owner, "function update(", "function boot(", "update");
    require_text(
        update,
        "!sameChoice(active, resolved) || active.resolvedScheme !== resolved.resolvedScheme",
        "owner detects preference and OS scheme changes",
    );
    let changed = span(update, "if (changed) {", "complete(ok);", "changed branch");
    require_text(
        &owner,
        "new CustomEvent(\"gb:themechange\"",
        "shared event ships in announce helper",
    );
    require_text(
        changed,
        "announce(detail);",
        "shared event gated by actual change",
    );
    ordered_all(
        changed,
        &[
            "const detail = { ...active, source };",
            "announce(detail);",
            "document.querySelectorAll(\"iframe\").forEach(syncFrame);",
        ],
        "announce and frame propagation after change",
    );

    let css = super::support::suite("public/themes/default.css");
    require_text(&css, "--background: var(--id-paper);", "background alias");
    require_text(&css, "--foreground: var(--id-ink);", "foreground alias");
}

#[test]
fn non_critical_paint_defers_to_idle_with_timer_fallback() {
    let sidebar = read(SIDEBAR);
    let sidebar_init = span(
        &sidebar,
        "function init() {",
        "if (document.readyState === \"loading\") {",
        "sidebar init",
    );
    require_text(&sidebar, "function deferIdle(fn) {", "sidebar defer helper");
    require_text(&sidebar, "window.requestIdleCallback(fn, { timeout: 800 })", "sidebar idle");
    require_text(&sidebar, "window.setTimeout(fn, 1)", "sidebar timer fallback");
    require_text(
        sidebar_init,
        "deferIdle(fns.renderApps || window.renderApps || function () {});",
        "rail renders on idle",
    );
    ordered(
        sidebar_init,
        "deferIdle(fns.renderApps",
        "loadHistory();",
        "idle scheduling precedes history",
    );
    forbid_text(sidebar_init, "\n    (fns.renderApps", "old synchronous rail render gone");

    let viewport = read(VIEWPORT);
    require_text(&viewport, "function queueKeyboard(root, open) {", "keyboard coalesced");
    require_text(&viewport, "window.requestIdleCallback(fn, { timeout: 800 })", "viewport idle");
    require_text(&viewport, "window.setTimeout(fn, 1)", "viewport timer fallback");
    require_text(&viewport, "vv.addEventListener(\"resize\", schedule)", "resize coalesced");
    require_text(&viewport, "vv.addEventListener(\"scroll\", schedule)", "scroll coalesced");
    forbid_text(&viewport, "vv.addEventListener(\"resize\", apply)", "no direct resize apply");
    let vschedule = span(&viewport, "function schedule() {", "function start() {", "viewport schedule");
    require_text(vschedule, "window.requestAnimationFrame", "one apply per frame");

    let auth = read(AUTH);
    require_text(
        &auth,
        "document.addEventListener(\"DOMContentLoaded\", async () => {",
        "auth boot listener ships",
    );
    let auth_idle = span(
        &auth,
        "var deferIdle = function (fn) {",
        "function initAuthUI() {",
        "auth idle deferral",
    );
    require_text(auth_idle, "var deferIdle = function (fn) {", "auth defer helper");
    require_text(auth_idle, "window.requestIdleCallback(fn, { timeout: 800 })", "auth idle");
    require_text(auth_idle, "window.setTimeout(fn, 1)", "auth timer fallback");
    let chrome = slice_from(auth_idle, "deferIdle(function () {", "auth idle chrome");
    require_text(chrome, "window.GBWidgets.init(", "widget pane moved to idle");
    require_text(auth_idle, "window.LockScreen.init();", "lock screen setup moved to idle");
    require_text(&auth, "window.wm = window.WindowManager;", "window manager binding synchronous");

    let wchrome = read(WCHROME);
    let reveal = span(
        &wchrome,
        "const reclampAfterReveal = () => {",
        "if (!links.length) {",
        "reclamp helper",
    );
    require_text(
        reveal,
        "window.requestIdleCallback(() => this._clampWindowIntoView(wid), { timeout: 800 })",
        "post-reveal clamp idle-deferred",
    );
    require_text(
        reveal,
        "window.setTimeout(() => this._clampWindowIntoView(wid), 1)",
        "clamp timer fallback",
    );
    let finish = span(&wchrome, "const finish = () => {", "const onOne = (ok) => {", "finish");
    require_text(finish, "body.classList.add(\"gb-window-ready\");", "reveal synchronous");
    ordered(
        finish,
        "body.classList.add(\"gb-window-ready\");",
        "reclampAfterReveal();",
        "reveal precedes deferred clamp",
    );

    let scroll = read(SCROLL);
    require_text(&scroll, "window.gbIdle = function (fn) {", "shared idle scheduler");
    let idle_fn = span(
        &scroll,
        "window.gbIdle = function (fn) {",
        "function scheduleScrollbarMarkers() {",
        "gbIdle",
    );
    require_text(idle_fn, "requestIdleCallback(fn, { timeout: 800 })", "chat idle");
    require_text(idle_fn, "setTimeout(fn, 1)", "chat timer fallback");
    let markers = span(
        &scroll,
        "function scheduleScrollbarMarkers() {",
        "function initScrollbarMarkers() {",
        "scrollbar markers",
    );
    require_text(
        markers,
        "gbIdle(function () { gbMarkersRefreshQueued = false; gbRefreshScrollbarMarkers(); });",
        "marker overlay runs on idle",
    );
    forbid_text(markers, "requestAnimationFrame", "old rAF marker rebuild gone");

    let chat = read(CHAT_INIT);
    require_text(
        &chat,
        "window.gbIdle(function(){ if (typeof renderChatEmptyState === \"function\") renderChatEmptyState(); });",
        "empty-state card paints on idle",
    );
    forbid_text(
        &chat,
        "if (typeof renderChatEmptyState === \"function\") renderChatEmptyState();\n})();",
        "old inline empty-state render gone",
    );
}

#[test]
fn lock_screen_builds_overlay_once_and_paths_only_flip_hidden() {
    let src = read(LOCK);
    require_text(
        &src,
        "document.addEventListener(\"visibilitychange\", onVisibilityChange);",
        "visibility handler registered",
    );
    require_text(&src, "function deferIdle(fn) {", "lock defer helper");
    require_text(&src, "window.requestIdleCallback(fn, { timeout: 1000 })", "restore idle");
    require_text(&src, "window.setTimeout(fn, 1)", "restore timer fallback");

    let vis = span(
        &src,
        "function onVisibilityChange() {",
        "function listenTauri() {",
        "visibility handler",
    );
    require_text(vis, "var hidden = document.hidden;", "cheap flag inline");
    let deferred = slice_from(vis, "deferIdle(", "deferred visibility work");
    for call in [
        "buildOverlay(",
        "wireOverlay(",
        "ensureStyles(",
        "appendChild(",
        "innerHTML",
        "setContentHidden(",
        "focusPassword(",
        "tick(",
        "setInterval(",
    ] {
        forbid_text(vis, call, "no overlay construction on visibility path");
    }
    require_text(
        deferred,
        "if (getState() === \"locked\") { if (!isLocked()) lock(\"restore\"); }",
        "restore happens off event path",
    );
    require_text(
        deferred,
        "else if (!isLocked()) resetIdle();",
        "resume re-arms idle",
    );
    forbid_text(deferred, "lock(\"resume\")", "resume never re-locks");

    assert_eq!(
        count_matches(&src, "buildOverlay("),
        2,
        "dialog constructed in exactly one place"
    );
    let ensure = span(
        &src,
        "function ensureOverlay() {",
        "function setReason(reason) {",
        "ensureOverlay",
    );
    require_text(
        ensure,
        "if (overlayEl && overlayEl.isConnected) return overlayEl;",
        "building once-only",
    );
    require_text(ensure, "overlay.hidden = true;", "cached node starts hidden");
    require_text(ensure, "wireOverlay(overlay);", "listeners attached once");
    let init_span = span(&src, "function init() {", "window.LockScreen = {", "lock init");
    require_text(init_span, "deferIdle(function () {", "construction scheduled on boot idle");
    require_text(init_span, "ensureOverlay();", "dialog exists before lock event");

    let set_locked = span(
        &src,
        "function setLocked(on, reason) {",
        "function unlock() {",
        "setLocked",
    );
    require_text(set_locked, "overlay.hidden = false;", "lock reveals cached node");
    require_text(set_locked, "overlay.hidden = true;", "unlock hides cached node");
    for call in ["buildOverlay(", "ensureStyles(", "innerHTML", "focusPassword();"] {
        forbid_text(set_locked, call, "no synchronous construction on lock");
    }
    require_text(set_locked, "deferIdle(focusPassword);", "focus moved off lock task");
    let unlock_span = span(&src, "function unlock() {", "function lock(reason) {", "unlock");
    forbid_text(unlock_span, ".remove(", "unlock keeps dialog in DOM");
    let tick_span = span(&src, "function tick() {", "function setStatus(", "lock tick");
    for read_call in [
        "getBoundingClientRect",
        "getComputedStyle",
        "offsetWidth",
        "offsetHeight",
        "scrollTop",
    ] {
        forbid_text(tick_span, read_call, "tick never reads layout");
    }
    forbid_text(&src, "visibility:hidden", "no body-wide visibility invalidation");
    require_text(
        &src,
        "window.addEventListener(\"localeChanged\", refreshLabels);",
        "cached labels follow locale switch",
    );
    let overlay = span(
        &src,
        "function buildOverlay(reason) {",
        "function wireOverlay(overlay) {",
        "overlay markup",
    );
    require_text(overlay, "t(\"taskbar-lock\", \"Lock screen\")", "lock label preserved");
    require_text(overlay, "t(\"auth-login-password\", \"Password\")", "password label preserved");
    require_text(overlay, "role=\"status\" aria-live=\"polite\"", "status contract preserved");
    require_text(&src, "function lock(reason) {", "explicit lock path still locks");
    require_text(
        &src,
        "window.LockScreen = { init: init, lock: lock,",
        "public lock API preserved",
    );
}

#[test]
fn i18n_skips_redundant_boot_announce_when_locale_unchanged() {
    let src = read(I18N);
    require_text(&src, "function sameRenderedLocale(locale, renderedLang) {", "locale helper");
    require_text(
        &src,
        "var renderedLang = document.documentElement.getAttribute(\"lang\");",
        "rendered language captured",
    );
    let announce = span(
        &src,
        "function announceLocale() {",
        "if (document.readyState === \"loading\") {",
        "announceLocale",
    );
    require_text(
        announce,
        "if (sameRenderedLocale(currentLocale, renderedLang)) return;",
        "unchanged locale skips re-render",
    );
    require_text(
        announce,
        "window.dispatchEvent(new CustomEvent(\"localeChanged\"",
        "real switches announce",
    );
    require_text(&src, "window.__gbI18nShared.translatePage();", "static DOM translation");
    require_text(&src, "setupBodyListeners();", "late-node observer setup");
    let set_locale = span(
        &src,
        "async function setLocale(locale) {",
        "function setupBodyListeners() {",
        "setLocale",
    );
    require_text(
        set_locale,
        "new CustomEvent(\"i18n:localeChanged\"",
        "runtime switches keep both events",
    );
    require_text(set_locale, "await loadTranslations(locale);", "runtime switches load catalogue");
}

#[test]
fn early_gbt_calls_do_not_warn_when_key_resolves_later() {
    let src = read(I18N);
    require_text(&src, "const earlyKeys = new Set();", "early misses queued");
    let flush = span(&src, "function reportMissing(key) {", "function t(key, params) {", "reportMissing");
    require_text(flush, "function resolveEarlyKeys() {", "re-resolution pass ships");
    require_text(flush, "earlyKeys.forEach((key) => {", "queued keys revisited");
    require_text(
        flush,
        "translations[key] === undefined && englishFallback[key] === undefined &&",
        "all catalogues consulted before warning",
    );
    require_text(
        flush,
        "MINIMAL_FALLBACK[key] === undefined) reportMissing(key);",
        "only absent keys warned",
    );
    require_text(flush, "earlyKeys.clear();", "queue drained once");
    require_text(flush, "console.warn(", "missing keys still warn");
    require_text(flush, "missingKeysReported.add(key);", "one warning per key");

    let t_span = span(&src, "function t(key, params) {", "window.__gbI18nShared = { t: t };", "t()");
    let miss_at = super::support::find_index(t_span, "text = key;", "t miss branch");
    let after_miss = match t_span.get(miss_at..) {
        Some(value) => value,
        None => "",
    };
    let params_at = super::support::find_index(after_miss, "if (params &&", "params branch");
    let miss = match after_miss.get(..params_at) {
        Some(value) => value,
        None => "",
    };
    require_text(miss, "if (!isInitialized) earlyKeys.add(key);", "early call queues");
    forbid_text(miss, "console.warn", "early branch emits no warning");
    require_text(after_miss, "else reportMissing(key);", "post-boot misses warn directly");

    let init_span = span(&src, "async function init() {", "async function getAvailableLocales() {", "init");
    ordered(
        init_span,
        "await loadTranslations(locale);",
        "resolveEarlyKeys();",
        "re-resolution after catalogue arrives",
    );
    ordered(
        init_span,
        "isInitialized = true;",
        "resolveEarlyKeys();",
        "queue drained with live catalogues",
    );
}

