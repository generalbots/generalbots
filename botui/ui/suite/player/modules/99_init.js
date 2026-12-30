"use strict";

/* Composition root: DOM wiring, drawers, keyboard/touch and lifecycle. Only
   this file runs on load. */

let plDrawerTrigger = null;

function plOn(id, event, handler) {
    const node = document.getElementById(id);
    if (node) node.addEventListener(event, handler);
}

function plPaneWidth() {
    const app = document.getElementById("player-app");
    if (app && app.clientWidth) return app.clientWidth;
    const host = app && app.closest ? app.closest(".window-element, .window-element-glass, .window") : null;
    if (host && host.clientWidth) return host.clientWidth;
    return window.innerWidth || 0;
}

function plIsWide() {
    return plPaneWidth() >= 1025;
}

function plSyncPaneLayout() {
    const app = document.getElementById("player-app");
    if (!app) return;
    const width = plPaneWidth();
    const wasNarrow = app.classList.contains("player-pane-le1024");
    app.classList.toggle("player-pane-le1180", width <= 1180);
    app.classList.toggle("player-pane-le1024", width <= 1024);
    app.classList.toggle("player-pane-le768", width <= 768);
    app.classList.toggle("player-pane-le420", width <= 420);
    const narrow = width <= 1024;
    if (!narrow) {
        if (wasNarrow) plCloseDrawers();
        const button = document.getElementById("btn-queue");
        if (button) button.setAttribute("aria-expanded", app.classList.contains("queue-collapsed") ? "false" : "true");
        return;
    }
    const library = document.getElementById("playerDrawerToggle");
    if (library) library.setAttribute("aria-expanded", app.classList.contains("library-open") ? "true" : "false");
    const queue = document.getElementById("btn-queue");
    if (queue) queue.setAttribute("aria-expanded", app.classList.contains("queue-open") ? "true" : "false");
}

function plBindPaneLayout(owner) {
    plSyncPaneLayout();
    if (typeof window.ResizeObserver === "function") {
        const observer = new window.ResizeObserver(function () {
            if (!owner || !owner.active) return;
            plSyncPaneLayout();
        });
        const app = document.getElementById("player-app");
        if (app) observer.observe(app);
        owner.cleanups.push(function () { observer.disconnect(); });
    }
    plBindOwnerEvent(owner, window, "resize", function () {
        if (!owner || !owner.active) return;
        plSyncPaneLayout();
    });
}

function plSetDrawerVisibility(node, open) {
    if (!node || !node.style) return;
    // Drop visibility from the transition only while opening so focus can
    // enter the drawer in the same click frame; closing keeps the CSS slide.
    node.style.transitionProperty = open ? "transform" : "";
    node.style.visibility = open ? "visible" : "";
}

function plCloseDrawers(app) {
    app = app || document.getElementById("player-app");
    if (!app) return;
    const active = document.activeElement;
    const find = function (id) { return app.querySelector("#" + id); };
    const sidebar = find("playerSidebar");
    const panel = find("playlist-panel");
    const backdrop = find("playerDrawerBackdrop");
    plSetDrawerVisibility(sidebar, false);
    plSetDrawerVisibility(panel, false);
    const focusWasInDrawer = !!(active && (
        (sidebar && sidebar.contains(active)) ||
        (panel && panel.contains(active))
    ));
    const focusWasLost = !active || !app.contains(active);
    app.classList.remove("library-open", "queue-open");
    if (backdrop) backdrop.hidden = true;
    const library = find("playerDrawerToggle");
    if (library) library.setAttribute("aria-expanded", "false");
    const queue = find("btn-queue");
    if (queue) queue.setAttribute("aria-expanded", "false");
    const restore = plDrawerTrigger && app.contains(plDrawerTrigger) ? plDrawerTrigger : null;
    if (restore) plDrawerTrigger = null;
    if (restore && document.contains(restore) && typeof restore.focus === "function" &&
        (focusWasInDrawer || focusWasLost)) {
        const queueButton = find("btn-queue");
        const target = restore.getClientRects().length > 0
            ? restore
            : (queueButton && queueButton.getClientRects().length > 0 ? queueButton : null);
        if (target) target.focus();
    }
}
function plToggleLibrary(force) {
    const app = document.getElementById("player-app");
    if (!app) return;
    const open = typeof force === "boolean" ? force : !app.classList.contains("library-open");
    plSetDrawerVisibility(document.getElementById("playerSidebar"), open);
    app.classList.toggle("library-open", open);
    if (open) {
        plDrawerTrigger = document.getElementById("playerDrawerToggle");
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
    const panel = document.getElementById("playlist-panel");
    if (plIsWide()) {
        const collapsed = force === true ? false : force === false ? true : !app.classList.contains("queue-collapsed");
        plSetDrawerVisibility(panel, false);
        app.classList.toggle("queue-collapsed", collapsed);
        if (panel) panel.classList.toggle("collapsed", collapsed);
        if (button) button.setAttribute("aria-expanded", collapsed ? "false" : "true");
        return;
    }
    const open = typeof force === "boolean" ? force : !app.classList.contains("queue-open");
    plSetDrawerVisibility(panel, open);
    app.classList.toggle("queue-open", open);
    if (open) {
        plDrawerTrigger = button || document.getElementById("btn-queue");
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

async function plWarmPlayerBackend() {
    try {
        await plJson("/api/player/formats", { method: "GET" });
    } catch (error) {
        void error;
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
    plBindLifecycleDisposer(owner);
    plBindPaneLayout(owner);
    if (plIsWide()) plToggleQueue(true);
    plSyncActions(false);
    plSyncControls();
    const type = document.getElementById("file-type");
    if (type) type.textContent = "--";
    await plWarmPlayerBackend();
    if (!plOwnerCanRender(owner)) return;
    await Promise.allSettled([plLoadLibrary(owner), plLoadRecent(owner), plLoadPlaylists(owner)]);
    if (!plOwnerCanRender(owner)) return;
    await plStartDeepLink(owner);
}

if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", plInit);
} else {
    plInit();
}
