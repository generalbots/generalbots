"use strict";


function buildPathBranchDrive() {
    if (currentGborgBranch) {
        if (currentBucket && currentBucket.indexOf('.gborg') > 0) {
            var botName = window.__INITIAL_BOT_NAME__ || currentGborgBranch;
            return currentGborgBranch + ".gbai/" + botName + ".gbdrive";
        }
        return currentGborgBranch + ".gbdrive";
    }
    if (currentBucket && currentBucket.indexOf('.gbai') > 0) {
        return currentBucket.replace('.gbai', '.gbdrive');
    }
    return "";
}

function buildPathShared() {
    if (!currentGborgBranch) return "";
    if (currentBucket && currentBucket.indexOf('.gborg') > 0) {
        return currentGborgBranch + ".gbai/shared.gbdrive";
    }
    return "shared.gbdrive";
}

function buildPathPublic() {
    if (!currentGborgBranch) return "";
    if (currentBucket && currentBucket.indexOf('.gborg') > 0) {
        return currentGborgBranch + ".gbai/public.gbdrive";
    }
    return "public.gbdrive";
}

function buildPathMyFiles() {
    if (!currentGborgBranch) return "";
    var login = (userInfo ? (userInfo.username || "unknown") : "unknown").toLowerCase();
    if (currentBucket && currentBucket.indexOf('.gborg') > 0) {
        return currentGborgBranch + ".gbai/users.gbdrive/" + login;
    }
    return "users.gbdrive/" + login;
}

function buildPathRoot() {
    if (!currentGborgBranch) return "";
    if (currentBucket && currentBucket.indexOf('.gborg') > 0) {
        return currentGborgBranch + ".gbai";
    }
    return "";
}

async function loadBranchDriveTab() {
    const navigationId = beginDriveListingRequest();
    const content = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (content) showDriveListingLoading(content);
    const firstPage = currentBucket ? null : await discoverBuckets(navigationId);
    if (navigationId !== driveListingGeneration) return;
    if (firstPage && firstPage.failed) {
        if (content) {
            const title = typeof gbT === "function" ? gbT("drive-list-error-title", "This list could not be loaded") : "This list could not be loaded";
            const detail = typeof gbT === "function" ? gbT("drive-list-error-desc", "Drive did not answer in time. Check your connection and try again.") : "Drive did not answer in time. Check your connection and try again.";
            const retry = typeof gbT === "function" ? gbT("action-retry", "Retry") : "Retry";
            content.removeAttribute("aria-busy");
            content.innerHTML = '<div class="empty-state" role="alert"><h3>' + escapeHtml(title) +
                '</h3><p>' + escapeHtml(detail) +
                '</p><button type="button" class="btn-primary" onclick="DriveModule.loadBranchDriveTab()">' +
                escapeHtml(retry) + '</button></div>';
        }
        return;
    }
    var path = buildPathBranchDrive();
    if (path) {
        currentPath = path;
        currentScope = "bot";
        await loadFiles(path, currentGborgBucket || currentBucket, firstPage);
    } else {
        currentPath = "";
        currentScope = "user";
        await loadFiles("", currentBucket);
    }
}

async function loadSharedTab() {
    const content = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (!content) return;
    content.innerHTML = '<div class="loading-state" role="status" aria-live="polite" aria-busy="true"><div class="spinner" aria-hidden="true"></div><p data-i18n="drive-state-loading-shared-items"></p></div>';
    try {
        const params = new URLSearchParams();
        params.set("scope", currentScope);
        const items = await apiRequest("/shared?" + params.toString());
        sharedCache = Array.isArray(items) ? items : [];
        renderSharedList(sharedCache);
    } catch (err) {
        content.innerHTML = '<div class="empty-state" role="alert" aria-live="assertive"><h3 data-i18n="drive-state-failed-to-load-shared-items"></h3></div>';
    }
}

async function loadPublicTab() {
    var path = buildPathPublic();
    if (!currentBucket) await discoverBuckets();
    if (path) {
        currentPath = path;
        currentScope = "bot";
        await loadFiles(path, currentGborgBucket || currentBucket);
    } else if (currentBucket) {
        currentScope = "user";
        await loadFiles("", currentBucket);
    }
}

async function loadMyFilesTab() {
    if (!currentBucket) await discoverBuckets();
    var path = buildPathMyFiles();
    if (path) {
        currentPath = path;
        currentScope = "bot";
        await loadFiles(path, currentGborgBucket || currentBucket);
    } else if (currentBucket) {
        currentScope = "user";
        await loadFiles("", currentBucket);
    }
}

async function loadHomeTab() {
    currentBackend = "local";
    currentLocalRoot = "home";
    currentScope = "user";
    currentPath = "";
    currentGborgBucket = null;
    currentGborgBranch = null;
    currentBucket = localBucket(currentLocalRoot);
    await loadFiles("", currentBucket);
}

async function loadRootTab() {
    var path = buildPathRoot();
    if (!currentBucket) await discoverBuckets();
    if (path && currentGborgBucket) {
        currentPath = path;
        currentScope = "bot";
        await loadFiles(path, currentGborgBucket);
    } else {
        showNotification(driveT("drive-root-requires-org", "Root tab requires an org (.gborg) bucket"), "warning");
    }
}

async function loadDesktopTab() {
    var path = buildPathDesktop();
    if (!currentBucket) await discoverBuckets();
    if (path) {
        currentPath = path;
        currentScope = "bot";
        await loadFiles(path, currentGborgBucket || currentBucket);
    } else if (currentBucket) {
        currentScope = "user";
        await loadFiles("", currentBucket);
    }
}

function buildPathDesktop() {
    var base = buildPathMyFiles();
    if (!base) return "";
    return base + "/Desktop";
}
