"use strict";

"use strict";

function driveConfirmAction(msg, title) {
    return new Promise(function (resolve) {
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            try {
                window.GBModal.confirm(msg, title || driveT("drive-confirm-title", "Confirm"), function () { resolve(true); }, function () { resolve(false); });
                return;
            } catch (e) {   }
        }
        resolve(false);
    });
}

async function deleteItem(path, bucket) {
    const fileName = path.split("/").pop();
    var confirmText = driveT("drive-trash-confirm-file", 'Move "{name}" to Trash? It can be restored for 30 days.', { name: fileName });
    var ok = await driveConfirmAction(confirmText, driveT("drive-confirm-title", "Confirm"));
    if (!ok) return;
    try {
        await apiRequest("/trash/move", {
            method: "POST",
            body: JSON.stringify({ bucket: bucket || driveBucketForPath(path), path: path, scope: currentScope }),
        });
        showNotification(driveT("drive-moved-to-trash", "Moved to Trash"), "success");
        selectedFiles.delete(path);
        loadFiles(currentPath, currentBucket);
    } catch (err) {
        showNotification(driveT("drive-delete-failed", "Delete failed: {error}", { error: humanizeError(err.message) }), "error");
    }
}

function groupPathsByBucket(paths) {
    var groups = {};
    (paths || []).forEach(function (path) {
        var bucket = driveBucketForPath(path) || getEffectiveBucket() || "";
        if (!groups[bucket]) groups[bucket] = [];
        groups[bucket].push(path);
    });
    return groups;
}

async function downloadSelected() {
    if (selectedFiles.size === 0) return;
    var paths = [];
    var folders = [];
    Array.from(selectedFiles).forEach(function (p) {
        var el = document.querySelector('[data-path="' + CSS.escape(p) + '"]');
        if (el && el.dataset.type === "folder") folders.push(p);
        else paths.push(p);
    });
    if (paths.length === 0 && folders.length === 0) {
        showNotification(driveT("drive-select-download-first", "Select files or a folder to download"), "warning");
        return;
    }
    var folderGroups = groupPathsByBucket(folders);
    var fileGroups = groupPathsByBucket(paths);
    var buckets = Object.keys(folderGroups);
    Object.keys(fileGroups).forEach(function (bucket) {
        if (buckets.indexOf(bucket) === -1) buckets.push(bucket);
    });
    var failures = [];
    for (var bi = 0; bi < buckets.length; bi++) {
        var bucket = buckets[bi];
        try {
            var bucketFolders = folderGroups[bucket] || [];
            for (var i = 0; i < bucketFolders.length; i++) {
                await exportPaths([], bucketFolders[i], bucket);
            }
            var bucketFiles = fileGroups[bucket] || [];
            if (bucketFiles.length) await exportPaths(bucketFiles, null, bucket);
        } catch (err) {
            failures.push((bucket || "default bucket") + ": " + err.message);
        }
    }
    if (failures.length) {
        showNotification(driveT("drive-export-failed", "Export failed for {errors}", { errors: failures.join("; ") }), "warning");
    }
}

async function exportPaths(paths, folder, bucket) {
    showNotification(folder
        ? driveT("drive-building-archive-for", "Building archive for {name}...", { name: folder })
        : driveT("drive-building-archive", "Building archive..."), "info");
    var res = await fetch(API_BASE + "/export", {
        method: "POST",
        headers: driveAuthHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({
            bucket: bucket || getEffectiveBucket(),
            scope: currentScope,
            paths: paths || [],
            folder: folder || null,
        }),
    });
    if (!res.ok) {
        var detail = await res.json().catch(function () { return {}; });
        throw new Error(detail.error || ("HTTP " + res.status));
    }
    var blob = await res.blob();
    var archiveName = folder ? folder.split("/").pop() + ".zip" : "general-bots-export.zip";
    if (window.GBShared && typeof window.GBShared.saveBlob === "function") {
        var saved = await window.GBShared.saveBlob(blob, archiveName);
        if (!saved) showNotification(driveT("drive-archive-downloaded", "Archive downloaded"), "success");
    } else {
        var url = URL.createObjectURL(blob);
        var link = document.createElement("a");
        link.href = url;
        link.download = archiveName;
        document.body.appendChild(link);
        link.click();
        link.remove();
        setTimeout(function () { URL.revokeObjectURL(url); }, 5000);
        showNotification(driveT("drive-archive-downloaded", "Archive downloaded"), "success");
    }
}

async function deleteSelected() {
    if (selectedFiles.size === 0) return;
    const count = selectedFiles.size;
    var confirmText = driveT("drive-trash-confirm-many", "Move {count} item(s) to Trash? They can be restored for 30 days.", { count: count });
    var ok = await driveConfirmAction(confirmText, driveT("drive-confirm-title", "Confirm"));
    if (!ok) return;
    var deleted = 0;
    for (const path of selectedFiles) {
        try {
            await apiRequest("/trash/move", {
                method: "POST",
                body: JSON.stringify({ bucket: driveBucketForPath(path), path: path, scope: currentScope }),
            });
            deleted++;
        } catch (err) {
            console.error("Failed to trash " + path + ":", err);
        }
    }
    showNotification(driveT("drive-trash-moved-summary", "Moved {moved} of {total} item(s) to Trash", { moved: deleted, total: count }), deleted === count ? "success" : "warning");
    clearSelection();
    loadFiles(currentPath, currentBucket);
}

async function renameItem(path, bucket) {
    const oldName = path.split("/").pop();
    var newName = null;
    if (window.GBModal && typeof window.GBModal.prompt === "function") {
        newName = await new Promise(function (resolve) {
            try {
                window.GBModal.prompt(driveT("drive-rename-prompt", "Enter new name:"), oldName, driveT("drive-rename", "Rename"), function (val) { resolve(val); });
            } catch (e) { resolve(null); }
        });
    }
    if (!newName || newName === oldName || !String(newName).trim()) return;
    const parentPath = path.substring(0, path.lastIndexOf("/"));
    const newPath = parentPath ? parentPath + "/" + String(newName).trim() : String(newName).trim();
    try {
        var sourceBucket = bucket || driveBucketForPath(path);
        await apiRequest("/move", {
            method: "POST",
            body: JSON.stringify({
                source_bucket: sourceBucket,
                source_path: path,
                dest_bucket: currentBucket || sourceBucket,
                dest_path: newPath,
                scope: currentScope,
            }),
        });
        showNotification(driveT("drive-renamed-to", 'Renamed to "{name}"', { name: newName }), "success");
        loadFiles(currentPath, currentBucket);
    } catch (err) {
        showNotification(driveT("drive-rename-failed", "Rename failed: {error}", { error: humanizeError(err.message) }), "error");
    }
}
