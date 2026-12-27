"use strict";


function driveSkeleton(host) {
    if (host && window.gbStates) window.gbStates.skeleton(host, "list");
    else if (host) host.innerHTML = '<div class="loading-state" role="status" aria-live="polite" aria-busy="true"><div class="spinner" aria-hidden="true"></div></div>';
}

function driveEmpty(host, spec) {
    if (!host) return;
    if (window.gbStates) {
        window.gbStates.empty(host, spec);
        return;
    }
    host.innerHTML = '<div class="empty-state" role="status" aria-live="polite"><h3></h3><p></p></div>';
    var h3 = host.querySelector("h3");
    var p = host.querySelector("p");
    if (h3) h3.textContent = gbT(spec.titleKey, spec.titleFallback);
    if (p) p.textContent = gbT(spec.descKey, spec.descFallback);
}

function driveError(host, retry) {
    if (!host) return;
    if (window.gbStates) {
        window.gbStates.error(host, {
            errorTitleKey: "drive-list-error-title",
            errorTitleFallback: "This list could not be loaded",
            errorDescKey: "drive-list-error-desc",
            errorDescFallback: "Drive did not answer in time. Check your connection and try again.",
            shape: "list",
            retry: retry,
        });
        return;
    }
    host.innerHTML = '<div class="empty-state" role="alert" aria-live="assertive"><h3></h3></div>';
    var h3 = host.querySelector("h3");
    if (h3) h3.textContent = gbT("drive-list-error-title", "This list could not be loaded");
}

async function loadStarredFiles() {
    const content = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (!content) return;
    driveSkeleton(content);
    try {
        const params = new URLSearchParams();
        params.set("scope", currentScope);
        const items = await apiRequest("/favorite?" + params.toString());
        if (!items || items.length === 0) {
            driveEmpty(content, {
                icon: "⭐",
                titleKey: "drive-starred-empty-title",
                titleFallback: "No starred files",
                descKey: "drive-starred-empty-desc",
                descFallback: "Star any file, or use its ⋮ menu, to keep it one click away.",
            });
            return;
        }
        var html = '<div class="file-list">';
        for (const item of items) {
            var name = item.path.split('/').pop() || item.path;
            html += '<div class="drive-file-item has-more" data-path="' + escapeHtml(item.path) + '" data-name="' + escapeHtml(name) + '" data-bucket="' + escapeHtml(item.bucket) + '" data-type="file"><div class="file-col file-name-col">' + getFileIcon(name) + '<span class="file-item-name" title="' + escapeHtml(name) + '">' + escapeHtml(name) + '</span></div><div class="file-col file-modified-col">' + escapeHtml(item.bucket) + '</div><div class="file-col file-size-col"></div><div class="file-col file-actions-col"><button type="button" class="btn-icon-sm star-btn active" data-star-path="' + escapeHtml(item.path) + '" data-star-bucket="' + escapeHtml(item.bucket) + '" data-starred="1" onclick="event.stopPropagation(); window.toggleStar(\'' + escapeJs(item.path) + '\', \'' + escapeJs(item.bucket) + '\', false)" title="' + escapeHtml(driveT("drive-unstar-action", "Unstar")) + '">&#9733;</button></div></div>';
        }
        html += '</div>';
        content.innerHTML = html;
        if (typeof bindFileEvents === "function") bindFileEvents();
    } catch (err) {
        driveError(content, loadStarredFiles);
    }
}

var _starredPaths = window._starredPaths = null;

function starredPathSet() {
    if (!_starredPaths) _starredPaths = window._starredPaths = {};
    return _starredPaths;
}

async function loadStarredPathSet() {
    try {
        var params = new URLSearchParams();
        params.set("scope", currentScope);
        var items = await apiRequest("/favorite?" + params.toString());
        _starredPaths = window._starredPaths = {};
        (items || []).forEach(function (item) { _starredPaths[item.path] = true; });
    } catch (err) {
        _starredPaths = window._starredPaths = _starredPaths || {};
    }
    refreshRowStars();
}

function refreshRowStars() {
    var stars = document.querySelectorAll(".star-btn[data-star-path]");
    Array.prototype.forEach.call(stars, function (btn) {
        var path = btn.getAttribute("data-star-path");
        var on = !!starredPathSet()[path] ||
            sessionStorage.getItem("drive-tab") === "starred";
        btn.classList.toggle("active", on);
        btn.textContent = on ? "\u2605" : "\u2606";
        btn.title = on
            ? driveT("drive-unstar-action", "Unstar")
            : driveT("drive-star-action", "Star");
        btn.setAttribute("data-starred", on ? "1" : "0");
    });
}

function toggleStarFromButton(btn) {
    if (!btn) return;
    var path = btn.getAttribute("data-star-path") || "";
    var bucket = btn.getAttribute("data-star-bucket") || "";
    var starred = btn.getAttribute("data-starred") === "1";
    return toggleStar(path, bucket, !starred);
}

function isStarredDriveView() {
    var active = document.querySelector(".drive-nav-item.active");
    var view = active && (active.dataset.view || active.dataset.filter);
    return view === "starred" || view === "favorite";
}

async function toggleStar(path, bucket, starred) {
    try {
        await apiRequest("/favorite/toggle", {
            method: "POST",
            body: JSON.stringify({
                bucket: bucket || getEffectiveBucket(),
                path: path,
                starred: starred !== false,
                scope: currentScope,
            }),
        });
        var set = starredPathSet();
        if (starred === false) delete set[path];
        else set[path] = true;
        window._starredPaths = set;
        refreshRowStars();
        showNotification(starred === false
            ? driveT("drive-star-removed", "Removed from starred")
            : driveT("drive-star-added", "Added to starred"), "success");
        if (sessionStorage.getItem("drive-tab") === "starred") loadStarredFiles();
    } catch (err) {
        showNotification(driveT("drive-star-failed", "Star failed: {error}", { error: humanizeError(err.message) }), "error");
    }
}
window.toggleStar = toggleStar;

async function loadSharedFiles() {
    const content = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (!content) return;
    driveSkeleton(content);
    try {
        const params = new URLSearchParams();
        params.set("scope", currentScope);
        const items = await apiRequest("/shared?" + params.toString());
        if (!items || items.length === 0) {
            driveEmpty(content, {
                icon: "users",
                titleKey: "drive-shared-empty-title",
                titleFallback: "No shared files",
                descKey: "drive-shared-empty-desc",
                descFallback: "Files shared with you appear here. Share one of yours to start a review.",
            });
            return;
        }
        var html = '<div class="file-list">';
        for (const item of items) {
            var name = item.path.split('/').pop() || item.path;
            html += '<div class="drive-file-item has-more" data-path="' + escapeHtml(item.path) + '" data-name="' + escapeHtml(name) + '" data-bucket="' + escapeHtml(item.bucket) + '" data-type="file"><div class="file-col file-name-col">' + getFileIcon(name) + '<span class="file-item-name" title="' + escapeHtml(name) + '">' + escapeHtml(name) + '</span></div><div class="file-col file-modified-col">' + escapeHtml(item.owner_id) + '</div><div class="file-col file-size-col">' + escapeHtml(item.permissions) + '</div><div class="file-col file-actions-col"></div></div>';
        }
        html += '</div>';
        content.innerHTML = html;
        if (typeof bindFileEvents === "function") bindFileEvents();
    } catch (err) {
        driveError(content, loadSharedFiles);
    }
}
