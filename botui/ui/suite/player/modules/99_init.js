"use strict";

/* Composition root: DOM wiring, drawers, keyboard/touch and lifecycle. Only
   this file runs on load. */

function plOn(id, event, handler) {
    const node = document.getElementById(id);
    if (node) node.addEventListener(event, handler);
}

function plIsWide() {
    return !window.matchMedia || window.matchMedia("(min-width: 1025px)").matches;
}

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

function plBindOwnerEvent(owner, target, type, handler, options) {
    if (!owner || !target || typeof target.addEventListener !== "function") return;
    target.addEventListener(type, handler, options);
    owner.cleanups.push(function () {
        try { target.removeEventListener(type, handler, options); } catch (e) { /* detached */ }
    });
}

function plEventInOwner(owner, target) {
    if (!owner || !plRootLive(owner)) return false;
    const active = document.activeElement;
    if (active && active !== document.body && active !== document.documentElement &&
        typeof owner.root.contains === "function" && !owner.root.contains(active)) return false;
    if (!target || target === document || target === document.body || target === document.documentElement) return true;
    return typeof owner.root.contains === "function" && owner.root.contains(target);
}

function plDisposeOwner(owner) {
    if (!owner || !owner.active) return;
    owner.active = false;
    owner.cleanups.splice(0).forEach(function (fn) {
        try { fn(); } catch (e) {
            window.gbLogError ? window.gbLogError(e, "player-dispose") : console.error("player-dispose", e);
        }
    });
    if (owner.controller) { try { owner.controller.abort(); } catch (e) { /* already aborted */ } }
    if (PL.owner === owner) {
        PL.owner = null;
        PL.ownerRoot = null;
        PL.loadingLibrary = false;
        PL.libraryRequest += 1;
        PL.media = [];
        PL.queue = [];
        PL.current = null;
        if (typeof plStopPlayback === "function") plStopPlayback();
    }
}

function plClaimOwner(app) {
    const previous = PL.owner;
    if (previous && previous.active) plDisposeOwner(previous);
    const owner = { root: app || document.body, app: app || null, active: true, cleanups: [],
        controller: typeof AbortController === "function" ? new AbortController() : null, observer: null };
    PL.owner = owner;
    PL.ownerRoot = owner.root;
    PL.loadingLibrary = false;
    PL.libraryRequest += 1;
    return owner;
}

function plCloseDrawers() {
    const app = document.getElementById("player-app");
    if (!app) return;
    app.classList.remove("library-open", "queue-open");
    const backdrop = document.getElementById("playerDrawerBackdrop");
    if (backdrop) backdrop.hidden = true;
    const library = document.getElementById("playerDrawerToggle");
    if (library) library.setAttribute("aria-expanded", "false");
    const queue = document.getElementById("btn-queue");
    if (queue) queue.setAttribute("aria-expanded", "false");
}

function plToggleLibrary(force) {
    const app = document.getElementById("player-app");
    if (!app) return;
    const open = typeof force === "boolean" ? force : !app.classList.contains("library-open");
    app.classList.toggle("library-open", open);
    if (open) {
        app.classList.remove("queue-open");
        const backdrop = document.getElementById("playerDrawerBackdrop");
        if (backdrop) backdrop.hidden = false;
        const search = document.getElementById("playerSearch");
        if (search) search.focus();
    } else {
        plCloseDrawers();
    }
    const button = document.getElementById("playerDrawerToggle");
    if (button) button.setAttribute("aria-expanded", open ? "true" : "false");
}

function plToggleQueue(force) {
    const app = document.getElementById("player-app");
    if (!app) return;
    const button = document.getElementById("btn-queue");
    if (plIsWide()) {
        const collapsed = force === true ? false : force === false ? true : !app.classList.contains("queue-collapsed");
        app.classList.toggle("queue-collapsed", collapsed);
        const panel = document.getElementById("playlist-panel");
        if (panel) panel.classList.toggle("collapsed", collapsed);
        if (button) button.setAttribute("aria-expanded", collapsed ? "false" : "true");
        return;
    }
    const open = typeof force === "boolean" ? force : !app.classList.contains("queue-open");
    app.classList.toggle("queue-open", open);
    if (open) {
        app.classList.remove("library-open");
        const backdrop = document.getElementById("playerDrawerBackdrop");
        if (backdrop) backdrop.hidden = false;
        const first = document.querySelector("#playlist-picker button, #playlist-items button");
        if (first) first.focus();
    } else {
        plCloseDrawers();
    }
    if (button) button.setAttribute("aria-expanded", open ? "true" : "false");
}

function plBindProgress() {
    const track = document.getElementById("progressTrack");
    if (!track) return;
    let dragging = false;
    const ratio = (event) => {
        const rect = track.getBoundingClientRect();
        if (!rect.width) return 0;
        return (event.clientX - rect.left) / rect.width;
    };
    track.addEventListener("pointerdown", (event) => {
        if (!PL.player || PL.seekable === false) return;
        dragging = true;
        plSeekToRatio(ratio(event));
        if (typeof track.setPointerCapture === "function") track.setPointerCapture(event.pointerId);
    });
    track.addEventListener("pointermove", (event) => {
        if (!dragging) return;
        plSeekToRatio(ratio(event));
    });
    track.addEventListener("pointerup", () => {
        dragging = false;
    });
    track.addEventListener("pointercancel", () => {
        dragging = false;
    });
    track.addEventListener("keydown", (event) => {
        if (!PL.player || PL.seekable === false) return;
        if (event.key === "ArrowRight") {
            event.preventDefault();
            plSeekBy(5);
        } else if (event.key === "ArrowLeft") {
            event.preventDefault();
            plSeekBy(-5);
        } else if (event.key === "Home") {
            event.preventDefault();
            plSeekToRatio(0);
        } else if (event.key === "End") {
            event.preventDefault();
            plSeekToRatio(1);
        }
    });
}

function plBindSeekPreview() {
    const track = document.getElementById("progressTrack");
    const preview = document.getElementById("seek-preview");
    if (!track || !preview) return;
    const ratioAt = (event) => {
        const rect = track.getBoundingClientRect();
        if (!rect.width) return 0;
        return Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width));
    };
    const show = (event) => {
        if (!PL.player || PL.seekable === false) return;
        if (!isFinite(PL.player.duration) || PL.player.duration <= 0) return;
        const ratio = ratioAt(event);
        preview.textContent = plFormatTime(ratio * PL.player.duration);
        preview.style.left = (ratio * 100) + "%";
        preview.hidden = false;
    };
    const hide = () => { preview.hidden = true; };
    track.addEventListener("pointermove", show);
    track.addEventListener("pointerdown", show);
    track.addEventListener("pointerleave", hide);
    track.addEventListener("blur", hide);
    track.addEventListener("keydown", (event) => {
        if (!PL.player || !isFinite(PL.player.duration) || PL.player.duration <= 0) return;
        if (event.key !== "ArrowLeft" && event.key !== "ArrowRight" && event.key !== "Home" && event.key !== "End") return;
        window.setTimeout(() => {
            const ratio = PL.player.duration ? PL.player.currentTime / PL.player.duration : 0;
            preview.textContent = plFormatTime(PL.player.currentTime);
            preview.style.left = (Math.min(1, Math.max(0, ratio)) * 100) + "%";
            preview.hidden = false;
        }, 0);
    });
}

function plAskAboutPlayback() {
    if (!window.GBEntityChat || typeof window.GBEntityChat.mount !== "function") return;
    const current = PL.current;
    const seconds = PL.player && isFinite(PL.player.currentTime) ? PL.player.currentTime : 0;
    const time = plFormatTime(seconds);
    const label = current
        ? plTr("player-help-context", "{name} at {time}", { name: current.name, time })
        : plTr("player-help-context-empty", "Playback at {time}", { time });
    window.GBEntityChat.mount({
        id: "player-playback",
        title: plTr("player-help-title", "Help with this point in playback"),
        entity: {
            type: "app",
            id: "player",
            name: current ? current.name : label
        },
        context: label,
        question: plTr("player-help-question", "Explain what is happening at this point."),
        recheck: () => {
            if (!current) {
                return { allowed: false, message: plTr("player-help-denied", "Choose media before asking about a playback point.") };
            }
            const available = (PL.media || []).some((item) => item.path === current.path);
            return available
                ? { allowed: true }
                : { allowed: false, message: plTr("player-help-denied", "This media is no longer in your library.") };
        }
    });
}

function plBindKeyboard(owner) {
    plBindOwnerEvent(owner, document, "keydown", function (event) {
        if (!plOwnerIsActive(owner) || !plEventInOwner(owner, event.target)) return;
        const target = event.target;
        if (target && typeof target.closest === "function" && target.closest("input, textarea, select, [contenteditable]")) return;
        if (event.key === "Escape") {
            plCloseDrawers();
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
}

function plBindActions() {
    plOn("btn-queue", "click", () => plToggleQueue());
    plOn("playlist-close", "click", () => {
        if (plIsWide()) plToggleQueue(false);
        else plCloseDrawers();
    });
    plOn("playerDrawerToggle", "click", () => plToggleLibrary());
    plOn("playerSidebarClose", "click", () => plToggleLibrary(false));
    plOn("playerDrawerBackdrop", "click", () => plCloseDrawers());
    plOn("btn-add-playlist", "click", () => plQueueAddCurrent());
    plOn("btn-add-current", "click", () => plQueueAddCurrent());
    plOn("btn-create-playlist", "click", () => plCreatePlaylist());
    plOn("btn-download", "click", () => plDownloadCurrent());
    plOn("btn-share", "click", () => plShareCurrent());
    plOn("btn-fullscreen", "click", () => plToggleFullscreen());
    plOn("play-pause-btn", "click", () => plTogglePlayPause());
    plOn("btn-prev", "click", () => plQueueStep(-1, false));
    plOn("btn-next", "click", () => plQueueStep(1, false));
    plOn("btn-mute", "click", () => plToggleMute());
    plOn("btn-captions", "click", () => plToggleCaptions());
    plOn("captions-track-select", "change", (event) => plSelectCaption(Number(event.target.value)));
    plOn("btn-player-help", "click", () => plAskAboutPlayback());
    plOn("slide-prev", "click", () => plSeekBy(-10));
    plOn("slide-next", "click", () => plSeekBy(10));
    plOn("volume-slider", "input", (event) => plSetVolume(event.target.value));
    plOn("speed-select", "change", (event) => plSetSpeed(event.target.value));

    document.querySelectorAll(".filter-btn").forEach((button) => {
        button.addEventListener("click", () => plSetFilter(button.getAttribute("data-type")));
    });

    const search = document.getElementById("playerSearch");
    if (search) {
        search.addEventListener("input", () => plSetQuery(search.value));
        search.addEventListener("keydown", (event) => {
            if (event.key === "Escape") {
                search.value = "";
                plSetQuery("");
            }
        });
    }
    plOn("playerSearchClear", "click", () => {
        if (search) search.value = "";
        plSetQuery("");
        if (search) search.focus();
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
        if (!plOwnerIsActive(owner) || !plRootLive(owner)) return;
        plAnnounce(plTr("player-back-online", "Back online."));
        plLoadLibrary();
        plLoadRecent();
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

async function plStartDeepLink(owner) {
    if (!plOwnerIsActive(owner)) return;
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
    if (!plOwnerIsActive(owner)) return;
    if (entry) {
        await plPlayEntry(entry);
    } else {
        plAnnounce(
            plTr("player-deep-link-missing", "That file is not in your Drive library: {path}", { path: wanted }),
            "error",
        );
    }
}

async function plInit() {
    const app = document.getElementById("player-app");
    if (app) {
        document.documentElement.classList.add("player-ready");
    }
    if (window.GBAppLifecycle && typeof window.GBAppLifecycle.begin === "function") {
        window.GBAppLifecycle.begin("player");
    }
    const owner = plClaimOwner(app);
    plBindActions();
    plBindProgress();
    plBindSeekPreview();
    plBindKeyboard(owner);
    plBindLifecycle(owner);
    if (window.GBAppLifecycle) {
        const key = plOwnerInstanceKey(app || owner.root);
        if (key && typeof window.GBAppLifecycle.onDispose === "function") {
            window.GBAppLifecycle.onDispose(key, function () { plDisposeOwner(owner); });
        } else if (typeof window.GBAppLifecycle.onCleanup === "function") {
            window.GBAppLifecycle.onCleanup("player", function () { plDisposeOwner(owner); });
        }
    }
    if (plIsWide()) plToggleQueue(true);
    plSyncActions(false);
    plSyncControls();
    const type = document.getElementById("file-type");
    if (type) type.textContent = "--";
    await Promise.allSettled([plLoadLibrary(), plLoadRecent(), plLoadPlaylists()]);
    if (!plOwnerIsActive(owner)) return;
    await plStartDeepLink(owner);
}

if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", plInit);
} else {
    plInit();
}
