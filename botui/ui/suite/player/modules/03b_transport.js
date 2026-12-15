"use strict";

/* Transport helpers: resume positions, captions, up-next and missing-item recovery. */

function plSaveCurrentPosition() {
    const media = PL.player;
    if (!media || !PL.current || !PL.current.path) return;
    if (media.seeking || PL.markerSeekTarget != null) return;
    const duration = media.duration;
    if (!Number.isFinite(duration) || duration <= 0) return;
    if (media.currentTime >= duration - 5) {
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
    const selector = plElement("captions-track-select");
    const media = PL.player;
    const tracks = media && media.textTracks ? media.textTracks : null;
    if (!button) return;
    const eligible = [];
    for (let i = 0; tracks && i < tracks.length; i += 1) {
        if (tracks[i].kind === "captions" || tracks[i].kind === "subtitles") eligible.push(tracks[i]);
    }
    const count = eligible.length;
    let showing = false;
    eligible.forEach((track) => { if (track.mode === "showing") showing = true; });
    button.disabled = count === 0;
    button.setAttribute("aria-pressed", showing ? "true" : "false");
    if (!selector) return;
    selector.textContent = "";
    selector.hidden = count < 2;
    eligible.forEach((track, index) => {
        const option = document.createElement("option");
        option.value = String(index);
        option.textContent = track.label || track.language || plTr("player-caption-default", "Caption {n}", { n: index + 1 });
        option.selected = track.mode === "showing";
        selector.appendChild(option);
    });
}

function plEligibleCaptionTracks() {
    const media = PL.player;
    const tracks = media && media.textTracks ? media.textTracks : null;
    const result = [];
    for (let i = 0; tracks && i < tracks.length; i += 1) {
        if (tracks[i].kind === "captions" || tracks[i].kind === "subtitles") result.push(tracks[i]);
    }
    return result;
}

function plSelectCaption(index) {
    const eligible = plEligibleCaptionTracks();
    const selected = eligible[index] || eligible[0];
    eligible.forEach((track) => { track.mode = track === selected ? "showing" : "disabled"; });
    plUpdateCaptionsButton();
    if (selected) plAnnounce(plTr("player-caption-selected", "Captions: {name}", { name: selected.label || selected.language || "" }));
}

function plToggleCaptions() {
    const eligible = plEligibleCaptionTracks();
    if (!eligible.length) {
        plAnnounce(plTr("player-captions-none", "No captions are available for this media."));
        return;
    }
    let showing = false;
    eligible.forEach((track) => { if (track.mode === "showing") showing = true; });
    eligible.forEach((track, index) => { track.mode = showing ? "disabled" : (index === 0 ? "showing" : "disabled"); });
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
