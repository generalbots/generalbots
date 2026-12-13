"use strict";

/* Playback: one blob URL at a time, listeners assigned once per element, and
   every switch stops the previous media before the next one starts. */

const PL_KIND_LABEL = {
    audio: "player-kind-audio",
    video: "player-kind-video",
    image: "player-kind-image",
    document: "player-kind-document",
};

function plElement(id) {
    return document.getElementById(id);
}

function plResetStage() {
    ["video-player", "audio-player", "document-viewer", "image-viewer", "presentation-viewer", "empty-state"].forEach((id) => {
        const node = plElement(id);
        if (node) node.classList.add("hidden");
    });
    const controls = plElement("playback-controls");
    if (controls) controls.classList.add("hidden");
}

function plShowEmpty(title, hint) {
    plResetStage();
    const empty = plElement("empty-state");
    const heading = plElement("empty-title");
    const text = plElement("empty-hint");
    if (heading && title) heading.textContent = title;
    if (text && hint) text.textContent = hint;
    if (empty) empty.classList.remove("hidden");
}

function plShowError(message) {
    plShowEmpty(plTr("player-playback-error", "Could not play this file."), message || "");
}

function plRevokeBlob() {
    if (!PL.blobUrl) return;
    try {
        URL.revokeObjectURL(PL.blobUrl);
    } catch (e) {
        /* a revoked URL is already released */
    }
    PL.blobUrl = null;
}

function plStopPlayback() {
    const video = plElement("video-element");
    const audio = plElement("audio-element");
    plSaveCurrentPosition();
    [video, audio].forEach((media) => {
        if (!media) return;
        media.onerror = null;
        media.onended = null;
        media.ontimeupdate = null;
        media.onloadedmetadata = null;
        try {
            media.pause();
        } catch (e) {
            /* an unloaded element cannot pause */
        }
        media.removeAttribute("src");
        try {
            media.load();
        } catch (e) {
            /* nothing to reset */
        }
    });
    const frame = plElement("document-frame");
    if (frame) frame.setAttribute("src", "about:blank");
    const image = plElement("image-element");
    if (image) image.removeAttribute("src");
    plRevokeBlob();
    PL.player = null;
    PL.seekable = null;
    PL.positionSavedAt = 0;
    plResetStage();
    plResetProgress();
    plSyncControls();
}

function plResetProgress() {
    const fill = plElement("progress-fill");
    const handle = plElement("progress-handle");
    const track = plElement("progressTrack");
    const current = plElement("current-time");
    const total = plElement("total-time");
    if (fill) fill.style.width = "0%";
    if (handle) handle.style.left = "0%";
    if (track) track.setAttribute("aria-valuenow", "0");
    if (current) current.textContent = "0:00";
    if (total) total.textContent = "0:00";
    const duration = plElement("file-duration");
    if (duration) duration.textContent = "--";
}

function plSaveCurrentPosition() {
    const media = PL.player;
    if (!media || !PL.current || !PL.current.path) return;
    const duration = isFinite(media.duration) ? media.duration : 0;
    if (duration && media.currentTime >= duration - 5) {
        plClearPosition(PL.current.path);
        return;
    }
    plWritePosition(PL.current.path, media.currentTime);
}

function plMaybeSavePosition(media) {
    const now = Date.now();
    if (PL.positionSavedAt && now - PL.positionSavedAt < 4000) return;
    PL.positionSavedAt = now;
    plSaveCurrentPosition();
}

function plRestorePosition(media) {
    if (!PL.current || !PL.current.path || !isFinite(media.duration) || media.duration <= 6) return;
    const saved = plReadPosition(PL.current.path);
    if (saved <= 0 || saved >= media.duration - 5) return;
    media.currentTime = saved;
    plAnnounce(plTr("player-resumed-at", "Resuming at {time}.", { time: plFormatTime(saved) }));
}

function plUpdateCaptionsButton() {
    const button = plElement("btn-captions");
    const media = PL.player;
    const tracks = media && media.textTracks ? media.textTracks : null;
    if (!button) return;
    const count = tracks ? tracks.length : 0;
    let showing = false;
    for (let i = 0; count && i < count; i += 1) {
        if (tracks[i].mode === "showing") showing = true;
    }
    button.disabled = count === 0;
    button.setAttribute("aria-pressed", showing ? "true" : "false");
}

function plToggleCaptions() {
    const media = PL.player;
    const tracks = media && media.textTracks ? media.textTracks : null;
    if (!tracks || !tracks.length) {
        plAnnounce(plTr("player-captions-none", "No captions are available for this media."));
        return;
    }
    let showing = false;
    for (let i = 0; i < tracks.length; i += 1) {
        if (tracks[i].mode === "showing") showing = true;
    }
    for (let i = 0; i < tracks.length; i += 1) {
        tracks[i].mode = showing ? "disabled" : "showing";
    }
    plUpdateCaptionsButton();
    plAnnounce(showing
        ? plTr("player-captions-off", "Captions off")
        : plTr("player-captions-on", "Captions on"));
}

function plItemName(item) {
    return item.title || item.name || plBaseName(item.media_path || item.path || "");
}

function plIsPlayable(item) {
    if (!item) return false;
    const path = item.media_path || item.path || "";
    if (!path) return false;
    const name = plItemName(item);
    const kind = item.kind || plKindFor(name);
    if (!kind) return false;
    if (kind === "document") return PL_INLINE_DOCS.indexOf(plExtension(name)) !== -1;
    return kind === "audio" || kind === "video" || kind === "image";
}

function plNextPlayable() {
    if (!PL.queue || !PL.queue.length) return null;
    for (let i = PL.queueIndex + 1; i < PL.queue.length; i += 1) {
        if (plIsPlayable(PL.queue[i])) return PL.queue[i];
    }
    return null;
}

function plRenderNext() {
    const node = plElement("player-next");
    if (!node) return;
    const next = plNextPlayable();
    if (!next) {
        node.hidden = true;
        node.textContent = "";
        return;
    }
    node.hidden = false;
    node.textContent = plTr("player-up-next", "Up next: {name}", { name: plItemName(next) }) +
        " · " + plTr("player-playable", "Playable");
}

function plUpdateSeekAvailability(media) {
    const track = plElement("progressTrack");
    if (!track) return;
    const duration = media && isFinite(media.duration) ? media.duration : 0;
    const seekable = duration > 0 && (!media.seekable || media.seekable.length > 0);
    track.setAttribute("aria-disabled", seekable ? "false" : "true");
    track.classList.toggle("not-seekable", !seekable);
    const preview = plElement("seek-preview");
    if (preview && !seekable) preview.hidden = true;
}

function plBindMedia(media) {
    media.onloadedmetadata = () => {
        const total = plElement("total-time");
        const duration = plElement("file-duration");
        if (total) total.textContent = plFormatTime(media.duration);
        if (duration) duration.textContent = plFormatTime(media.duration);
        const track = plElement("progressTrack");
        if (track) track.setAttribute("aria-valuemax", "100");
        plRestorePosition(media);
        plUpdateCaptionsButton();
        PL.seekable = isFinite(media.duration) && media.duration > 0 && (!media.seekable || media.seekable.length > 0);
        plUpdateSeekAvailability(media);
    };
    media.ontimeupdate = () => {
        plUpdateProgress(media);
        plMaybeSavePosition(media);
    };
    media.onplay = () => {
        const icon = plElement("play-icon");
        if (icon) icon.innerHTML = window.GBIcons ? window.GBIcons.html("pause", 18) : "❚❚";
        plAnnounce(plTr("player-now-playing", "Now playing: {name}", { name: PL.current ? PL.current.name : "" }));
    };
    media.onpause = () => {
        const icon = plElement("play-icon");
        if (icon) icon.innerHTML = window.GBIcons ? window.GBIcons.html("play", 18) : "▶";
        plSaveCurrentPosition();
    };
    media.onended = () => {
        if (PL.current) plClearPosition(PL.current.path);
        plQueueStep(1, true);
    };
    media.onerror = () => {
        if (!PL.current) return;
        plShowError(
            plTr("player-unsupported", "This file type cannot be played here. Download it to open it."),
        );
        plAnnounce(plTr("player-unsupported", "This file type cannot be played here. Download it to open it."), "error");
    };
    media.onvolumechange = () => {
        const slider = plElement("volume-slider");
        if (slider && Math.abs(Number(slider.value) - media.volume * 100) > 1) {
            slider.value = String(Math.round(media.volume * 100));
        }
        const icon = plElement("volume-icon");
        if (icon) icon.innerHTML = plVolumeIcon(media.muted || media.volume === 0);
    };
}

function plShowVideo(url) {
    const player = plElement("video-player");
    const video = plElement("video-element");
    if (!player || !video) return;
    video.src = url;
    plBindMedia(video);
    player.classList.remove("hidden");
    const controls = plElement("playback-controls");
    if (controls) controls.classList.remove("hidden");
    PL.player = video;
    plSyncControls();
    const attempt = video.play();
    if (attempt && typeof attempt.catch === "function") {
        attempt.catch(() => {
            const button = plElement("play-pause-btn");
            if (button) button.focus();
        });
    }
}

function plShowAudio(url) {
    const player = plElement("audio-player");
    const audio = plElement("audio-element");
    if (!player || !audio) return;
    audio.src = url;
    plBindMedia(audio);
    player.classList.remove("hidden");
    const controls = plElement("playback-controls");
    if (controls) controls.classList.remove("hidden");
    PL.player = audio;
    const art = plElement("album-art");
    if (art) art.textContent = PL.current ? (PL.current.name || "♪").charAt(0).toUpperCase() : "♪";
    plSyncControls();
    const attempt = audio.play();
    if (attempt && typeof attempt.catch === "function") {
        attempt.catch(() => {
            const button = plElement("play-pause-btn");
            if (button) button.focus();
        });
    }
}

function plShowImage(url, name) {
    const viewer = plElement("image-viewer");
    const image = plElement("image-element");
    if (!viewer || !image) return;
    image.onerror = () =>
        plShowError(plTr("player-image-error", "This image could not be decoded. Download it to open it locally."));
    image.src = url;
    image.alt = name || "";
    viewer.classList.remove("hidden");
    plSyncControls();
}

function plShowDocument(url, name) {
    const viewer = plElement("document-viewer");
    const frame = plElement("document-frame");
    if (!viewer || !frame) return;
    frame.setAttribute("title", name || "Document preview");
    const ext = plExtension(name || "");
    if (ext === "html" || ext === "htm") frame.setAttribute("sandbox", "");
    else frame.removeAttribute("sandbox");
    frame.setAttribute("src", url);
    viewer.classList.remove("hidden");
    plSyncControls();
}

async function plPlayEntry(entry) {
    if (!entry || !entry.path) return;
    plStopPlayback();
    PL.current = entry;
    const queued = PL.queue.findIndex((item) => (item.path || item.media_path) === entry.path);
    if (queued === -1) {
        // Playing from the library: the filtered list becomes the queue, so
        // next/previous keep browsing the same selection.
        PL.queue = PL.media.filter(plLibraryMatches);
        PL.queueIndex = PL.queue.findIndex((item) => item.path === entry.path);
    } else {
        PL.queueIndex = queued;
    }
    PL.skippedMissing = 0;
    plRenderNext();

    const name = plElement("file-name");
    const type = plElement("file-type");
    const size = plElement("file-size");
    if (name) name.textContent = entry.name;
    if (type) type.textContent = plTr(PL_KIND_LABEL[entry.kind] || "player-kind-file", entry.kind);
    if (size) size.textContent = plFormatBytes(entry.size);
    plSyncActions(true);
    plMarkCurrent();
    plAnnounce(plTr("player-loading-media", "Loading {name}…", { name: entry.name }));

    if (entry.kind === "document" && PL_INLINE_DOCS.indexOf(plExtension(entry.name)) === -1) {
        plShowEmpty(
            plTr("player-unsupported-title", "Preview not available"),
            plTr("player-unsupported", "This file type cannot be played here. Download it to open it."),
        );
        plAnnounce(plTr("player-unsupported", "This file type cannot be played here. Download it to open it."));
        return;
    }

    try {
        if (plOffline()) throw new Error(plTr("player-offline", "You are offline. Reconnect to browse your media."));
        const response = await plFetch("/api/files/download-binary", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ path: entry.path, scope: PL_SCOPE }),
        });
        if (!response.ok) {
            let body = null;
            try {
                body = await response.json();
            } catch (e) {
                body = null;
            }
            const error = new Error(plHttpMessage(response.status, body));
            error.status = response.status;
            throw error;
        }
        const blob = await response.blob();
        if (!blob || blob.size === 0) {
            throw new Error(plTr("player-empty-file", "This file is empty."));
        }
        plRevokeBlob();
        PL.blobUrl = URL.createObjectURL(blob);
        if (entry.kind === "audio") {
            plShowAudio(PL.blobUrl);
        } else if (entry.kind === "video") {
            plShowVideo(PL.blobUrl);
        } else if (entry.kind === "image") {
            plShowImage(PL.blobUrl, entry.name);
        } else {
            const ext = plExtension(entry.name);
            if (PL_INLINE_DOCS.indexOf(ext) === -1) {
                plShowEmpty(
                    plTr("player-unsupported-title", "Preview not available"),
                    plTr("player-unsupported", "This file type cannot be played here. Download it to open it."),
                );
                plAnnounce(plTr("player-unsupported", "This file type cannot be played here. Download it to open it."));
            } else {
                plShowDocument(PL.blobUrl, entry.name);
                plAnnounce(plTr("player-document-ready", "Showing {name}.", { name: entry.name }));
            }
        }
    } catch (error) {
        if (error && error.status === 404) {
            plClearPosition(entry.path);
            plHandleMissingItem(entry);
            return;
        }
        plShowError(error && error.message ? error.message : String(error));
        plAnnounce(error && error.message ? error.message : String(error), "error");
    }
}

/* A file removed from Drive must not trap the queue: drop it from the run and
   continue with the next playable item, with a hard stop on a missing run. */
function plHandleMissingItem(entry) {
    const path = entry && entry.path;
    PL.queue = (PL.queue || []).filter((item) => (item.path || item.media_path) !== path);
    PL.skippedMissing = (PL.skippedMissing || 0) + 1;
    if (PL.current && PL.current.path === path) PL.current = null;
    plMarkCurrent();
    if (PL.skippedMissing > 5 || !PL.queue.length) {
        PL.skippedMissing = 0;
        plShowError(plTr("player-item-missing", "This item is no longer available. Choose another file from the library."));
        plAnnounce(plTr("player-item-missing", "This item is no longer available. Choose another file from the library."), "error");
        return;
    }
    plAnnounce(plTr("player-item-skipped", "This item is no longer available. Skipping to the next playable item."), "error");
    PL.queueIndex = Math.max(-1, PL.queueIndex - 1);
    plRenderNext();
    plQueueStep(1, true);
}

function plSyncActions(enabled) {
    ["btn-download", "btn-share", "btn-fullscreen", "btn-add-playlist", "btn-add-current"].forEach((id) => {
        const button = plElement(id);
        if (button) button.disabled = !enabled;
    });
}

function plSyncControls() {
    const hasMedia = !!PL.player;
    ["btn-prev", "btn-next", "play-pause-btn", "btn-mute", "volume-slider", "speed-select"].forEach((id) => {
        const control = plElement(id);
        if (control) control.disabled = !hasMedia;
    });
    if (!hasMedia) {
        const controls = plElement("playback-controls");
        if (controls) controls.classList.add("hidden");
    } else {
        plUpdateCaptionsButton();
    }
}

function plMarkCurrent() {
    document.querySelectorAll(".file-row").forEach((row) => {
        if (PL.current && row.getAttribute("data-path") === PL.current.path) {
            row.setAttribute("aria-current", "true");
        } else {
            row.removeAttribute("aria-current");
        }
    });
    document.querySelectorAll(".playlist-item").forEach((row) => {
        row.classList.toggle("playing", PL.current && row.getAttribute("data-path") === PL.current.path);
    });
    if (typeof plRenderNowPlaying === "function") plRenderNowPlaying();
    if (typeof plRenderNext === "function") plRenderNext();
}

function plUpdateProgress(media) {
    if (!media || !isFinite(media.duration) || media.duration <= 0) return;
    const percent = Math.min(100, Math.max(0, (media.currentTime / media.duration) * 100));
    const fill = plElement("progress-fill");
    const handle = plElement("progress-handle");
    const track = plElement("progressTrack");
    const current = plElement("current-time");
    if (fill) fill.style.width = percent + "%";
    if (handle) handle.style.left = percent + "%";
    if (track) track.setAttribute("aria-valuenow", String(Math.round(percent)));
    if (current) current.textContent = plFormatTime(media.currentTime);
}

function plTogglePlayPause() {
    if (!PL.player) return;
    if (PL.player.paused) {
        const attempt = PL.player.play();
        if (attempt && typeof attempt.catch === "function") attempt.catch(() => {});
    } else {
        PL.player.pause();
    }
}

function plSeekBy(seconds) {
    if (!PL.player) return;
    if (PL.seekable === false) {
        plAnnounce(plTr("player-seek-unavailable", "This source cannot be seeked."));
        return;
    }
    const duration = isFinite(PL.player.duration) ? PL.player.duration : 0;
    PL.player.currentTime = Math.min(duration, Math.max(0, PL.player.currentTime + seconds));
}

function plSeekToRatio(ratio) {
    if (!PL.player) return;
    if (PL.seekable === false) {
        plAnnounce(plTr("player-seek-unavailable", "This source cannot be seeked."));
        return;
    }
    if (!isFinite(PL.player.duration) || PL.player.duration <= 0) return;
    const clamped = Math.min(1, Math.max(0, ratio));
    PL.player.currentTime = clamped * PL.player.duration;
}

function plToggleMute() {
    if (!PL.player) return;
    PL.player.muted = !PL.player.muted;
    const icon = plElement("volume-icon");
    if (icon) icon.innerHTML = plVolumeIcon(PL.player.muted);
}

function plSetVolume(value) {
    if (!PL.player) return;
    PL.player.volume = Math.min(1, Math.max(0, Number(value) / 100));
    if (PL.player.volume > 0) PL.player.muted = false;
    const icon = plElement("volume-icon");
    if (icon) icon.innerHTML = plVolumeIcon(PL.player.volume === 0);
}

function plSetSpeed(value) {
    if (!PL.player) return;
    const rate = parseFloat(value);
    if (isFinite(rate) && rate > 0) PL.player.playbackRate = rate;
}

function plToggleFullscreen() {
    const container = plElement("player-container");
    if (!container) return;
    if (window.GBInputMode) {
        if (window.GBInputMode.isActive("player-fullscreen")) {
            window.GBInputMode.exit("player-fullscreen", { reason: "button" });
            return;
        }
        window.GBInputMode.enter({
            name: "player-fullscreen",
            labelKey: "input-mode-destination-media",
            labelFallback: "Media playback",
            destination: plTr("player-input-destination", "the media player"),
            keyboard: false,
            exitOnFullscreenLoss: true,
            fullscreen: true,
            fullscreenElement: container,
            exitLabelKey: "window-exit-fullscreen",
            exitFallback: "Exit fullscreen"
        });
        return;
    }
    if (document.fullscreenElement) {
        document.exitFullscreen().catch(() => {});
        return;
    }
    const attempt = container.requestFullscreen();
    if (attempt && typeof attempt.catch === "function") attempt.catch(() => {});
}

async function plFetchCurrentBlob() {
    if (!PL.current) throw new Error(plTr("player-no-file", "No file selected"));
    const response = await plFetch("/api/files/download-binary", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ path: PL.current.path, scope: PL_SCOPE }),
    });
    if (!response.ok) throw new Error(plHttpMessage(response.status, null));
    return response.blob();
}

async function plDownloadCurrent() {
    if (!PL.current) return;
    try {
        const blob = await plFetchCurrentBlob();
        const url = URL.createObjectURL(blob);
        const link = document.createElement("a");
        link.href = url;
        link.download = PL.current.name || "download";
        document.body.appendChild(link);
        link.click();
        document.body.removeChild(link);
        setTimeout(() => URL.revokeObjectURL(url), 1000);
    } catch (error) {
        plAnnounce(plTr("player-download-failed", "Download failed: {error}", { error: error.message }), "error");
    }
}

function plShareCurrent() {
    if (!PL.current) return;
    const url =
        window.location.origin +
        "/player?scope=" +
        encodeURIComponent(PL_SCOPE) +
        "&path=" +
        encodeURIComponent(PL.current.path);
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
        navigator.clipboard
            .writeText(url)
            .then(() => plAnnounce(plTr("player-share-copied", "Link copied to clipboard.")))
            .catch(() => plAnnounce(plTr("player-share-failed", "Could not copy the link."), "error"));
    } else {
        plAnnounce(plTr("player-share-failed", "Could not copy the link."), "error");
    }
}
