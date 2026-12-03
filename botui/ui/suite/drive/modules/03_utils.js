/* Drive Module v2.0 — 03 Utils */
"use strict";

function escapeHtml(str) {
    if (!str) return "";
    return String(str)
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;");
}

function escapeJs(str) {
    if (!str) return "";
    // The value always lands inside a double-quoted HTML attribute that wraps
    // a single-quoted JS string, so it must be valid for BOTH parsers
    // (#GHSA-26vj-q3cj-hv5v). The old version only produced `\"`, which is
    // JavaScript escaping: the HTML parser reads the backslash literally and
    // ends the attribute at the quote, turning the rest into live attributes.
    // The HTML parser decodes entities before the JS parser runs, so each
    // character is escaped for the layer that sees it first:
    //   apostrophe -> backslash + &#39;  (decodes to \' for the JS string)
    //   quote      -> &quot;            (no JS escape needed in a '...' string)
    return String(str)
        .replace(/\\/g, "\\\\")
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;")
        .replace(/'/g, "\\&#39;")
        .replace(/\r?\n/g, " ");
}

// Rows from search / cross-bucket listings carry their own data-bucket; the
// context menu used the active browse bucket and 404'd on those hits.
function driveBucketForPath(path) {
    try {
        var rows = document.querySelectorAll("[data-path]");
        for (var i = 0; i < rows.length; i++) {
            if (rows[i].getAttribute("data-path") === path) {
                var bucket = rows[i].getAttribute("data-bucket");
                if (bucket) return bucket;
            }
        }
    } catch (e) { /* fall through */ }
    return getEffectiveBucket();
}

function formatFileSize(bytes) {
    if (!bytes || bytes === 0) return "0 B";
    const units = ["B", "KB", "MB", "GB", "TB"];
    const i = Math.floor(Math.log(bytes) / Math.log(1024));
    return (bytes / Math.pow(1024, i)).toFixed(i > 0 ? 1 : 0) + " " + units[i];
}

function formatDate(dateStr) {
    if (!dateStr) return "";
    const d = new Date(dateStr);
    return gbFormatDate(d, {
        year: "numeric",
        month: "short",
        day: "numeric",
    });
}

function getFileTypeClass(filename) {
    const ext = (filename || "").split(".").pop().toLowerCase();
    const types = {
        document: ["doc", "docx", "pdf", "txt", "rtf", "odt"],
        image: ["jpg", "jpeg", "png", "gif", "svg", "webp", "bmp"],
        video: ["mp4", "avi", "mov", "mkv", "webm"],
        audio: ["mp3", "wav", "ogg", "flac", "aac"],
        archive: ["zip", "rar", "7z", "tar", "gz"],
        code: ["js", "ts", "py", "rs", "go", "java", "c", "cpp", "h", "html", "css", "json", "xml"],
    };
    for (const [type, exts] of Object.entries(types)) {
        if (exts.includes(ext)) return type;
    }
    return "file";
}

function getFolderIcon() {
    return '<svg width="20" height="20" viewBox="0 0 24 24" fill="#5f6368" stroke="none"><path d="M10 4H4c-1.1 0-1.99.9-1.99 2L2 18c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V8c0-1.1-.9-2-2-2h-8l-2-2z"/></svg>';
}

function getFileIcon(filename) {
    const ext = (filename || "").split(".").pop().toLowerCase();
    const colors = {
        pdf: "var(--palette-ea4335)", doc: "var(--palette-4285f4)", docx: "var(--palette-4285f4)",
        xls: "var(--palette-16a34a)", xlsx: "var(--palette-16a34a)",
        ppt: "var(--palette-fbbc04)", pptx: "var(--palette-fbbc04)",
    };
    const color = colors[ext] || "var(--palette-606769)";
    return '<svg width="20" height="20" viewBox="0 0 24 24" fill="' + color + '" stroke="none"><path d="M14,2H6A2,2 0 0,0 4,4V20A2,2 0 0,0 6,22H18A2,2 0 0,0 20,20V8L14,2M18,20H6V4H13V9H18V20Z"/></svg>';
}

function getGborgIcon() {
    return '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="#f59e0b" stroke-width="2"><circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/></svg>';
}

var ERROR_FRIENDLY = {
    "Failed to fetch": "Could not reach the server. Check your connection.",
    "NetworkError": "Network problem. Please check your internet.",
    "502 Bad Gateway": "The server is starting up. Try again in a moment.",
    "503 Service Unavailable": "The server is temporarily busy. Try again shortly.",
    "500 Internal Server Error": "Something went wrong on the server.",
    "NoSuchBucket": "Your storage is being set up. Try again in a moment.",
    "bucket does not exist": "Your storage is being set up. Try again in a moment.",
    "Request failed": "The request could not be completed. Please try again.",
    "401": "You need to sign in to access this.",
    "403": "You don't have permission for this action.",
    "timeout": "The request took too long. Please try again.",
    "ECONNREFUSED": "The server isn't running yet. Please wait a moment.",
    "DNS resolution failed": "Could not find the server. Check your connection.",
};

function humanizeError(msg) {
    if (!msg) return "Something went wrong. Please try again.";
    var s = String(msg);
    for (var pattern in ERROR_FRIENDLY) {
        if (s.indexOf(pattern) !== -1) return ERROR_FRIENDLY[pattern];
    }
    if (/^HTTP \d{3}$/.test(s)) return "Server error (" + s + "). Please try again.";
    return s;
}

function showNotification(message, type) {
    const existing = document.querySelector(".drive-notification");
    if (existing) existing.remove();
    const notification = document.createElement("div");
    notification.className = "drive-notification notification-" + (type || "info");
    notification.textContent = message;
    notification.style.cssText = "position:fixed;bottom:20px;right:20px;padding:12px 20px;border-radius: var(--id-radius-sm);background:var(--palette-333333);color:var(--id-surface-solid);z-index:var(--z-system);animation:slideIn 0.3s ease;";
    if (type === "error") notification.style.background = "var(--id-danger-icon)";
    if (type === "success") notification.style.background = "var(--id-success)";
    if (type === "warning") notification.style.background = "var(--palette-f59e0b)";
    document.body.appendChild(notification);
    var liveId = type === "error" ? "drive-live-alert" : "drive-live-status";
    var live = document.getElementById(liveId);
    if (live) {
        live.textContent = "";
        setTimeout(function () { live.textContent = message; }, 30);
    }
    setTimeout(() => notification.remove(), 4000);
}

function readFileAsBase64(file) {
    return new Promise((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => {
            // Slice at the first comma instead of using split()[1]: an empty
            // file yields "" there, and the old `|| reader.result` fallback
            // then sent the whole data: URL as the file content.
            const result = String(reader.result || "");
            const comma = result.indexOf(",");
            resolve(comma === -1 ? result : result.slice(comma + 1));
        };
        reader.onerror = reject;
        reader.readAsDataURL(file);
    });
}

// #2510 — downscale/compress large photos client-side before upload so mobile
// captures do not upload multi-megabyte originals by default.
function compressImageForUpload(file, opts) {
    opts = opts || {};
    var maxBytes = opts.maxBytes || (2 * 1024 * 1024);
    var maxDim = opts.maxDim || 2048;
    var minQuality = opts.minQuality || 0.5;
    return new Promise(function (resolve) {
        try {
            if (!file || !file.type || file.type.indexOf("image/") !== 0) return resolve(file);
            if (file.type === "image/svg+xml" || file.type === "image/gif") return resolve(file);
            if ((file.size || 0) <= maxBytes) return resolve(file);
            if (typeof Image === "undefined" || typeof document === "undefined") return resolve(file);

            var url = URL.createObjectURL(file);
            var img = new Image();
            img.onload = function () {
                try {
                    var w = img.naturalWidth || img.width || 0;
                    var h = img.naturalHeight || img.height || 0;
                    if (!w || !h) { URL.revokeObjectURL(url); return resolve(file); }

                    var scale = Math.min(1, maxDim / Math.max(w, h));
                    var cw = Math.max(1, Math.round(w * scale));
                    var ch = Math.max(1, Math.round(h * scale));
                    var canvas = document.createElement("canvas");
                    canvas.width = cw;
                    canvas.height = ch;
                    var ctx = canvas.getContext("2d");
                    if (!ctx) { URL.revokeObjectURL(url); return resolve(file); }
                    ctx.drawImage(img, 0, 0, cw, ch);

                    var quality = 0.82;
                    var outType = "image/jpeg";

                    function finish(blob) {
                        URL.revokeObjectURL(url);
                        if (!blob || (file.size && blob.size >= file.size)) return resolve(file);
                        var base = String(file.name || "photo").replace(/\.[^.]+$/, "");
                        var outName = base + ".jpg";
                        try {
                            resolve(new File([blob], outName, { type: outType, lastModified: Date.now() }));
                        } catch (_) {
                            try {
                                blob.name = outName;
                                blob.lastModified = Date.now();
                            } catch (_e) { window.gbLogError ? gbLogError(_e, "finish") : console.error("finish", _e); }
                            resolve(blob);
                        }
                    }

                    function attempt() {
                        canvas.toBlob(function (blob) {
                            if (blob && blob.size <= maxBytes) return finish(blob);
                            if (quality > minQuality + 0.05) {
                                quality = Math.max(minQuality, quality - 0.12);
                                return attempt();
                            }
                            if (cw > 1280 || ch > 1280) {
                                cw = Math.max(1, Math.round(cw * 0.75));
                                ch = Math.max(1, Math.round(ch * 0.75));
                                canvas.width = cw;
                                canvas.height = ch;
                                ctx = canvas.getContext("2d");
                                if (!ctx) return finish(blob || file);
                                ctx.drawImage(img, 0, 0, cw, ch);
                                quality = 0.8;
                                return attempt();
                            }
                            finish(blob || file);
                        }, outType, quality);
                    }

                    attempt();
                } catch (_) {
                    URL.revokeObjectURL(url);
                    resolve(file);
                }
            };
            img.onerror = function () { URL.revokeObjectURL(url); resolve(file); };
            img.src = url;
        } catch (_) {
            resolve(file);
        }
    });
}
window.compressImageForUpload = compressImageForUpload;

function getEffectiveBucket() {
    if (currentGborgBucket) return currentGborgBucket;
    if (currentBucket) return currentBucket;
    return undefined;
}

// ── Local backend helpers (#1801) ────────────────────────────────
// Local rows carry a `local:<root>` bucket so folder navigation, preview and
// download requests can all be routed to the same allowlisted local root.
const LOCAL_BUCKET_PREFIX = "local:";

function localBucket(root) {
    return LOCAL_BUCKET_PREFIX + (root || "home");
}

function parseLocalBucket(bucket) {
    if (!bucket || bucket.indexOf(LOCAL_BUCKET_PREFIX) !== 0) return null;
    return bucket.slice(LOCAL_BUCKET_PREFIX.length) || "home";
}

// Single capability gate for every desktop-only Drive surface (Home, Connected
// and Removable). It reads only the product config served by /api/product — no
// host/port/URL heuristics and no per-bot visibility flag — so a cloud host
// (even one serving a public bot) never advertises or calls those surfaces.
// The config arrives asynchronously; surfaces re-apply the gate on
// `gb-product-config` when they can be created before that event.
function isDesktopLocal() {
    var product = window.productConfig || {};
    return product.no_security === true ||
        product.shell_mode === true ||
        product.desktop_local === true ||
        product.is_desktop === true;
}

function getGbaiDirName() {
    if (currentGborgBranch) return currentGborgBranch + ".gbai/";
    return "";
}
