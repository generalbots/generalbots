"use strict";

function applyDesktopOnlyTabs() {
    var display = isDesktopLocal() ? "flex" : "none";
    ["tab-home", "tab-external"].forEach(function (tabId) {
        var tab = document.getElementById(tabId);
        if (tab) tab.style.display = display;
    });
}
document.addEventListener("gb-product-config", applyDesktopOnlyTabs);

async function init() {
    applyDesktopOnlyTabs();
    bindTopTabs();
    bindNavigation();
    bindViewToggle();
    bindDragAndDrop();
    bindDriveMove();
    bindContextMenu();
    bindKeyboardShortcuts();
    bindUploadButton();
    bindOpenSelectedButton();
    bindNewFolderButton();
    bindSearchInput();
    bindRefreshBotsBtn();
    bindBotSearchInput();
    bindNewBotBtn();
    if (window.DriveExternal && DriveExternal.bind) DriveExternal.bind();

    try {
        await fetchUserInfo();
    } catch (e) {
        console.warn("[drive] user lookup failed; continuing with the cached user:", e);
    }

    var rootTab = document.getElementById("tab-root");
    if (rootTab) rootTab.style.display = isAdmin ? "flex" : "none";


    var savedTab = sessionStorage.getItem("drive-tab") || TAB_BRANCHDRIVE;
    if (["bots", "root", "desktop", "external"].indexOf(savedTab) !== -1) {
        savedTab = TAB_BRANCHDRIVE;
        sessionStorage.setItem("drive-tab", savedTab);
    }
    if (savedTab === TAB_HOME && !isDesktopLocal()) {
        savedTab = TAB_MYFILES;
        sessionStorage.setItem("drive-tab", savedTab);
    }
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
    loadStorageInfo();
    loadStarredPathSet();
}

window.DriveModule = {
    selectedFiles: selectedFiles,
    init: init,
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

window.addEventListener("storage", function (e) {
    if (e.key === "gb-access-token" && e.newValue && !e.oldValue) {
        bucketLayoutResolved = false;
        currentBucket = "";
        fetchUserInfo().then(function () { init(); });
    }
});
window.addEventListener("gb:auth:login", function () {
    bucketLayoutResolved = false;
    currentBucket = "";
    fetchUserInfo().then(function () { init(); });
});

function __safeInit() {
    try { init(); } catch (e) { console.error("[drive] init failed:", e); }
    if (typeof gbcQueueOfferRecovery === "function") {
        gbcQueueOfferRecovery().catch(function (e) { console.error("[drive] upload queue recovery failed:", e); });
    }
}
if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", __safeInit);
} else {
    __safeInit();
}
