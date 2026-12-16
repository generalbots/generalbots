"use strict";

/* Player state, i18n, authenticated requests and formatting helpers.
   Class-first files only touch the DOM from 99_init.js. */

const PL_SCOPE = "user";
const PL_MAX_DIRS = 24;
const PL_MAX_DEPTH = 3;
const PL_RECENT_LIMIT = 8;

const PL_KINDS = {
    audio: ["mp3", "wav", "ogg", "oga", "flac", "aac", "m4a", "opus", "wma", "aiff", "aif"],
    video: ["mp4", "webm", "ogv", "mov", "mkv", "m4v"],
    image: ["png", "jpg", "jpeg", "gif", "webp", "svg", "avif", "bmp"],
    document: ["pdf", "txt", "md", "csv", "json", "html", "htm"],
};

const PL_INLINE_DOCS = ["pdf", "txt", "md", "csv", "json"];

const PL_MIME = {
    mp3: "audio/mpeg",
    wav: "audio/wav",
    ogg: "audio/ogg",
    oga: "audio/ogg",
    flac: "audio/flac",
    aac: "audio/aac",
    m4a: "audio/mp4",
    opus: "audio/ogg",
    mp4: "video/mp4",
    webm: "video/webm",
    ogv: "video/ogg",
    mov: "video/quicktime",
    m4v: "video/mp4",
    png: "image/png",
    jpg: "image/jpeg",
    jpeg: "image/jpeg",
    gif: "image/gif",
    webp: "image/webp",
    svg: "image/svg+xml",
    avif: "image/avif",
    bmp: "image/bmp",
    pdf: "application/pdf",
    txt: "text/plain",
    md: "text/plain",
    csv: "text/csv",
    json: "application/json",
    html: "text/html",
    htm: "text/html",
};

const PL = {
    media: [],
    filter: "all",
    query: "",
    current: null,
    player: null,
    blobUrl: null,
    playlists: [],
    playlist: null,
    queue: [],
    queueIndex: -1,
    skippedMissing: 0,
    positionSavedAt: 0,
    seekable: null,
    playbackRate: 1,
    loadingLibrary: false,
    libraryRequest: 0,
    observer: null,
    mediaRequest: 0,
    loadAbort: null,
};

function plTr(key, fallback, params) {
    if (typeof window.gbT === "function") {
        const value = window.gbT(key, fallback, params);
        if (value != null && value !== key) return String(value);
    }
    let text = String(fallback == null ? key : fallback);
    if (params && typeof params === "object") {
        Object.keys(params).forEach((name) => {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
    }
    return text;
}

function plAnnounce(message, tone) {
    const region = document.getElementById("player-status");
    if (!region) return;
    region.textContent = message || "";
    region.setAttribute("data-tone", tone || "info");
}

function plEscape(value) {
    return String(value == null ? "" : value)
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;")
        .replace(/'/g, "&#39;");
}

/* One authenticated fetch: the HttpOnly cookie session, one 401 re-probe and
   the CSRF header when the session helper is present. */
function plFetch(url, options) {
    const init = Object.assign({}, options || {});
    init.credentials = "same-origin";
    if (window.GBSession && typeof window.GBSession.fetch === "function") {
        return window.GBSession.fetch(url, init);
    }
    return window.fetch(url, init);
}

async function plJson(url, options) {
    const response = await plFetch(url, options);
    const text = await response.text();
    let body = null;
    if (text) {
        try {
            body = JSON.parse(text);
        } catch (e) {
            body = null;
        }
    }
    if (!response.ok) {
        const error = new Error(plHttpMessage(response.status, body));
        error.status = response.status;
        error.body = body;
        throw error;
    }
    return body;
}

async function plArray(url) {
    const body = await plJson(url);
    return Array.isArray(body) ? body : [];
}

function plHttpMessage(status, body) {
    const detail =
        body && typeof body === "object"
            ? body.error || body.message || body.detail || ""
            : "";
    if (detail) return String(detail);
    if (status === 401) return plTr("player-sign-in-drive-media", "Sign in to view your Drive media.");
    if (status === 403) return plTr("player-forbidden", "You do not have permission to open this media.");
    if (status === 404) return plTr("player-not-found", "This file is no longer in your Drive.");
    if (status === 503) return plTr("app-service-unavailable", "Service unavailable");
    return plTr("player-http-error", "Request failed ({status})", { status: status });
}

function plFormatTime(value) {
    const seconds = Number(value);
    if (!isFinite(seconds) || seconds < 0) return "0:00";
    const whole = Math.floor(seconds);
    const minutes = Math.floor(whole / 60);
    const rest = whole % 60;
    if (minutes >= 60) {
        const hours = Math.floor(minutes / 60);
        return hours + ":" + String(minutes % 60).padStart(2, "0") + ":" + String(rest).padStart(2, "0");
    }
    return minutes + ":" + String(rest).padStart(2, "0");
}

function plFormatBytes(bytes) {
    const size = Number(bytes);
    if (!isFinite(size) || size <= 0) return "";
    const units = ["B", "KB", "MB", "GB", "TB"];
    let value = size;
    let unit = 0;
    while (value >= 1024 && unit < units.length - 1) {
        value = value / 1024;
        unit += 1;
    }
    const digits = value >= 10 || unit === 0 ? 0 : 1;
    return value.toFixed(digits) + " " + units[unit];
}

function plExtension(name) {
    const value = String(name || "");
    const dot = value.lastIndexOf(".");
    return dot === -1 ? "" : value.slice(dot + 1).toLowerCase();
}

function plKindFor(name) {
    const ext = plExtension(name);
    if (!ext) return null;
    const kinds = Object.keys(PL_KINDS);
    for (let i = 0; i < kinds.length; i += 1) {
        if (PL_KINDS[kinds[i]].indexOf(ext) !== -1) return kinds[i];
    }
    return null;
}

function plMimeFor(name) {
    return PL_MIME[plExtension(name)] || "application/octet-stream";
}

function plBaseName(path) {
    const value = String(path || "");
    const parts = value.split("/");
    return parts[parts.length - 1] || value;
}

function plKindIcon(kind) {
    const name = kind === "audio" ? "music" : kind === "video" ? "film" : kind === "image" ? "image" : "file";
    if (window.GBIcons && typeof window.GBIcons.html === "function") {
        return window.GBIcons.html(name, 15);
    }
    return kind === "audio" ? "♪" : kind === "video" ? "▤" : kind === "image" ? "▧" : "▦";
}

function plVolumeIcon(muted) {
    if (window.GBIcons && typeof window.GBIcons.html === "function") {
        return window.GBIcons.html(muted ? "volumeOff" : "volume", 18);
    }
    return muted ? "🔇" : "🔊";
}

function plOffline() {
    return typeof navigator !== "undefined" && navigator.onLine === false;
}

/* #3501 — resume positions live in the browser only; the server keeps the
   analytics events. Missing media falls back to a clean start. */
const PL_POSITION_PREFIX = "gb-player-position:";

function plPositionKey(path) {
    return PL_POSITION_PREFIX + String(path || "");
}

function plReadPosition(path) {
    if (!path) return 0;
    try {
        const value = Number(window.localStorage.getItem(plPositionKey(path)));
        return isFinite(value) && value > 0 ? value : 0;
    } catch (e) {
        return 0;
    }
}

function plWritePosition(path, seconds) {
    if (!path) return;
    const value = Number(seconds);
    try {
        if (isFinite(value) && value > 1) window.localStorage.setItem(plPositionKey(path), String(Math.floor(value)));
        else window.localStorage.removeItem(plPositionKey(path));
    } catch (e) {
        /* storage disabled: resume is simply unavailable */
    }
}

function plClearPosition(path) {
    if (!path) return;
    try { window.localStorage.removeItem(plPositionKey(path)); } catch (e) { /* storage disabled */ }
}

function plIsNetworkError(error) {
    if (!error) return false;
    if (error.name === "TypeError") return true;
    return /failed to fetch|networkerror|load failed/i.test(String(error.message || ""));
}

/* The shell removes an app's window without unloading the page; release the
   audio element and its blob when this app instance ends. */
if (window.GBAppLifecycle) {
    window.GBAppLifecycle.begin("player");
    if (typeof window.GBAppLifecycle.onCleanup === "function") {
        window.GBAppLifecycle.onCleanup("player", function () {
            if (typeof plStopPlayback === "function") plStopPlayback();
        });
    }
}
