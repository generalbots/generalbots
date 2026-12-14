"use strict";

async function loadFiles(path, bucket) {
    if (path !== undefined) currentPath = path;
    if (bucket !== undefined) currentBucket = bucket;

    var generation = beginDriveListingRequest();

    const localRoot = parseLocalBucket(currentBucket);
    if (localRoot) {
        currentBackend = "local";
        currentLocalRoot = localRoot;
    } else {
        currentBackend = "otterio";
        await discoverBuckets();
        if (generation !== driveListingGeneration) return;
    }

    var target = currentDriveListingTarget(generation);

    const content = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (!content) return;
    content.innerHTML = '<div class="loading-state" role="status" aria-live="polite" aria-busy="true"><div class="spinner" aria-hidden="true"></div><p data-i18n="drive-state-loading-files"></p></div>';
    updateBreadcrumb();

    try {
        // #3730 — always ask for one bounded page of immediate children.
        resetDrivePageState();
        const params = driveListPageParams({
            backend: currentBackend,
            bucket: getEffectiveBucket(),
            path: currentPath,
            scope: currentScope,
            localRoot: currentLocalRoot,
        });

        var files = null;
        var nextCursor = null;
        if (currentBackend !== "local" && typeof takeDriveProbeListing === "function") {
            var probe = takeDriveProbeListing(getEffectiveBucket(), currentPath, currentScope);
            if (probe) {
                files = probe.items;
                nextCursor = probe.nextCursor;
            }
        }
        if (!files) {
            var payload = await apiRequest("/list?" + params.toString());
            var page = drivePagePayload(payload);
            files = page.items;
            nextCursor = page.nextCursor;
        }

        if (!isDriveListingCurrent(target)) return;
        drivePageState.items = files.slice();
        drivePageState.nextCursor = nextCursor;
        if (currentBackend !== "local" && window.DriveOfflineSync) DriveOfflineSync.cacheFileListing(getEffectiveBucket(), currentPath, files);
        renderFiles(files, { hasMore: !!nextCursor });
    } catch (err) {
        if (!isDriveListingCurrent(target)) return;
        var msg = err.message || '';
        if (msg.indexOf('NoSuchBucket') !== -1 || msg.indexOf('bucket does not exist') !== -1) {
            content.innerHTML = '<div class="empty-state" role="status" aria-live="polite"><svg width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="#94a3b8" stroke-width="1.5" aria-hidden="true"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"></path></svg><h3 style="color:var(--id-muted);" data-i18n="drive-state-welcome-to-your-drive"></h3><p style="color:var(--id-muted);">Drag files here or click Upload to get started.</p></div>';
        } else if (currentBackend === "local") {
            content.innerHTML = '<div class="empty-state" role="alert" aria-live="assertive"><h3 data-i18n="drive-state-could-not-read-this-folder"></h3><p>' + escapeHtml(humanizeError(msg)) + '</p><button class="btn-primary" onclick="DriveModule.loadFiles(\'' + escapeJs(currentPath || "") + '\', \'' + escapeJs(localBucket(currentLocalRoot)) + '\')">Try again</button></div>';
        } else {
            var retryLabel = typeof gbT === "function" ? gbT("action-retry", "Retry") : "Retry";
            var failureHtml = '<div class="empty-state" role="alert" aria-live="assertive"><h3 data-i18n="drive-state-could-not-load-files"></h3><p>' + escapeHtml(humanizeError(msg)) + '</p><button class="btn-primary" onclick="DriveModule.loadFiles()">' + escapeHtml(retryLabel) + '</button></div>';
            if (window.DriveOfflineSync) {
                DriveOfflineSync.getCachedListing(getEffectiveBucket(), currentPath).then(function (cached) {
                    if (!isDriveListingCurrent(target)) return;
                    if (cached && cached.files) {
                        renderFiles(cached.files);
                        showNotification("Showing cached files (offline)", "info");
                    } else {
                        content.innerHTML = failureHtml;
                    }
                }).catch(function () {
                    if (isDriveListingCurrent(target)) content.innerHTML = failureHtml;
                });
                return;
            }
            content.innerHTML = failureHtml;
        }
    }
}

async function loadStorageInfo() {
    const btn = document.getElementById("storage-refresh");
    const usedEl = document.getElementById("storage-used");
    if (btn) {
        btn.disabled = true;
        btn.classList.add("spinning");
    }
    if (usedEl) usedEl.textContent = gbT("drive-refreshing-storage", "Refreshing storage...");
    try {
        const quota = await apiRequest("/quota");
        const fillEl = document.getElementById("storage-fill");
        const detailEl = document.getElementById("storage-detail");
        if (usedEl) usedEl.textContent = formatFileSize(quota.used_bytes) + " of " + formatFileSize(quota.total_bytes);
        if (fillEl) fillEl.style.width = (quota.percentage_used || 0) + "%";
        if (detailEl) detailEl.textContent = formatFileSize(quota.available_bytes) + " available";
    } catch (err) {
        console.error("Failed to load storage info:", err);
        if (usedEl) usedEl.textContent = gbT("drive-storage-usage-unavailable", "Storage usage unavailable");
    } finally {
        if (btn) {
            btn.disabled = false;
            btn.classList.remove("spinning");
        }
    }
}

function uploadFailureReason(err) {
    if (!err) return "unknown error";
    var detail = (err.body && (err.body.message || err.body.error)) || err.message || "request failed";
    return err.status ? "HTTP " + err.status + ": " + detail : detail;
}

var DRIVE_UPLOAD_BODY_MAX = 100 * 1024 * 1024;

function overDriveUploadLimit(file, filePath) {
    if (!file) return false;
    var path = filePath || ((currentPath ? currentPath + "/" : "") + (file.name || ""));
    return Math.ceil(file.size / 3) * 4 + path.length * 4 + 1024 > DRIVE_UPLOAD_BODY_MAX;
}

function ensureUploadFailureStyles() {
    if (document.getElementById("gb-drive-upload-failures-css")) return;
    var link = document.createElement("link");
    link.id = "gb-drive-upload-failures-css";
    link.rel = "stylesheet";
    link.href = "/suite/drive/styles/upload-failures.css";
    (document.head || document.documentElement).appendChild(link);
}

async function uploadFiles(files) {
    var total = files.length;
    var uploaded = 0;
    var failed = 0;
    var failedFiles = [];
    var failures = [];  
    var progressEl = showUploadProgress(total);
    for (var fi = 0; fi < files.length; fi++) {
        var originalFile = files[fi];
        var fileName = (originalFile && originalFile.name) || "file";
        if (overDriveUploadLimit(originalFile)) {
            failed++;
            failedFiles.push(originalFile);
            failures.push({ name: fileName, reason: formatFileSize(originalFile.size) + " " +
                gbT("drive-file-too-big", "exceeds the 75 MB per-file Drive limit") });
            updateUploadProgress(progressEl, fi, total, fileName);
            continue;
        }
        var file = originalFile;
        try {
            if (typeof window.compressImageForUpload === "function") {
                file = await window.compressImageForUpload(originalFile);
            } else if (typeof compressImageForUpload === "function") {
                file = await compressImageForUpload(originalFile);
            }
        } catch (_) {
            file = originalFile;
        }
        updateUploadProgress(progressEl, fi, total, (file && file.name) || originalFile.name);
        try {
            const content = await readFileAsBase64(file);
            var bucket = getEffectiveBucket();
            var filePath = currentPath ? currentPath + "/" + file.name : file.name;
            var queueId = bucket + ":" + filePath;
            if (typeof gbcQueueRemember === "function") await gbcQueueRemember({
                id: queueId, bucket: bucket, path: filePath, name: file.name,
                size: file.size, content: content, scope: currentScope, at: Date.now(),
            });
            await apiRequest("/write", { method: "POST", body: JSON.stringify({
                bucket: bucket, path: filePath, content: content, scope: currentScope,
            }) });
            if (typeof gbcQueueForget === "function") await gbcQueueForget(queueId);
            uploaded++;
        } catch (err) {
            console.error("Upload error for " + (file && file.name ? file.name : originalFile.name) + ":", err);
            failed++;
            failedFiles.push(originalFile);
            failures.push({ name: fileName, reason: uploadFailureReason(err) });
        }
    }
    if (failed === 0) {
        hideUploadProgress(progressEl);
        showNotification("Uploaded " + uploaded + " file(s)", "success");
    } else {
        showUploadFailures(progressEl, uploaded, total, failures, failedFiles);
        showNotification(gbT("drive-upload-summary-failed", "{done} uploaded, {failed} failed",
            { done: uploaded, failed: failed }), "warning");
    }
    loadFiles(currentPath, currentBucket);
}

function showUploadFailures(progressEl, uploaded, total, failures, failedFiles) {
    if (!progressEl) return;
    ensureUploadFailureStyles();
    progressEl.classList.add("is-error");
    progressEl.setAttribute("role", "alert");
    progressEl.setAttribute("aria-live", "assertive");

    var label = document.getElementById("gb-upload-label");
    if (label) {
        label.removeAttribute("data-i18n");
        label.textContent = gbT("drive-upload-not-completed", "Upload not completed");
    }
    var detail = document.getElementById("gb-upload-detail");
    if (detail) detail.textContent = uploaded + " / " + total;

    var lines = failures.map(function (f) {
        return '<div class="gb-upload-reason"><span class="gb-upload-reason-name">' +
            escapeHtml(f.name || "file") + "</span>" + escapeHtml(f.reason || "") + "</div>";
    }).join("");
    if (lines && label) label.insertAdjacentHTML("afterend", '<div class="gb-upload-reasons">' + lines + "</div>");
    var close = document.createElement("button");
    close.type = "button";
    close.className = "gb-upload-close";
    close.setAttribute("aria-label", gbT("drive-close", "Close"));
    close.innerHTML = (window.GBIcons ? window.GBIcons.html("close", 16) : "");
    close.addEventListener("click", function () {
        if (progressEl && progressEl.parentNode) progressEl.remove();
    });
    progressEl.appendChild(close);
    var retry = document.createElement("button");
    retry.type = "button";
    retry.className = "gb-upload-retry";
    retry.textContent = gbT("drive-retry-failed", "Retry failed");
    retry.addEventListener("click", function () {
        if (progressEl && progressEl.parentNode) progressEl.remove();
        uploadFiles(failedFiles.slice());
    });
    progressEl.appendChild(retry);

    setTimeout(function () {
        if (progressEl && progressEl.parentNode) progressEl.remove();
    }, 15000);
}

function showUploadProgress(total) {
    var el = document.getElementById("gb-upload-progress");
    if (el) el.remove();
    el = document.createElement("div");
    el.id = "gb-upload-progress";
    el.setAttribute("role", "status");
    el.setAttribute("aria-live", "off");
    el.setAttribute("aria-atomic", "true");
    el.style.cssText = "position:fixed;bottom:24px;right:24px;background:var(--id-surface-solid);border:1px solid #334155;border-radius: var(--id-radius-sm);padding:14px 18px;min-width:280px;z-index:var(--z-system);box-shadow:0 8px 24px color-mix(in srgb, var(--id-overlay) 40%, transparent);";
    el.innerHTML = '<div style="color:var(--id-muted);font-size: var(--id-text-xs);margin-bottom:8px;" id="gb-upload-label" data-i18n="drive-state-preparing-upload"></div>'
        + '<div style="background:var(--id-paper);border-radius: var(--id-radius-sm);height:6px;overflow:hidden;"><div id="gb-upload-bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="0" style="height:100%;background:var(--id-accent);border-radius: var(--id-radius-sm);width:0%;transition:width 0.3s;"></div></div>'
        + '<div style="color:var(--id-muted);font-size: var(--id-text-xs);margin-top:6px;" id="gb-upload-detail">0 / ' + total + '</div>';
    document.body.appendChild(el);
    return el;
}

function updateUploadProgress(el, current, total, fileName) {
    if (!el) return;
    var pct = Math.round(((current) / total) * 100);
    var bar = document.getElementById("gb-upload-bar");
    var label = document.getElementById("gb-upload-label");
    var detail = document.getElementById("gb-upload-detail");
    if (bar) {
        bar.style.width = pct + "%";
        bar.setAttribute("aria-valuenow", String(pct));
        bar.setAttribute("aria-valuetext", current + " of " + total);
    }
    if (label) label.textContent = gbT("drive-str-uploading", "Uploading ") + (fileName.length > 30 ? fileName.substring(0, 27) + "..." : fileName);
    if (detail) detail.textContent = current + " / " + total;
}

function hideUploadProgress(el) {
    if (!el) return;
    var bar = document.getElementById("gb-upload-bar");
    if (bar) bar.style.width = "100%";
    var label = document.getElementById("gb-upload-label");
    if (label) label.textContent = gbT("drive-upload-complete", "Upload complete");
    setTimeout(function () { if (el.parentNode) el.remove(); }, 2000);
}

async function createFolder() {
    var doCreate = async function (name) {
        if (!name || !String(name).trim()) return;
        try {
            await apiRequest("/createFolder", {
                method: "POST",
                body: JSON.stringify({
                    bucket: getEffectiveBucket(),
                    path: currentPath,
                    name: String(name).trim(),
                    scope: currentScope,
                }),
            });
            showNotification('Folder "' + name + '" created', "success");
            loadFiles(currentPath, currentBucket);
        } catch (err) {
            showNotification("Failed to create folder: " + err.message, "error");
        }
    };
    var wm = window.WindowManager;
    if (wm && wm.promptFloating) {
        wm.promptFloating("New folder", "Enter folder name:", "", function (name) {
            doCreate(name);
        });
        return;
    }
    if (window.GBModal && typeof window.GBModal.prompt === "function") {
        window.GBModal.prompt("Enter folder name:", "", "New folder", function (name) {
            doCreate(name);
        });
        return;
    }
    return;
}

async function fetchRecentEntries() {
    var scopes = ["bot", "user"];
    var entries = [];
    var seen = {};
    for (var i = 0; i < scopes.length; i++) {
        var scope = scopes[i];
        var params = new URLSearchParams();
        params.set("scope", scope);
        if (currentBucket) params.set("bucket", getEffectiveBucket());
        try {
            var files = await apiRequest("/recent?" + params.toString());
            (files || []).forEach(function (file) {
                var path = file.path || file.name || "";
                if (!path) return;
                var key = ((file.bucket || currentBucket || "") + "|" + path).toLowerCase();
                if (seen[key]) return;
                seen[key] = true;
                entries.push({
                    is_dir: !!file.is_dir,
                    name: file.name || path.split("/").pop(),
                    path: path,
                    size: file.size || 0,
                    modified: file.modified,
                    is_kb: !!file.is_kb,
                    is_public: !!file.is_public,
                    bucket: file.bucket || null,
                    scope: scope,
                });
            });
        } catch (err) {
            if (window.console) console.warn("drive: recent " + scope + " unavailable", err);
        }
    }
    entries.sort(function (a, b) {
        var am = a.modified ? Date.parse(a.modified) : 0;
        var bm = b.modified ? Date.parse(b.modified) : 0;
        return bm - am;
    });
    return entries;
}

async function loadRecentFiles() {
    const content = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (!content) return;
    content.innerHTML = '<div class="loading-state" role="status" aria-live="polite" aria-busy="true"><div class="spinner" aria-hidden="true"></div><p data-i18n="drive-state-loading"></p></div>';
    var entries = await fetchRecentEntries();
    if (!entries.length) {
        content.innerHTML = '<div class="empty-state" role="status" aria-live="polite"><h3 data-i18n="drive-state-no-recent-files"></h3><p>Files you open or upload show up here, from every Drive location.</p></div>';
        return;
    }
    renderFiles(entries);
}

window.fetchRecentEntries = fetchRecentEntries;



async function loadTrashFiles() {
    const content = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (!content) return;
    content.innerHTML = '<div class="loading-state" role="status" aria-live="polite" aria-busy="true"><div class="spinner" aria-hidden="true"></div><p data-i18n="drive-state-loading"></p></div>';
    try {
        const params = new URLSearchParams();
        params.set("scope", currentScope);
        const items = await apiRequest("/trash?" + params.toString());
        if (!items || items.length === 0) {
            content.innerHTML = '<div class="empty-state" role="status" aria-live="polite"><h3 data-i18n="drive-state-trash-is-empty"></h3></div>';
            return;
        }
        var html = '<div style="margin-bottom:12px"><button class="btn-danger" onclick="window.emptyTrash()">Empty Trash</button></div><div class="file-list">';
        for (const item of items) {
            var name = item.original_path ? item.original_path.split('/').pop() || item.path : item.path;
            var expires = item.expires_at ? new Date(item.expires_at) : null;
            var daysLeft = expires && isFinite(expires.getTime())
                ? Math.ceil((expires.getTime() - Date.now()) / 86400000)
                : null;
            var retention = daysLeft === null
                ? ""
                : (daysLeft > 0 ? " · " + daysLeft + " day(s) left" : " · purge due");
            var folderTag = item.is_dir ? " (folder)" : "";
            html += '<div class="drive-file-item" data-trash-id="' + escapeHtml(item.id) + '"><div class="file-col file-name-col">' + getFileIcon(name) + '<span>' + escapeHtml(name) + folderTag + '</span></div><div class="file-col file-modified-col">Deleted ' + escapeHtml(item.deleted_at) + retention + '</div><div class="file-col file-size-col">' + formatFileSize(item.size) + '</div><div class="file-col file-actions-col"><button class="btn-primary" onclick="window.restoreTrash(\'' + escapeJs(item.id) + '\')">&#8617; Restore</button></div></div>';
        }
        html += '</div>';
        content.innerHTML = html;
    } catch (err) {
        content.innerHTML = '<div class="empty-state" role="status" aria-live="polite"><h3 data-i18n="drive-state-trash-is-empty"></h3></div>';
    }
}

async function searchFiles(query, allBuckets) {
    const content = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (!content) return;
    const everywhere = allBuckets !== false;
    const request = beginDriveSearchRequest(query, everywhere);
    content.innerHTML = '<div class="loading-state" role="status" aria-live="polite" aria-busy="true"><div class="spinner" aria-hidden="true"></div><p>Searching ' + (everywhere ? 'every folder and bucket' : 'this folder') + '...</p></div>';
    try {
        const params = new URLSearchParams();
        params.set("query", request.query);
        params.set("all_buckets", request.allBuckets ? "true" : "false");
        params.set("content", "true");
        if (request.backend === "local") {
            params.set("backend", "local");
            params.set("root", currentLocalRoot || "home");
        } else {
            if (request.bucket) params.set("bucket", request.bucket);
            params.set("scope", request.scope);
        }
        const files = await apiRequest("/search?" + params.toString());
        if (!isDriveSearchCurrent(request)) return;
        if (!files || files.length === 0) {
            content.innerHTML = '<div class="empty-state" role="status" aria-live="polite"><svg width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="#94a3b8" stroke-width="1.5" aria-hidden="true"><circle cx="11" cy="11" r="8"></circle><line x1="21" y1="21" x2="16.65" y2="16.65"></line></svg><h3>No matches for "' + escapeHtml(request.query) + '"</h3><p>Search covers file names and the text inside text, PDF, DOCX and XLSX files.</p><button class="btn-primary" onclick="DriveModule.loadFiles()">Back to files</button></div>';
            return;
        }
        renderFiles(files);
        showNotification("Found " + files.length + " result(s)", "success");
    } catch (err) {
        if (!isDriveSearchCurrent(request)) return;
        content.innerHTML = '<div class="empty-state" role="alert" aria-live="assertive"><h3 data-i18n="drive-state-search-unavailable"></h3><p>' + escapeHtml(humanizeError(err.message)) + '</p><button class="btn-primary" onclick="DriveModule.loadFiles()">Back to files</button></div>';
    }
}
