"use strict";
(function () {
    if (window.GBThemeState) return;

    const STORAGE_KEY = "gb-appearance";
    const SYNC_COOKIE = "gb-theme-pref";
    const VERSION = 1;
    const DEFAULT_ID = "default";
    const DEFAULT = { scheme: "light", accent: DEFAULT_ID, custom: null };
    const SCHEMES = new Set(["light", "dark", "system"]);
    const ACCENTS = new Set([
        "default", "mindfulness", "aurora", "mica", "sonoma", "nord", "carbon",
        "high-contrast", "paper", "light", "minimal-organico", "glass-premium",
        "dark-glass", "neon-futurista", "orange", "cyberpunk", "retrowave",
        "vapordream", "y2kglow", "3dbevel", "arcadeflash", "discofever", "grungeera",
        "jazzage", "mellowgold", "midcenturymod", "polaroidmemories", "saturdaycartoons",
        "seasidepostcard", "typewriter", "xeroxui", "xtreegold"
    ]);
    const sheets = new WeakMap();
    const watchedFrames = new WeakSet();
    let parentState;
    try {
        if (window.parent !== window) parentState = window.parent.GBThemeState;
    } catch (error) { /* Cross-origin parent. */ }
    const media = !parentState && window.matchMedia
        ? window.matchMedia("(prefers-color-scheme: dark)") : null;

    function syncCookieDomain() {
        const host = window.location.hostname || "";
        if (!host || host === "localhost" || /^[0-9.]+$/.test(host)) return "";
        if (host === "generalbots.org" || /(^|\.)generalbots\.org$/.test(host)) return "; Domain=.generalbots.org";
        return "";
    }

    function readSyncPreference() {
        try {
            const match = String(document.cookie || "").match(/(?:^|;\s*)gb-theme-pref=([^;]+)/);
            const value = match ? decodeURIComponent(match[1]) : "";
            return SCHEMES.has(value) ? value : null;
        } catch (error) {
            return null;
        }
    }

    function writeSyncPreference(scheme) {
        if (!SCHEMES.has(scheme)) return;
        try {
            const secure = window.location.protocol === "https:" ? "; Secure" : "";
            document.cookie = SYNC_COOKIE + "=" + encodeURIComponent(scheme) +
                "; Path=/; Max-Age=31536000; SameSite=Lax" + syncCookieDomain() + secure;
        } catch (error) { /* Cookie storage unavailable. */ }
    }

    function getBotId() {
        const path = window.location.pathname.split("/").filter(Boolean);
        const id = path[0] === "bot" ? path[1] : path[0];
        return !id || ["suite", "desktop", "desktop.html", "assistant", "login"].includes(id)
            ? "default" : id.toLowerCase();
    }

    function legacy(raw) {
        if (typeof raw !== "string") return null;
        let id = raw.trim().toLowerCase();
        if (id.startsWith("{")) {
            try { id = String(JSON.parse(raw).theme_base || "").toLowerCase(); }
            catch (error) { return null; }
        }
        if (id === "dark") return { scheme: "dark", accent: "carbon" };
        if (id === "system") return { scheme: "system", accent: DEFAULT_ID };
        if (ACCENTS.has(id)) return { scheme: "light", accent: id };
        return null;
    }

    function normalize(choice) {
        if (typeof choice === "string") choice = legacy(choice);
        const custom = typeof choice?.custom === "string" && /^#[0-9a-f]{6}$/i.test(choice.custom)
            ? choice.custom.toUpperCase() : null;
        const isCustom = choice?.accent === "custom" && custom !== null;
        return {
            scheme: SCHEMES.has(choice?.scheme) ? choice.scheme : DEFAULT.scheme,
            accent: isCustom || ACCENTS.has(choice?.accent) ? choice.accent : DEFAULT.accent,
            custom: isCustom ? custom : null
        };
    }

    function read() {
        const synced = readSyncPreference();
        try {
            const raw = localStorage.getItem(STORAGE_KEY);
            if (raw !== null) {
                const state = JSON.parse(raw);
                let current = state?.version === VERSION ? normalize(state) : DEFAULT;
                if (synced && current.scheme !== synced) {
                    current = normalize({ ...current, scheme: synced });
                }
                return current;
            }
            const bot = getBotId();
            let migrated = legacy(localStorage.getItem("gb-theme"))
                || legacy(localStorage.getItem("gb-theme-" + bot))
                || legacy(localStorage.getItem("gb-theme-data-" + bot));
            const custom = localStorage.getItem("gb-accent");
            if ((!migrated || migrated.accent === DEFAULT_ID) && /^#[0-9a-f]{6}$/i.test(custom)) {
                migrated = normalize({ ...(migrated || DEFAULT), accent: "custom", custom });
            }
            if (synced) {
                migrated = normalize({ ...(migrated || DEFAULT), scheme: synced });
            }
            if (migrated) {
                try { write(migrated); } catch (error) { /* Still use the legacy choice. */ }
                return migrated;
            }
        } catch (error) { /* Storage unavailable or invalid. */ }
        return synced ? normalize({ ...DEFAULT, scheme: synced }) : DEFAULT;
    }

    function sameChoice(a, b) {
        return a.scheme === b.scheme && a.accent === b.accent &&
            (a.custom || null) === (b.custom || null);
    }

    function write(choice) {
        const value = JSON.stringify({ version: VERSION, ...choice });
        localStorage.setItem(STORAGE_KEY, value);
        if (localStorage.getItem(STORAGE_KEY) !== value) throw new Error("Appearance write refused");
        writeSyncPreference(choice.scheme);
    }

    function resolve(choice, osDark = !!media?.matches) {
        const { scheme, accent, custom } = normalize(choice);
        return { scheme, accent, custom, themeId: accent, resolvedScheme: scheme === "system"
            ? (osDark ? "dark" : "light") : scheme };
    }

    function hasSheet(accent) {
        return accent !== DEFAULT_ID && ACCENTS.has(accent);
    }

    function href(accent) {
        return "/suite/public/themes/" + accent + ".css?v=" + (accent === DEFAULT_ID ? "4" : "3");
    }

    function applyAttributes(doc, state) {
        const root = doc.documentElement;
        root.setAttribute("data-theme", state.accent);
        root.setAttribute("data-color-scheme", state.resolvedScheme);
        root.style.colorScheme = state.resolvedScheme;
        window.GBIdentity?.applyChoice(root, state.custom, state.resolvedScheme);
    }

    function stylesheet(doc, path, id) {
        const link = doc.createElement("link");
        link.rel = "stylesheet";
        link.id = id;
        link.href = path;
        return link;
    }

    function paint(doc, state, done) {
        const pending = sheets.get(doc);
        if (pending) {
            pending.link.remove();
            sheets.delete(doc);
            pending.done(null);
        }
        const old = doc.getElementById("theme-css");
        if (!hasSheet(state.accent) || old?.dataset.gbThemeId === state.accent) {
            if (!hasSheet(state.accent)) old?.remove();
            applyAttributes(doc, state);
            done(true);
            return;
        }
        const link = stylesheet(doc, href(state.accent), "");
        link.dataset.gbThemeId = state.accent;
        link.media = "not all";
        sheets.set(doc, { link, done });
        link.onload = () => {
            if (sheets.get(doc)?.link !== link) return;
            sheets.delete(doc);
            old?.remove();
            link.media = "all";
            link.id = "theme-css";
            applyAttributes(doc, doc === document && !parentState ? resolve(draft || saved) : state);
            done(true);
        };
        link.onerror = () => {
            if (sheets.get(doc)?.link !== link) return;
            sheets.delete(doc);
            link.remove();
            done(false);
        };
        doc.head.appendChild(link);
    }

    function syncFrame(frame) {
        const doc = frame.contentDocument;
        if (!doc?.head || !doc.defaultView || doc.location?.href === "about:blank" || doc.defaultView.GBThemeState) return;
        watchFrames(doc);
        if (!doc.querySelector('link[href^="/suite/css/identity-tokens.css"]')) {
            doc.head.prepend(stylesheet(doc, "/suite/css/identity-tokens.css", "gb-frame-tokens"));
        }
        if (!doc.querySelector('link[href^="/suite/public/themes/default.css"]')) {
            doc.head.appendChild(stylesheet(doc, href(DEFAULT_ID), "gb-frame-default"));
        }
        paint(doc, active, (ok) => {
            if (ok) doc.querySelectorAll("iframe").forEach(syncFrame);
        });
    }

    function watchFrames(doc) {
        if (watchedFrames.has(doc)) return;
        watchedFrames.add(doc);
        doc.addEventListener("load", (event) => {
            if (event.target.tagName === "IFRAME") syncFrame(event.target);
        }, true);
    }

    let saved = parentState ? parentState.saved() : read();
    let draft = null;
    let active = parentState ? parentState.state() : resolve(saved);
    let booted = false;
    let revision = 0;

    // One canonical completion event. Consumers subscribe to it or through
    // ThemeManager.subscribe; the removed "gb-theme-changed" alias double
    // announced every switch to assistive technology.
    function announce(detail) {
        window.dispatchEvent(new CustomEvent("gb:themechange", { detail }));
    }

    function update(next = resolve(draft || saved), source = "appearance") {
        return new Promise((complete) => {
            paint(document, next, (ok) => {
                if (ok) {
                    const resolved = parentState ? next : resolve(draft || saved);
                    const changed = !sameChoice(active, resolved) || active.resolvedScheme !== resolved.resolvedScheme;
                    active = resolved;
                    if (changed) {
                        const detail = { ...active, source };
                        announce(detail);
                        document.querySelectorAll("iframe").forEach(syncFrame);
                    }
                }
                complete(ok);
            });
        });
    }

    // Both shells call this while parsing <head>. A parser-inserted stylesheet
    // blocks first paint. The href and attribute come from the fixed accent list.
    function boot() {
        if (booted) return;
        booted = true;
        applyAttributes(document, active);
        if (hasSheet(active.accent)) {
            document.write('<link rel="stylesheet" id="theme-css" data-gb-theme-id="' +
                active.accent + '" href="' + href(active.accent) + '">');
        }
        watchFrames(document);
        if (parentState) {
            window.parent.addEventListener("gb:themechange", () => {
                saved = parentState.saved();
                update(parentState.state(), "parent");
            });
        } else {
            const onSystemChange = () => {
                if ((draft || saved).scheme === "system" && !sheets.has(document)) update(undefined, "system");
            };
            if (media?.addEventListener) media.addEventListener("change", onSystemChange);
            else media?.addListener(onSystemChange);
            window.addEventListener("storage", (event) => {
                if (event.storageArea !== localStorage || (event.key !== STORAGE_KEY && event.key !== null)) return;
                saved = read();
                if (draft && sameChoice(draft, saved) && sameChoice(active, saved)) draft = null;
                if (!draft) update(undefined, "storage");
                else window.dispatchEvent(new CustomEvent("gb:appearance-saved"));
            });
        }
        document.addEventListener("DOMContentLoaded", () => {
            document.querySelectorAll("iframe").forEach(syncFrame);
        });
    }

    function preview(choice) {
        if (parentState) return parentState.preview(choice);
        const previous = draft && { scheme: active.scheme, accent: active.accent, custom: active.custom };
        const next = normalize(choice);
        revision++;
        draft = next;
        return update().then((ok) => {
            if (draft !== next) return ok;
            if (ok === false) draft = previous;
            else if (ok && sameChoice(draft, saved)) draft = null;
            return ok;
        });
    }

    function commit() {
        if (parentState) return parentState.commit();
        if (!sameChoice(active, draft || saved)) return false;
        const choice = draft || saved;
        write(choice);
        saved = choice;
        draft = null;
        window.dispatchEvent(new CustomEvent("gb:appearance-saved"));
        return true;
    }

    async function set(choice) {
        if (parentState) return parentState.set(choice);
        const pending = preview(choice);
        const requested = revision;
        const ready = await pending;
        if (requested !== revision || ready === null) return null;
        if (!ready) return false;
        try { return commit(); }
        catch (error) {
            await cancel();
            return false;
        }
    }

    function cancel() {
        if (parentState) return parentState.cancel();
        const requested = ++revision;
        const previous = draft;
        draft = null;
        return update().then((ok) => {
            if (ok === false && requested === revision) draft = previous;
            return ok;
        });
    }

    const api = {
        boot, resolve, set, preview, commit, cancel,
        reset: () => set(DEFAULT),
        defaults: () => ({ ...DEFAULT }),
        botId: getBotId,
        get: () => ({ ...(parentState ? parentState.get() : draft || saved) }),
        saved: () => ({ ...saved }),
        state: () => ({ ...active }),
        current: () => active.accent,
        currentScheme: () => active.resolvedScheme
    };
    window.GBThemeState = window.GBTheme = api;
    // Login consumes only the resolved scheme and manages its brand accent.
    if (!document.currentScript?.hasAttribute("data-suite-appearance")) {
        const refreshLogin = () => {
            active = resolve(saved);
            document.documentElement.setAttribute("data-color-scheme", active.resolvedScheme);
            window.GBIdentity?.reapply();
        };
        refreshLogin();
        if (media?.addEventListener) media.addEventListener("change", refreshLogin);
        else media?.addListener(refreshLogin);
    }
})();
