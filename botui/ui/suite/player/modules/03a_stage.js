"use strict";

/* Stage visibility, status helpers and control sync shared by playback. */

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
    const text = plElement("document-text");
    if (text) {
        text.textContent = "";
        text.hidden = true;
        text.classList.add("hidden");
    }
    frame.classList.remove("hidden");
    frame.setAttribute("title", name || plTr("player-document-preview", "Document preview"));
    const ext = plExtension(name || "");
    if (ext === "html" || ext === "htm") frame.setAttribute("sandbox", "");
    else frame.removeAttribute("sandbox");
    frame.setAttribute("src", url);
    frame.hidden = false;
    viewer.classList.remove("hidden");
    plSyncControls();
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
        const speed = plElement("speed-select");
        if (speed) speed.value = String(PL.playbackRate || 1);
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

async function plShowPdf(blob, name, signal) {
    const base = "/suite/vendor/pdfjs/";
    const pdf = await import(base + "pdf.min.js");
    pdf.GlobalWorkerOptions.workerSrc = base + "pdf.worker.min.js";
    const data = await blob.arrayBuffer();
    if (signal.aborted) return;
    const task = pdf.getDocument({data, isEvalSupported: false, standardFontDataUrl: base + "standard_fonts/"});
    signal.addEventListener("abort", () => task.destroy(), {once: true});
    const doc = await task.promise;
    if (signal.aborted) return;
    plShowTextDocument("", name);
    const box = plElement("document-text");
    const controls = document.createElement("div");
    const canvas = document.createElement("canvas");
    const prev = document.createElement("button");
    const next = document.createElement("button");
    const count = document.createElement("span");
    prev.type = next.type = "button";
    prev.textContent = "◀";
    next.textContent = "▶";
    prev.setAttribute("aria-label", plTr("player-previous", "Previous"));
    next.setAttribute("aria-label", plTr("player-next", "Next"));
    controls.append(prev, count, next);
    if (doc.numPages > 1) box.append(controls);
    box.append(canvas);
    let current = 1;
    async function render(n) {
        prev.disabled = next.disabled = true;
        const page = await doc.getPage(n);
        if (signal.aborted) return;
        const size = page.getViewport({scale: 1});
        const scale = Math.min(2, 2400 / Math.max(size.width, size.height));
        const viewport = page.getViewport({scale});
        canvas.width = viewport.width;
        canvas.height = viewport.height;
        canvas.style.maxWidth = "100%";
        canvas.setAttribute("aria-label", name + " " + n);
        await page.render({canvasContext: canvas.getContext("2d"), viewport}).promise;
        current = n;
        count.textContent = " " + n + " / " + doc.numPages + " ";
        prev.disabled = n === 1;
        next.disabled = n === doc.numPages;
        page.cleanup();
    }
    function failure() {
        if (!signal.aborted) plShowError(plTr("player-unsupported-title", "Preview not available"));
    }
    prev.onclick = () => render(current - 1).catch(failure);
    next.onclick = () => render(current + 1).catch(failure);
    await render(1);
}
