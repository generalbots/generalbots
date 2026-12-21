"use strict";

function applyDesktopOnlyTabs() {
    var display = isDesktopLocal() ? "flex" : "none";
    ["tab-home", "tab-external"].forEach(function (tabId) {
        var tab = document.getElementById(tabId);
        if (tab) tab.style.display = display;
    });
}
document.addEventListener("gb-product-config", applyDesktopOnlyTabs);

function driveRootElement() {
    var root = document.getElementById("drive-app");
    if (root) return root;
    if (typeof document.querySelector === "function") {
        return document.querySelector('[data-gb-app="explorer"], .drive-container');
    }
    return null;
}

function driveRootIsCurrent(mount) {
    if (!mount || mount.generation !== driveMountGeneration) return false;
    if (mount.root !== driveMountRoot) return false;
    return typeof mount.root.isConnected === "boolean" ? mount.root.isConnected : true;
}

/*
 * #3760 — every window body is a separate mount. Closing Drive removes the
 * old body; reopening injects a new one while the scripts stay loaded. A new
 * root must not inherit the previous path/bucket or an outstanding request.
 */
function beginDriveMount() {
    var root = driveRootElement();
    if (!root) return null;
    if (driveMountRoot === root) return null;
    driveMountRoot = root;
    driveMountGeneration += 1;
    if (typeof resetDriveDiscovery === "function") resetDriveDiscovery();
    currentBucket = "";
    currentGborgBucket = null;
    currentGborgBranch = null;
    currentBackend = "otterio";
    currentPath = "";
    selectedFiles.clear();
    sharedCache = [];
    if (typeof beginDriveListingRequest === "function") beginDriveListingRequest();
    return { generation: driveMountGeneration, root: root };
}

function disposeDriveMount() {
    if (!driveMountRoot && driveMountGeneration === 0) return;
    driveMountRoot = null;
    driveMountGeneration += 1;
    if (typeof resetDriveDiscovery === "function") resetDriveDiscovery();
    if (typeof beginDriveListingRequest === "function") beginDriveListingRequest();
}

function mountDriveIfNeeded() {
    var root = driveRootElement();
    if (!root) {
        if (driveMountRoot) disposeDriveMount();
        return null;
    }
    if (driveMountRoot === root) return null;
    if (driveMountRoot) disposeDriveMount();
    return init();
}

function scheduleDriveMount() {
    try {
        var pending = mountDriveIfNeeded();
        if (pending && typeof pending.catch === "function") {
            pending.catch(function (e) { console.error("[drive] mount failed:", e); });
        }
    } catch (e) {
        console.error("[drive] mount failed:", e);
    }
}

function watchDriveLifecycle() {
    if (window.__gbDriveLifecycleWatched) return;
    window.__gbDriveLifecycleWatched = true;
    document.addEventListener("gb-window-close", function (event) {
        var id = event && event.detail && event.detail.id;
        if (!id) return;
        if (id === "drive" || String(id).indexOf("drive-") === 0) disposeDriveMount();
    });
    document.addEventListener("gb-window-changed", function (event) {
        var detail = event && event.detail;
        if (!detail || detail.action !== "open") return;
        var id = String(detail.id || "");
        if (id !== "drive" && id.indexOf("drive-") !== 0) return;
        if (typeof setTimeout === "function") setTimeout(scheduleDriveMount, 0);
        else scheduleDriveMount();
    });
    if (typeof MutationObserver === "function" && document.body) {
        new MutationObserver(scheduleDriveMount).observe(document.body, { childList: true, subtree: true });
    }
}

function bindDriveControls() {
    applyDesktopOnlyTabs();
    bindTopTabs();
    bindNavigation();
    bindViewToggle();
    bindDragAndDrop();
    /* The move binder keeps one document-level drag handler per desktop but
       its drop target must point at the current window body. */
    if (window.DriveMove) window.DriveMove.bound = false;
    bindDriveMove();
    bindContextMenu();
    /* Document-level shortcuts are global: binding them once per desktop
       stops a reopened window from running Delete/Copy twice. */
    if (!driveKeyboardShortcutsBound) {
        driveKeyboardShortcutsBound = true;
        bindKeyboardShortcuts();
    }
    bindUploadButton();
    bindOpenSelectedButton();
    bindNewFolderButton();
    bindSearchInput();
    bindRefreshBotsBtn();
    bindBotSearchInput();
    bindNewBotBtn();
    if (window.DriveExternal && DriveExternal.bind) DriveExternal.bind();
}

function initialDriveTab() {
    var savedTab = sessionStorage.getItem("drive-tab") || TAB_BRANCHDRIVE;
    if (["bots", "root", "desktop", "external"].indexOf(savedTab) !== -1) {
        savedTab = TAB_BRANCHDRIVE;
        sessionStorage.setItem("drive-tab", savedTab);
    }
    if (savedTab === TAB_HOME && !isDesktopLocal()) {
        savedTab = TAB_MYFILES;
        sessionStorage.setItem("drive-tab", savedTab);
    }
    return savedTab;
}

async function loadDriveInitialView(mount, savedTab, navigationId) {
    /*
     * #3760 — resolve the bucket before any tab builds its path. The tab
     * helpers build their path first and only then call discoverBuckets, so a
     * freshly reset mount would otherwise list the bare bucket root.
     */
    if (savedTab !== TAB_HOME && savedTab !== TAB_BRANCHDRIVE && !currentBucket) {
        await discoverBuckets();
    }
    if (!driveRootIsCurrent(mount) || navigationId !== driveListingGeneration) return;
    switch (savedTab) {
        case TAB_BRANCHDRIVE:
            await loadBranchDriveTab();
            break;
        case TAB_HOME:
            await loadHomeTab();
            break;
        case TAB_SHARED:
            await loadSharedTab();
            break;
        case TAB_PUBLIC:
            await loadPublicTab();
            break;
        case TAB_MYFILES:
            await loadMyFilesTab();
            break;
        case "conversations":
            await loadConversationFilesTab();
            break;
        case "attachments":
            await loadChatAttachmentsTab();
            break;
        case TAB_BOTS:
            await loadBotsTab();
            break;
        case TAB_ROOT:
            if (isAdmin) await loadRootTab();
            else await loadBranchDriveTab();
            break;
        case TAB_EXTERNAL:
            if (window.DriveExternal && DriveExternal.handleCallbackParams) {
                DriveExternal.handleCallbackParams();
            }
            await loadExternalTab();
            break;
        default:
            await loadMyFilesTab();
            break;
    }
    if (!driveRootIsCurrent(mount)) return;
    loadStorageInfo();
    loadStarredPathSet();
}

let driveControlsRoot = null;

async function init() {
    /*
     * An explicit init() (for example the Retry button's retryWithBackoff)
     * is a fresh attempt on the same live root. The automatic mount watcher
     * never reaches this path twice because it checks the root first.
     */
    var liveRoot = driveRootElement();
    if (liveRoot && driveMountRoot === liveRoot) disposeDriveMount();
    var mount = beginDriveMount();
    if (!mount) return;
    if (window.GBMailFollowup && typeof window.GBMailFollowup.onReady === "function") {
        window.GBMailFollowup.onReady("drive", showMailFollowupReview);
    }
    const content = mount.root.querySelector("#drive-content");
    if (content) showDriveListingLoading(content);
    currentTab = initialDriveTab();
    const savedTab = currentTab;
    const navigationId = driveListingGeneration;
    // Rebinding controls on an explicit retry would duplicate click handlers.
    if (liveRoot !== driveControlsRoot) {
        driveControlsRoot = liveRoot;
        bindDriveControls();
    }

    try {
        await fetchUserInfo(mount);
    } catch (e) {
        console.warn("[drive] user lookup failed; continuing with the cached user:", e);
    }
    if (!driveRootIsCurrent(mount)) return;
    const rootTab = mount.root.querySelector("#tab-root");
    if (rootTab) rootTab.style.display = isAdmin ? "flex" : "none";
    if (navigationId !== driveListingGeneration) return;
    try {
        await loadDriveInitialView(mount, savedTab, navigationId);
    } finally {
        if (content && navigationId === driveListingGeneration) content.removeAttribute("aria-busy");
    }
}

function confirmDriveMailCopy(payload, card) {
    if (window.GBMailFollowup && window.GBMailFollowup.removeReview) window.GBMailFollowup.removeReview(card);
    var title = String((payload && payload.title) || "Follow-up from email");
    var safeName = title.replace(/[^a-zA-Z0-9._ -]/g, "").trim().slice(0, 80) || "Follow-up from email";
    var fileName = "Follow-up - " + safeName + ".txt";
    var text = window.GBMailFollowup && typeof window.GBMailFollowup.contextDescription === "function"
        ? window.GBMailFollowup.contextDescription(payload)
        : title + "\nThread: " + String((payload && payload.fromMail) || "");
    var bytes = new TextEncoder().encode(text);
    var binary = "";
    for (var i = 0; i < bytes.length; i += 1) binary += String.fromCharCode(bytes[i]);
    var encoded = btoa(binary);
    var path = currentPath ? currentPath.replace(/\/$/, "") + "/" + fileName : fileName;
    var status = card ? card.querySelector("[data-mail-followup-status]") : null;
    if (status) status.textContent = gbT("mail-followup-drive-saving", "Saving copy to Drive...");
    return apiRequest("/write", {
        method: "POST",
        body: JSON.stringify({ bucket: getEffectiveBucket(), path: path, content: encoded, scope: currentScope })
    }).then(function () {
        if (card && card.parentNode) card.parentNode.removeChild(card);
        showNotification(gbT("mail-followup-drive-created", "Copy saved to Drive."), "success");
        return loadFiles(currentPath, currentBucket);
    }).catch(function (error) {
        if (status) status.textContent = gbT("mail-followup-failed", "The follow-up could not be prepared. Try again.") + " " + (error && error.message ? error.message : "");
    });
}

function showMailFollowupReview(payload) {
    if (!payload || !payload.fromMail) return;
    var root = driveRootElement();
    if (!root) { setTimeout(function () { showMailFollowupReview(payload); }, 200); return; }
    var old = root.querySelector(".gb-drive-mail-followup");
    if (old) old.remove();
    var card = document.createElement("div");
    card.className = "gb-drive-mail-followup";
    card.style.cssText = "margin:12px;padding:12px;border:1px solid var(--id-line, var(--id-border, #cbd5e1));border-radius:var(--id-radius-sm, 8px);background:var(--id-surface-solid, transparent);color:var(--id-ink, inherit);";
    if (window.GBMailFollowup && typeof window.GBMailFollowup.reviewBanner === "function") {
        card.appendChild(window.GBMailFollowup.reviewBanner(payload, "drive"));
    }
    var status = document.createElement("p");
    status.className = "mail-followup-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.setAttribute("data-mail-followup-status", "1");
    var actions = document.createElement("div");
    actions.className = "mail-followup-actions";
    actions.style.cssText = "display:flex;gap:8px;margin-top:8px;";
    var cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "btn-secondary";
    cancel.textContent = gbT("action-cancel", "Cancel");
    cancel.addEventListener("click", function () { if (card.parentNode) card.parentNode.removeChild(card); });
    var confirm = document.createElement("button");
    confirm.type = "button";
    confirm.className = "btn-primary";
    confirm.textContent = gbT("mail-followup-confirm-copy", "Confirm copy");
    confirm.addEventListener("click", function () {
        confirm.disabled = true;
        confirmDriveMailCopy(payload, card).then(function () { confirm.disabled = false; });
    });
    actions.appendChild(cancel);
    actions.appendChild(confirm);
    card.appendChild(actions);
    card.appendChild(status);
    root.insertBefore(card, root.firstChild);
}

function consumeDriveMailFollowupOnce() {
    if (!window.GBMailFollowup || !driveRootElement()) return;
    var pending = typeof window.GBMailFollowup.consume === "function" ? window.GBMailFollowup.consume("drive") : null;
    if (pending) showMailFollowupReview(pending);
}
if (!window.__gbDriveMailFollowupBound) {
    window.__gbDriveMailFollowupBound = true;
    document.addEventListener("gb:mail-followup", function (event) {
        var detail = event && event.detail || {};
        if (String(detail.app || "") === "drive" && detail.payload) {
            setTimeout(function () { showMailFollowupReview(detail.payload); }, 0);
        }
    });
}

window.DriveModule = {
    selectedFiles: selectedFiles,
    init: init,
    mountDriveApp: mountDriveIfNeeded,
    checkDriveMount: mountDriveIfNeeded,
    unmountDriveApp: disposeDriveMount,
    getRecentFileNames: getRecentFileNames,
    loadFiles: loadFiles,
    loadMoreFiles: loadMoreFiles,
    loadBotConfigs: loadBotConfigs,
    loadStorageInfo: loadStorageInfo,
    discoverBuckets: discoverBuckets,
    retryWithBackoff: retryWithBackoff,
    toggleSelection: toggleSelection,
    selectAll: selectAll,
    clearSelection: clearSelection,
    downloadFile: downloadFile,
    useInChat: useInChat,
    downloadSelected: downloadSelected,
    openSelectedFile: openSelectedFile,
    previewFile: previewFile,
    toggleStar: toggleStar,
    toggleStarFromButton: toggleStarFromButton,
    refreshRowStars: refreshRowStars,
    shareFile: shareFile,
    shareFolder: shareFolder,
    createShareLinkNow: createShareLinkNow,
    revokeShareLinkFromModal: revokeShareLinkFromModal,
    shareWithRecipient: shareWithRecipient,
    sendShareEmail: sendShareEmail,
    loadShareEmailSenders: loadShareEmailSenders,
    exportPaths: exportPaths,
    copyShareLink: copyShareLink,
    revokeShareLink: revokeShareLink,
    copyLink: copyLink,
    duplicateItem: duplicateItem,
    copyPathToClipboard: copyPathToClipboard,
    pasteInto: pasteInto,
    askAIOnFile: askAIOnFile,
    openComments: openComments,
    openMicrosoftProjectFromDrive: openMicrosoftProjectFromDrive,
    restoreTrash: restoreTrash,
    emptyTrash: emptyTrash,
    showVersionHistory: showVersionHistory,
    restoreVersion: restoreVersion,
    saveFileVersion: saveFileVersion,
    openFile: openFile,
    deleteItem: deleteItem,
    deleteSelected: deleteSelected,
    renameItem: renameItem,
    moveSelected: moveSelected,
    moveItem: moveItem,
    getCurrentPath: function () { return currentPath; },
    getCurrentBucket: function () { return currentBucket; },
    getCurrentScope: function () { return currentScope; },
    getEffectiveBucket: getEffectiveBucket,
    createFolder: createFolder,
    copyToClipboard: copyToClipboard,
    cutToClipboard: cutToClipboard,
    copySelected: copySelected,
    cutSelected: cutSelected,
    pasteFiles: pasteFiles,
    showContextMenuFor: showContextMenuFor,
    navigateUp: navigateUp,
    openSharedFile: openSharedFile,
    loadBranchDriveTab: loadBranchDriveTab,
    loadSharedTab: loadSharedTab,
    loadPublicTab: loadPublicTab,
    loadMyFilesTab: loadMyFilesTab,
    loadHomeTab: loadHomeTab,
    loadBotsTab: loadBotsTab,
    loadRootTab: loadRootTab,
    loadExternalTab: loadExternalTab,
    loadConversationFilesTab: loadConversationFilesTab,
    loadChatAttachmentsTab: loadChatAttachmentsTab,
};

var __deepParams = window.__gbAppParams__ || {};
var __deepPath = __deepParams.path;
var __deepBucket = __deepParams.bucket;
var __deepScope = String(__deepParams.scope || "").toLowerCase();
if (__deepPath) {
    var __origInit = init;
    init = async function () {
        await __origInit();
        if (__deepScope === "bot") currentScope = "bot";
        if (__deepBucket) {
            currentBucket = __deepBucket;
            if (String(__deepBucket).indexOf(".gborg") > 0) {
                currentGborgBucket = __deepBucket;
                currentGborgBranch = String(__deepBucket).replace(".gborg", "");
            } else {
                currentGborgBucket = __deepBucket.indexOf(".gbai") > 0 ? null : currentGborgBucket;
                if (!currentGborgBucket) currentGborgBranch = null;
            }
            if (typeof updateBucketSelector === "function") updateBucketSelector();
        }
        function showDeepLinkNotFound(reason) {
            var contentEl = document.getElementById("drive-content") || document.getElementById("file-grid");
            if (!contentEl) return;
            var detail = reason ? "<p>" + escapeHtml(humanizeError(reason)) + "</p>" : "";
            contentEl.innerHTML = '<div class="empty-state"><svg width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="#94a3b8" stroke-width="1.5"><circle cx="11" cy="11" r="8"></circle><line x1="21" y1="21" x2="16.65" y2="16.65"></line></svg><h3>' + (typeof window.gbT === "function" ? window.gbT("drive-link-not-found", "Not found in the current Drive") : "Not found in the current Drive") + '</h3><p>' + (typeof window.gbT === "function" ? window.gbT("drive-link-unresolved", "The linked path could not be resolved.") : "The linked path could not be resolved.") + '</p>' + detail + '</div>';
        }
        try {
            await loadFiles(__deepPath, __deepBucket || undefined);
            var content = document.getElementById("drive-content") || document.getElementById("file-grid");
            if (content) {
                var h3 = content.querySelector(".empty-state h3");
                if (h3 && h3.textContent === "This folder is empty") {
                    showDeepLinkNotFound("");
                }
            }
        } catch (e) {
            showDeepLinkNotFound(e && e.message ? e.message : "");
        }
    };
}

function restartDriveApp() {
    disposeDriveMount();
    return init();
}
window.addEventListener("storage", function (e) {
    if (e.key === "gb-access-token" && e.newValue && !e.oldValue) {
        currentBucket = "";
        restartDriveApp();
    }
});
window.addEventListener("gb:auth:login", function () {
    currentBucket = "";
    restartDriveApp();
});

function __safeInit() {
    try {
        var pending = init();
        if (pending && typeof pending.catch === "function") {
            pending.catch(function (e) { console.error("[drive] init failed:", e); });
        }
    } catch (e) { console.error("[drive] init failed:", e); }
    if (typeof gbcQueueOfferRecovery === "function") {
        gbcQueueOfferRecovery().catch(function (e) { console.error("[drive] upload queue recovery failed:", e); });
    }
}
watchDriveLifecycle();
if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", __safeInit);
} else {
    __safeInit();
}
