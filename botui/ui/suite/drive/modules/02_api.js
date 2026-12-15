"use strict";

function driveAuthHeaders(defaults) {
    return window.GBSessionCompat.headers(defaults);
}

async function apiRequest(endpoint, options = {}) {
    const url = API_BASE + endpoint;
    if (window.ApiClient) {
        try {
            return await window.ApiClient.request(url, options);
        } catch (err) {
            console.error("API Error [" + endpoint + "]:", err);
            throw err;
        }
    }
    const headers = new Headers(driveAuthHeaders({ "Content-Type": "application/json" }));
    new Headers(options.headers).forEach((value, key) => headers.set(key, value));
    try {
        const response = await fetch(url, { ...options, headers });
        if (!response.ok) {
            const error = await response.json().catch(() => ({ error: response.statusText }));
            const message = error.message || error.error || response.statusText || "Request failed";
            const failure = new Error("HTTP " + response.status + ": " + message);
            failure.status = response.status;
            failure.body = error;
            failure.response = response;
            throw failure;
        }
        return response.json();
    } catch (err) {
        console.error("API Error [" + endpoint + "]:", err);
        throw err;
    }
}

async function fetchUserInfo(mount) {
    if (window.__BOT_IS_PUBLIC__) {
        userInfo = { is_anonymous: true, name: "Local User", roles: ["user"] };
        isAdmin = false;
        return;
    }
    try {
        const res = await fetch("/api/auth/me", { headers: driveAuthHeaders() });
        if (res.ok) {
            const profile = await res.json();
            if (mount && !driveRootIsCurrent(mount)) return;
            userInfo = profile;
            isAdmin = userInfo.roles && userInfo.roles.some(function(r) { return r.toLowerCase() === "admin" || r.toLowerCase() === "superadmin"; });
        } else {
            if (mount && !driveRootIsCurrent(mount)) return;
            userInfo = { is_anonymous: true, name: "Guest", roles: [] };
            isAdmin = false;
        }
    } catch (e) {
        if (mount && !driveRootIsCurrent(mount)) return;
        console.warn("Failed to fetch user info:", e);
        userInfo = { is_anonymous: true, name: "Guest", roles: [] };
        isAdmin = false;
    }
}

async function retryWithBackoff() {
    if (retryCount >= MAX_RETRIES) {
        showNotification("Max retries reached. Please refresh the page.", "error");
        return;
    }
    const delay = RETRY_DELAYS[retryCount] || RETRY_DELAYS[RETRY_DELAYS.length - 1];
    retryCount++;
    const content = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (content) {
        content.innerHTML = '<div class="empty-state"><div class="spinner"></div><p>Retrying in ' + (delay / 1000) + 's... (attempt ' + retryCount + '/' + MAX_RETRIES + ')</p></div>';
    }
    await new Promise((resolve) => setTimeout(resolve, delay));
    await init();
}

async function downloadFile(path, bucket) {
    try {
        const fileName = path.split("/").pop() || "download";
        const headers = driveAuthHeaders({ "Content-Type": "application/json" });
        const res = await fetch(API_BASE + "/download-binary", {
            method: "POST",
            headers: headers,
            body: JSON.stringify({ bucket: bucket || getEffectiveBucket(), path: path, scope: currentScope })
        });
        if (!res.ok) throw new Error("HTTP " + res.status);
        const blob = await res.blob();
        if (window.GBShared && typeof window.GBShared.saveBlob === "function") {
            const saved = await window.GBShared.saveBlob(blob, fileName);
            if (!saved) showNotification("Downloaded " + fileName, "success");
        } else {
            const url = URL.createObjectURL(blob);
            const a = document.createElement("a");
            a.href = url;
            a.download = fileName;
            document.body.appendChild(a);
            a.click();
            document.body.removeChild(a);
            URL.revokeObjectURL(url);
            showNotification("Downloaded " + fileName, "success");
        }
    } catch (err) {
        showNotification("Download failed: " + err.message, "error");
    }
}

var PREVIEWABLE_EXT = [
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "avif", "svg",
    "mp4", "webm", "mov", "m4v", "mkv", "avi", "ogv",
    "mp3", "wav", "ogg", "oga", "m4a", "flac",
    "pdf",
    "txt", "md", "csv", "json", "xml", "log", "yml", "yaml", "toml",
    "js", "ts", "py", "rs", "go", "java", "c", "cpp", "h", "html", "css",
    "bas", "sql", "sh", "bat", "ini", "cfg", "conf",
    "docx", "doc", "odt", "rtf", "xlsx", "xls", "xlsb", "ods", "pptx", "ppt"
];

var OFFICE_PREVIEW_EXT = ["docx", "xlsx", "xls", "xlsb", "ods", "pptx"];

function getFileExt(path) {
    var name = (path || "").split("/").pop() || "";
    if (name.indexOf(".") === -1) return "";
    return name.split(".").pop().toLowerCase();
}

function isPreviewable(path) {
    return PREVIEWABLE_EXT.indexOf(getFileExt(path)) !== -1;
}

function officePreviewRefusalMessage(body) {
    var policy = window.GBArtifactClassification;
    var code = body && body.code;
    var message = policy && typeof policy.messageForCode === "function"
        ? policy.messageForCode(code) : null;
    return message || null;
}

function stampDriveClassification(path, classification) {
    if (!classification || !classification.level) return;
    var content = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (!content || !content.querySelectorAll) return;
    var rows = content.querySelectorAll(".file-card, .drive-file-item");
    for (var i = 0; i < rows.length; i++) {
        var row = rows[i];
        if (row.getAttribute("data-path") !== path) continue;
        row.setAttribute("data-classification", classification.level);
        if (classification.label) row.setAttribute("data-classification-label", classification.label);
        if (classification.watermark) row.setAttribute("data-watermark", classification.watermark);
        row.removeAttribute("data-artifact-classified");
    }
    var policy = window.GBArtifactClassification;
    if (policy && typeof policy.decorateThumbnails === "function") {
        policy.decorateThumbnails(content);
    }
}

async function previewFile(path, bucket) {
    try {
        var fileName = path.split("/").pop() || "preview";
        var ext = getFileExt(path);
        var previewBucket = bucket || getEffectiveBucket();
        const previewScope = currentScope;
        const mountGeneration = driveMountGeneration;
        showNotification("Loading preview...", "info");
        if (window.loadDriveFeature) await window.loadDriveFeature("preview");
        if (mountGeneration !== driveMountGeneration) return;
        if (OFFICE_PREVIEW_EXT.indexOf(ext) !== -1 && !parseLocalBucket(previewBucket)) {
            const office = await fetch(
                "/api/files/office-preview?bucket=" + encodeURIComponent(previewBucket) +
                "&path=" + encodeURIComponent(path),
                { headers: driveAuthHeaders() }
            );
            if (!office.ok) {
                var denial = await office.json().catch(function () { return null; });
                var refusal = new Error("HTTP " + office.status);
                refusal.body = denial;
                throw refusal;
            }
            const html = await office.text();
            if (mountGeneration === driveMountGeneration) {
                var officeClassification = window.GBArtifactClassification &&
                    typeof window.GBArtifactClassification.classificationFromHtml === "function"
                    ? window.GBArtifactClassification.classificationFromHtml(html) : null;
                if (officeClassification) stampDriveClassification(path, officeClassification);
                showOfficePreviewModal(fileName, html);
            }
            return;
        }
        const response = await fetch(API_BASE + "/download-inline", {
            method: "POST",
            headers: driveAuthHeaders({ "Content-Type": "application/json" }),
            body: JSON.stringify({ bucket: previewBucket, path: path, scope: previewScope }),
        });
        if (!response.ok) throw new Error("HTTP " + response.status);
        var policy = window.GBArtifactClassification;
        var classification = policy && typeof policy.readResponse === "function"
            ? policy.readResponse(response) : null;
        const blob = await response.blob();
        if (mountGeneration === driveMountGeneration) showPreviewModal(fileName, ext, blob, path, classification);
    } catch (err) {
        var refusalText = officePreviewRefusalMessage(err && err.body);
        if (refusalText) {
            showNotification(refusalText, "error");
            return;
        }
        if (typeof gbT === "function") showNotification(gbT("drive-preview-error", "Preview failed"), "error");
    }
}

function stampWindowBodyFileCtx(winId, ctx) {
    var body = document.getElementById("window-body-" + winId);
    if (body) {
        body.dataset.gbFileBucket = ctx.bucket;
        body.dataset.gbFilePath = ctx.path;
        body.dataset.gbFileScope = ctx.scope;
    }
}

function openDriveEditorWindow(winId, fileName, htmlUrl, bucket, path, scope, ctxMapName, afterInject) {
    var ctx = { bucket: bucket || "", path: path || "", scope: scope || "bot" };
    window.__GB_WINDOW_FILE_CTX = window.__GB_WINDOW_FILE_CTX || {};
    window.__GB_WINDOW_FILE_CTX[winId] = ctx;
    if (ctxMapName) {
        window[ctxMapName] = window[ctxMapName] || {};
        window[ctxMapName][winId] = ctx;
    }
    window.WindowManager.open(winId, fileName, "");
    stampWindowBodyFileCtx(winId, ctx);
    fetch(htmlUrl).then(function (r) { return r.text(); }).then(function (html) {
        window.WindowManager._injectBodyContent(winId, html);
        if (typeof afterInject === "function") afterInject();
    })
      .catch(function (fetchError) {
        window.gbLogError ? gbLogError(fetchError, "openDriveEditorWindow")
                            : console.error("if", fetchError);
      });
    return ctx;
}

async function openFile(path, bucket) {
    try {
        const resolvedBucket = bucket || getEffectiveBucket();
        if (parseLocalBucket(resolvedBucket)) {
            previewFile(path, resolvedBucket);
            return;
        }
        const response = await apiRequest("/open", {
            method: "POST",
            body: JSON.stringify({ bucket: resolvedBucket, path: path, scope: currentScope }),
        });
        const { app, url } = response;
        if (app === "sheets" && window.WindowManager) {
            const fileName = path.split("/").pop() || "Spreadsheet";
            const ts = Date.now();
            var winId = "sheet-" + ts;
            var qs = url.split('?')[1] || '';
            window.__SHEET_DATA_MAP = window.__SHEET_DATA_MAP || {};
            window.__SHEET_DATA_MAP[winId] = { urlParams: qs, fileName: fileName };
            try {
                var sheetResp = await fetch('/api/sheet/load-from-drive', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ bucket: resolvedBucket, path: path })
                });
                if (sheetResp.ok) {
                    var sheetData = await sheetResp.json();
                    window.__SHEET_DATA_MAP[winId].loadedSheet = sheetData;
                    window.__SHEET_DATA_MAP[winId].boot = Promise.resolve();
                } else {
                    window.__SHEET_DATA_MAP[winId].loadError =
                        'Could not open ' + fileName + ' from Drive (HTTP ' + sheetResp.status + ').';
                    window.__SHEET_DATA_MAP[winId].requestedBucket = resolvedBucket;
                    window.__SHEET_DATA_MAP[winId].requestedPath = path;
                    window.__SHEET_DATA_MAP[winId].boot = Promise.resolve();
                }
            } catch(e) {
                console.warn('Pre-load sheet failed:', e);
                window.__SHEET_DATA_MAP[winId].loadError =
                    'Could not open ' + fileName + ' from Drive (' + (e && e.message ? e.message : 'network error') + ').';
                window.__SHEET_DATA_MAP[winId].requestedBucket = resolvedBucket;
                window.__SHEET_DATA_MAP[winId].requestedPath = path;
                window.__SHEET_DATA_MAP[winId].boot = Promise.resolve();
            }
            window.WindowManager.open(winId, fileName, "");
            var cleanUrl = url.split('?')[0];
            fetch(cleanUrl).then(function (r) { return r.text(); }).then(function (html) {
                var body = document.getElementById("window-body-" + winId);
                if (body) window.WindowManager._injectBodyContent(winId, html);
            })
              .catch(function (fetchError) {
                window.gbLogError ? gbLogError(fetchError, "openFile")
                                    : console.error("if", fetchError);
              });
            return;
        }
        if (app === "docs" && window.WindowManager) {
            window.WindowManager.openDeepLink("docs", { file: path, bucket: resolvedBucket || "" });
            return;
        }
        if (app === "slides" && window.WindowManager) {
            window.WindowManager.openDeepLink("slides", { file: path, bucket: resolvedBucket || "" });
            return;
        }
        if (app === "designer" && window.WindowManager) {
            var fileName = path.split("/").pop() || "Script";
            openDriveEditorWindow("designer-" + Date.now(), fileName,
                "/suite/designer.html", resolvedBucket, path, currentScope, null);
            return;
        }
        if (app === "canvas" && window.WindowManager) {
            var fileName = path.split("/").pop() || "Canvas";
            openDriveEditorWindow("canvas-" + Date.now(), fileName,
                "/suite/canvas/canvas.html", resolvedBucket, path, currentScope, "__CANVAS_FILE_CTX");
            return;
        }
        if (app === "photo-editor" && window.WindowManager) {
            var fileName = path.split("/").pop() || "Photo";
            var winId = "photo-editor-" + Date.now();
            openDriveEditorWindow(winId, fileName,
                "/suite/photos/photos-editor.html", resolvedBucket, path, currentScope,
                "__PHOTO_FILE_CTX", function () {
                    if (window.GBPhotoEditor && typeof window.GBPhotoEditor.init === "function") {
                        window.GBPhotoEditor.init(winId);
                    }
                });
            return;
        }
        if (app === "editor" && window.WindowManager) {
            var fileName = path.split("/").pop() || "Untitled";
            var winId = "editor-" + Date.now();
            openDriveEditorWindow(winId, fileName,
                "/suite/editor.html", resolvedBucket, path, currentScope, "__EDITOR_FILE_CTX");
            window.__EDITOR_BOOTS = window.__EDITOR_BOOTS || {};
            window.__EDITOR_BOOTS[winId] = Promise.resolve();
            return;
        }
        previewFile(path, resolvedBucket);
        window.history.pushState({}, "", "/#" + app + "?bucket=" + encodeURIComponent(resolvedBucket || "") + "&path=" + encodeURIComponent(path));
    } catch (err) {
        console.error("Failed to open file:", err);
        showNotification("Failed to open file: " + err.message, "error");
    }
}
