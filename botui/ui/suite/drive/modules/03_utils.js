"use strict";

function driveT(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
}

function driveErrorText(key, fallback) {
    return driveT(key, fallback);
}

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
    return String(str)
        .replace(/\\/g, "\\\\")
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;")
        .replace(/'/g, "\\&#39;")
        .replace(/\r?\n/g, " ");
}

function driveBucketForPath(path) {
    try {
        var rows = document.querySelectorAll("[data-path]");
        for (var i = 0; i < rows.length; i++) {
            if (rows[i].getAttribute("data-path") === path) {
                var bucket = rows[i].getAttribute("data-bucket");
                if (bucket) return bucket;
            }
        }
    } catch (e) {   }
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
    return '<svg width="20" height="20" viewBox="0 0 24 24" fill="var(--id-muted)" stroke="none"><path d="M10 4H4c-1.1 0-1.99.9-1.99 2L2 18c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V8c0-1.1-.9-2-2-2h-8l-2-2z"/></svg>';
}

function getFileIcon(filename) {
    const ext = (filename || "").split(".").pop().toLowerCase();
    const colors = {
        pdf: "var(--id-danger)", doc: "var(--id-accent)", docx: "var(--id-accent)",
        xls: "var(--id-success-text)", xlsx: "var(--id-success-text)",
        ppt: "var(--id-warn)", pptx: "var(--id-warn)",
    };
    const color = colors[ext] || "var(--id-fill)";
    return '<svg width="20" height="20" viewBox="0 0 24 24" fill="' + color + '" stroke="none"><path d="M14,2H6A2,2 0 0,0 4,4V20A2,2 0 0,0 6,22H18A2,2 0 0,0 20,20V8L14,2M18,20H6V4H13V9H18V20Z"/></svg>';
}

function getGborgIcon() {
    return '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="var(--id-accent)" stroke-width="2"><circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/></svg>';
}

function humanizeError(msg) {
    if (!msg) return driveErrorText("drive-error-generic", "Something went wrong. Please try again.");
    var s = String(msg);
    if (/Failed to fetch|NetworkError|ECONNREFUSED|DNS resolution|Network problem/i.test(s)) {
        return driveErrorText("drive-error-network", "Could not reach the server. Check your connection.");
    }
    if (/(^|\D)401(\D|$)|Unauthorized|sign in/i.test(s)) {
        return driveErrorText("drive-error-unauthorized", "You need to sign in to access this.");
    }
    if (/(^|\D)403(\D|$)|Forbidden|Access denied|don't have permission|permission denied/i.test(s)) {
        return driveErrorText("drive-error-forbidden", "You don't have permission for this action.");
    }
    if (/(^|\D)404(\D|$)|NoSuchKey|not found/i.test(s)) {
        return driveErrorText("drive-error-not-found", "The file or folder was not found.");
    }
    if (/502|503|Service Unavailable|busy|starting up|timeout|timed out/i.test(s)) {
        return driveErrorText("drive-error-unavailable", "The server is temporarily busy. Try again shortly.");
    }
    if (/500|Internal Server Error/i.test(s)) {
        return driveErrorText("drive-error-server", "Something went wrong on the server.");
    }
    return s;
}

function showNotification(message, type) {
    const existing = document.querySelector(".drive-notification");
    if (existing) existing.remove();
    const notification = document.createElement("div");
    notification.className = "drive-notification notification-" + (type || "info");
    notification.textContent = message;
    notification.style.cssText = "position:fixed;bottom:20px;right:20px;padding:12px 20px;border-radius: var(--id-radius-sm);background:var(--id-surface-solid);color:var(--id-surface-solid);z-index:var(--z-system);animation:slideIn 0.3s ease;";
    if (type === "error") notification.style.background = "var(--id-danger-icon)";
    if (type === "success") notification.style.background = "var(--id-success)";
    if (type === "warning") notification.style.background = "var(--id-warn)";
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
            const result = String(reader.result || "");
            const comma = result.indexOf(",");
            resolve(comma === -1 ? result : result.slice(comma + 1));
        };
        reader.onerror = reject;
        reader.readAsDataURL(file);
    });
}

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

const LOCAL_BUCKET_PREFIX = "local:";

function localBucket(root) {
    return LOCAL_BUCKET_PREFIX + (root || "home");
}

function parseLocalBucket(bucket) {
    if (!bucket || bucket.indexOf(LOCAL_BUCKET_PREFIX) !== 0) return null;
    return bucket.slice(LOCAL_BUCKET_PREFIX.length) || "home";
}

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
