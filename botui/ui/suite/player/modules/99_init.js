"use strict";

/* Composition root: DOM wiring, drawers, keyboard/touch and lifecycle. Only
   this file runs on load. */

function plOn(id, event, handler) {
    const node = document.getElementById(id);
    if (node) node.addEventListener(event, handler);
}

function plIsWide() {
    const width = document.getElementById("player-app")?.clientWidth;
    if (width > 0) return width >= 1025;
    return !window.matchMedia || window.matchMedia("(min-width: 1025px)").matches;
}

function plCloseDrawers() {
    PL.timeline?.close();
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
    PL.timeline?.close();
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
    PL.timeline?.close();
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

function plBindKeyboard() {
    document.addEventListener("keydown", (event) => {
        const target = event.target;
        if (PL.timeline?.isOpen() && event.key === "Escape") {
            event.preventDefault();
            PL.timeline.close(true);
            return;
        }
        if (target?.closest?.("#player-timeline, #btn-player-timeline")) return;
        if (target && typeof target.closest === "function" && target.closest("input, textarea, select, [contenteditable]")) return;
        if (event.key === "Escape") {
            plCloseDrawers();
            return;
        }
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
    PL.timeline?.bind();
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

function plBindLifecycle() {
    window.addEventListener("pagehide", plStopPlayback);
    window.addEventListener("beforeunload", plStopPlayback);
    document.addEventListener("visibilitychange", () => {
        if (document.hidden && PL.player && !PL.player.paused) PL.player.pause();
    });
    window.addEventListener("online", () => {
        plAnnounce(plTr("player-back-online", "Back online."));
        plLoadLibrary();
        plLoadRecent();
    });
    window.addEventListener("offline", () => {
        plAnnounce(plTr("player-offline", "You are offline. Reconnect to browse your media."), "error");
    });
    const app = document.getElementById("player-app");
    let drawerObserver = null;
    if (app && typeof ResizeObserver === "function") {
        let wasWide = plIsWide();
        drawerObserver = new ResizeObserver(() => {
            const wide = plIsWide();
            if (wide === wasWide) return;
            wasWide = wide;
            plCloseDrawers();
            plToggleQueue(wide);
        });
        drawerObserver.observe(app);
    }
    if (typeof MutationObserver === "function") {
        PL.observer = new MutationObserver(() => {
            if (!document.getElementById("player-app")) {
                plStopPlayback();
                drawerObserver?.disconnect();
                if (PL.observer) PL.observer.disconnect();
                PL.observer = null;
            }
        });
        PL.observer.observe(document.body, { childList: true, subtree: true });
    }
}

async function plStartDeepLink() {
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
    if (document.getElementById("player-app")) {
        document.documentElement.classList.add("player-ready");
    }
    plBindActions();
    plBindProgress();
    plBindSeekPreview();
    plBindKeyboard();
    plBindLifecycle();
    if (plIsWide()) plToggleQueue(true);
    plSyncActions(false);
    plSyncControls();
    const type = document.getElementById("file-type");
    if (type) type.textContent = "--";
    await Promise.allSettled([plLoadLibrary(), plLoadRecent(), plLoadPlaylists()]);
    await plStartDeepLink();
}

if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", plInit);
} else {
    plInit();
}
