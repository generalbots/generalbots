"use strict";

/* Player window ownership: global listeners, the DOM observer and pending
   reads belong to one captured owner. Disposal is idempotent and never
   matches another Player by its shared DOM id. */

function plOwnerInstanceKey(node) {
    if (!window.GBAppLifecycle) return "";
    let id = typeof window.GBAppLifecycle.instanceId === "function" ? window.GBAppLifecycle.instanceId(node) : "";
    if (!id && typeof window.GBAppLifecycle.hostInstance === "function") id = window.GBAppLifecycle.hostInstance();
    return id ? String(id) : "";
}

function plRootLive(owner) {
    if (!owner || !owner.root) return false;
    const node = owner.root;
    if (typeof node.isConnected === "boolean") return node.isConnected;
    if (typeof document.contains === "function") return document.contains(node);
    return document.documentElement ? document.documentElement.contains(node) : true;
}

function plOwnerCanRender(owner) {
    return plOwnerIsActive(owner) && plRootLive(owner);
}

function plOwnerWindowFocused(owner) {
    if (!owner || !owner.root) return false;
    const node = owner.root;
    if (typeof node.closest !== "function") return true;
    const host = node.closest(".window-element, .window-element-glass, .window");
    if (!host) return true;
    if (host.hidden || (host.style && host.style.display === "none")) return false;
    const focused = document.querySelector(".window-focused");
    if (!focused) return true;
    return focused === host || (typeof focused.contains === "function" && focused.contains(host));
}

function plBindOwnerEvent(owner, target, type, handler, options) {
    if (!owner || !target || typeof target.addEventListener !== "function") return;
    target.addEventListener(type, handler, options);
    owner.cleanups.push(function () {
        try { target.removeEventListener(type, handler, options); } catch (e) { /* detached */ }
    });
}

function plEventInOwner(owner, target) {
    if (!owner || !plRootLive(owner)) return false;
    const root = owner.root;
    const contains = typeof root.contains === "function"
        ? function (node) { return root.contains(node); }
        : function () { return false; };
    const body = document.body;
    const documentElement = document.documentElement;
    const explicitTarget = target && target !== document && target !== body && target !== documentElement;
    if (explicitTarget && !contains(target)) return false;
    const active = document.activeElement;
    const explicitActive = active && active !== body && active !== documentElement;
    if (explicitActive && !contains(active)) return false;
    if (explicitTarget || explicitActive) return true;
    return plOwnerWindowFocused(owner);
}

function plDisposeOwner(owner) {
    if (!owner || !owner.active) return;
    owner.active = false;
    owner.cleanups.splice(0).forEach(function (fn) {
        try { fn(); } catch (e) {
            window.gbLogError ? window.gbLogError(e, "player-dispose") : console.error("player-dispose", e);
        }
    });
    if (owner.controller) {
        try { owner.controller.abort(); } catch (e) { /* already aborted */ }
    }
    if (PL.owner === owner) {
        if (typeof plStopPlayback === "function") plStopPlayback();
        PL.owner = null;
        PL.ownerRoot = null;
        PL.loadingLibrary = false;
        PL.libraryRequest += 1;
        PL.recentRequest += 1;
        PL.media = [];
        PL.queue = [];
        PL.current = null;
    }
}

function plClaimOwner(app) {
    const previous = PL.owner;
    if (previous && previous.active) plDisposeOwner(previous);
    const owner = {
        root: app || document.body,
        app: app || null,
        active: true,
        cleanups: [],
        controller: typeof AbortController === "function" ? new AbortController() : null,
        observer: null,
    };
    PL.owner = owner;
    PL.ownerRoot = owner.root;
    PL.loadingLibrary = false;
    PL.libraryRequest += 1;
    return owner;
}

function plBindKeyboard(owner) {
    if (!owner || !owner.root) return;
    plBindOwnerEvent(owner, owner.root, "keydown", function (event) {
        if (!plOwnerIsActive(owner) || !plEventInOwner(owner, event.target)) return;
        const target = event.target;
        if (target && typeof target.closest === "function" && target.closest("input, textarea, select, [contenteditable]")) return;
        if (event.key === "Escape") {
            const app = document.getElementById("player-app");
            if (app && (app.classList.contains("library-open") || app.classList.contains("queue-open"))) {
                event.preventDefault();
                event.stopPropagation();
                plCloseDrawers();
            }
            return;
        }
        if (target && typeof target.closest === "function" &&
            target.closest("button, a[href], [role='button'], [role='tab'], [role='slider'], [role='checkbox'], [role='menuitem'], [role='switch']")) return;
        if (!PL.player) return;
        switch (event.key) {
            case " ":
                event.preventDefault();
                plTogglePlayPause();
                break;
            case "ArrowLeft":
                plSeekBy(-10);
                break;
            case "ArrowRight":
                plSeekBy(10);
                break;
            case "ArrowUp":
                event.preventDefault();
                plSetVolume(Math.min(100, (PL.player.volume || 0) * 100 + 10));
                break;
            case "ArrowDown":
                event.preventDefault();
                plSetVolume(Math.max(0, (PL.player.volume || 0) * 100 - 10));
                break;
            case "f":
                plToggleFullscreen();
                break;
            case "m":
                plToggleMute();
                break;
            case "n":
                plQueueStep(1, false);
                break;
            case "p":
                plQueueStep(-1, false);
                break;
            default:
                break;
        }
    });
    plBindOwnerEvent(owner, document, "keydown", function (event) {
        if (!plOwnerIsActive(owner) || event.key !== "Escape") return;
        if (!plEventInOwner(owner, event.target)) return;
        const app = document.getElementById("player-app");
        if (app && (app.classList.contains("library-open") || app.classList.contains("queue-open"))) {
            event.preventDefault();
            event.stopPropagation();
            plCloseDrawers();
        }
    });
}

function plBindLifecycle(owner) {
    function stopOwned() {
        if (PL.owner === owner) plStopPlayback();
    }
    plBindOwnerEvent(owner, window, "pagehide", stopOwned);
    plBindOwnerEvent(owner, window, "beforeunload", stopOwned);
    plBindOwnerEvent(owner, document, "visibilitychange", function () {
        if (!plOwnerIsActive(owner)) return;
        if (document.hidden && PL.player && !PL.player.paused) PL.player.pause();
    });
    plBindOwnerEvent(owner, window, "online", function () {
        if (!plOwnerCanRender(owner)) return;
        plAnnounce(plTr("player-back-online", "Back online."));
        plLoadLibrary(owner);
        plLoadRecent(owner);
    });
    plBindOwnerEvent(owner, window, "offline", function () {
        if (!plOwnerIsActive(owner)) return;
        plAnnounce(plTr("player-offline", "You are offline. Reconnect to browse your media."), "error");
    });
    if (typeof MutationObserver === "function" && owner.app && document.body) {
        owner.observer = new MutationObserver(function () {
            if (!owner.active) return;
            if (!plRootLive(owner) || document.getElementById("player-app") !== owner.app) {
                plDisposeOwner(owner);
            }
        });
        owner.observer.observe(document.body, { childList: true, subtree: true });
        owner.cleanups.push(function () {
            if (owner.observer) {
                owner.observer.disconnect();
                owner.observer = null;
            }
        });
    }
}

function plBindLifecycleDisposer(owner) {
    if (!window.GBAppLifecycle) return;
    const key = plOwnerInstanceKey(owner.app || owner.root);
    let unsubscribe = null;
    if (key && typeof window.GBAppLifecycle.onDispose === "function") {
        unsubscribe = window.GBAppLifecycle.onDispose(key, function () { plDisposeOwner(owner); });
    } else if (typeof window.GBAppLifecycle.onCleanup === "function") {
        window.GBAppLifecycle.onCleanup("player", function () { plDisposeOwner(owner); });
    }
    if (typeof unsubscribe === "function") owner.cleanups.push(unsubscribe);
}

async function plStartDeepLink(owner) {
    if (!plOwnerCanRender(owner)) return;
    let path = "";
    let scope = "";
    try {
        const params = new URLSearchParams(window.location.search);
        path = params.get("path") || "";
        scope = params.get("scope") || "";
        const hash = window.location.hash || "";
        const mark = hash.indexOf("?");
        if (hash && mark !== -1) {
            const hashParams = new URLSearchParams(hash.slice(mark + 1));
            path = path || hashParams.get("path") || "";
            scope = scope || hashParams.get("scope") || "";
        }
    } catch (e) {
        return;
    }
    if (!path || (scope && scope !== PL_SCOPE)) return;
    const wanted = path.replace(/^\/+/, "");
    const entry = PL.media.find((item) => item.path === wanted || item.path === path);
    if (!plOwnerCanRender(owner)) return;
    if (entry) {
        await plPlayEntry(entry, owner);
    } else {
        plAnnounce(
            plTr("player-deep-link-missing", "That file is not in your Drive library: {path}", { path: wanted }),
            "error",
        );
    }
}
