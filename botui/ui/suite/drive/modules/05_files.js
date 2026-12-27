"use strict";

let driveSelectionLocation = null;

function readDriveListingPage(payload) {
    if (!Array.isArray(payload) && !Array.isArray(payload && payload.items)) {
        throw new Error(typeof gbT === "function"
            ? gbT("drive-list-error-title", "This list could not be loaded") : "This list could not be loaded");
    }
    return drivePagePayload(payload);
}

function showDriveListingLoading(content) {
    content.setAttribute("aria-busy", "true");
    content.innerHTML = '<div class="loading-state" role="status" aria-live="polite"><div class="spinner" aria-hidden="true"></div><p data-i18n="drive-loading-files"></p></div>';
    content.querySelector("p").textContent = typeof gbT === "function"
        ? gbT("drive-loading-files", "Loading files...") : "Loading files...";
}

async function loadFiles(path, bucket, firstPage) {
    if (path !== undefined) currentPath = path;
    if (bucket !== undefined) currentBucket = bucket;

    const selectionLocation = [currentBucket || "", currentPath || "", currentScope || ""].join("\u0000");
    if (driveSelectionLocation !== selectionLocation) {
        selectedFiles.clear();
        if (typeof updateSelectionBar === "function") updateSelectionBar();
        driveSelectionLocation = selectionLocation;
    }

    const useFirstPage = firstPage && firstPage.navigationId === driveListingGeneration;
    var generation = beginDriveListingRequest();
    const content = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (!content) return;
    showDriveListingLoading(content);

    const localRoot = parseLocalBucket(currentBucket);
    if (localRoot) {
        currentBackend = "local";
        currentLocalRoot = localRoot;
    } else {
        currentBackend = "otterio";
        if (!currentBucket) await discoverBuckets();
        if (generation !== driveListingGeneration) return;
    }

    noteDriveUploadFolderSwitch();

    var target = currentDriveListingTarget(generation);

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

        const matchingPage = useFirstPage && target.backend === "otterio" &&
            firstPage.bucket === target.bucket && firstPage.path === target.path &&
            firstPage.scope === target.scope;
        const page = matchingPage ? firstPage.page :
            readDriveListingPage(await apiRequest("/list?" + params.toString()));
        const { items: files, nextCursor } = page;

        if (!isDriveListingCurrent(target)) return;
        drivePageState.items = files.slice();
        drivePageState.nextCursor = nextCursor;
        if (currentBackend !== "local" && window.DriveOfflineSync) DriveOfflineSync.cacheFileListing(getEffectiveBucket(), currentPath, files);
        renderFiles(files, { hasMore: !!nextCursor });
    } catch (err) {
        if (!isDriveListingCurrent(target)) return;
        var msg = err.message || '';
        if (currentTab !== TAB_BRANCHDRIVE &&
            (msg.indexOf('NoSuchBucket') !== -1 || msg.indexOf('bucket does not exist') !== -1)) {
            content.innerHTML = '<div class="empty-state" role="status" aria-live="polite"><svg width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="#94a3b8" stroke-width="1.5" aria-hidden="true"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"></path></svg><h3 style="color:var(--id-muted);" data-i18n="drive-state-welcome-to-your-drive"></h3><p style="color:var(--id-muted);">Drag files here or click Upload to get started.</p></div>';
        } else if (currentBackend === "local") {
            content.innerHTML = '<div class="empty-state" role="alert" aria-live="assertive"><h3 data-i18n="drive-state-could-not-read-this-folder"></h3><p>' + escapeHtml(humanizeError(msg)) + '</p><button class="btn-primary" onclick="DriveModule.loadFiles(\'' + escapeJs(currentPath || "") + '\', \'' + escapeJs(localBucket(currentLocalRoot)) + '\')">Try again</button></div>';
        } else {
            var retryLabel = typeof gbT === "function" ? gbT("action-retry", "Retry") : "Retry";
            var failureHtml = '<div class="empty-state" role="alert" aria-live="assertive"><h3 data-i18n="drive-state-could-not-load-files"></h3><p>' + escapeHtml(humanizeError(msg)) + '</p><button class="btn-primary" onclick="DriveModule.loadFiles()">' + escapeHtml(retryLabel) + '</button></div>';
            content.innerHTML = failureHtml;
            content.removeAttribute("aria-busy");
            if (window.DriveOfflineSync) {
                const cached = await DriveOfflineSync.getCachedListing(getEffectiveBucket(), currentPath).catch(function () { return null; });
                if (!isDriveListingCurrent(target)) return;
                if (cached && cached.files) {
                    renderFiles(cached.files);
                    showNotification("Showing cached files (offline)", "info");
                }
            }
        }
    } finally {
        if (generation === driveListingGeneration) content.removeAttribute("aria-busy");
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

/*
 * #3770 — an upload is a promise to one folder. Capture bucket/path/scope when
 * it starts, use that binding for every file and for Retry, and tell the
 * operator when a folder switch does not move the destination.
 */
function driveUploadTargetKey(target) {
    return [target && target.bucket, target && target.path, target && target.scope]
        .map(function (part) { return part || ""; })
        .join("\u0000");
}

function driveUploadTargetLabel(target) {
    return (target && (target.path || target.bucket)) || "";
}

function beginDriveUploadTarget(target) {
    if (typeof driveUploadTargets === "undefined") return;
    driveUploadTargets.push(target);
    driveUploadSwitchNoticeKey = "";
}

function endDriveUploadTarget(target) {
    if (typeof driveUploadTargets === "undefined") return;
    var index = driveUploadTargets.indexOf(target);
    if (index !== -1) driveUploadTargets.splice(index, 1);
    if (!driveUploadTargets.length) driveUploadSwitchNoticeKey = "";
}

function noteDriveUploadFolderSwitch() {
    if (typeof driveUploadTargets === "undefined" || !driveUploadTargets.length) return;
    var currentKey = driveUploadTargetKey({
        bucket: getEffectiveBucket(),
        path: currentPath,
        scope: currentScope,
    });
    var interested = driveUploadTargets.some(function (target) {
        return driveUploadTargetKey(target) === currentKey;
    });
    if (interested) {
        driveUploadSwitchNoticeKey = "";
        return;
    }
    if (currentKey === driveUploadSwitchNoticeKey) return;
    driveUploadSwitchNoticeKey = currentKey;
    var original = driveUploadTargets[0];
    showNotification(gbT(
        "drive-upload-target-fixed",
        "Upload continues to {path}. Switching folders does not change the destination.",
        { path: driveUploadTargetLabel(original) }
    ), "info");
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
        content.innerHTML = '<div class="empty-state" role="alert" aria-live="assertive"><h3 data-i18n="drive-state-could-not-load-files"></h3><p>' + escapeHtml(humanizeError(err.message)) + '</p></div>';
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
