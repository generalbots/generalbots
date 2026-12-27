"use strict";


var clipboardFileBuckets = {};

function copyToClipboard(path, bucket) {
    clipboardFiles = [path];
    clipboardFileBuckets = {};
    clipboardFileBuckets[path] = bucket || driveBucketForPath(path);
    clipboardOperation = "copy";
    showNotification(driveT("drive-copied-to-clipboard", "Copied to clipboard"), "info");
}

function cutToClipboard(path, bucket) {
    clipboardFiles = [path];
    clipboardFileBuckets = {};
    clipboardFileBuckets[path] = bucket || driveBucketForPath(path);
    clipboardOperation = "cut";
    showNotification(driveT("drive-cut-to-clipboard", "Cut to clipboard"), "info");
}

function copySelected() {
    clipboardFiles = Array.from(selectedFiles);
    clipboardFileBuckets = {};
    clipboardFiles.forEach(function (path) {
        clipboardFileBuckets[path] = driveBucketForPath(path);
    });
    clipboardOperation = "copy";
    showNotification(driveT("drive-clipboard-copied", "Copied {count} item(s)", { count: clipboardFiles.length }), "info");
}

function cutSelected() {
    clipboardFiles = Array.from(selectedFiles);
    clipboardFileBuckets = {};
    clipboardFiles.forEach(function (path) {
        clipboardFileBuckets[path] = driveBucketForPath(path);
    });
    clipboardOperation = "cut";
    showNotification(driveT("drive-clipboard-cut", "Cut {count} item(s)", { count: clipboardFiles.length }), "info");
}

async function pasteFiles() {
    if (clipboardFiles.length === 0) return;
    const operation = clipboardOperation;
    var processed = 0;
    var failures = [];
    for (const sourcePath of clipboardFiles) {
        const fileName = sourcePath.split("/").pop();
        const destPath = currentPath ? currentPath + "/" + fileName : fileName;
        try {
            const endpoint = operation === "copy" ? "/copy" : "/move";
            const sourceBucket = clipboardFileBuckets[sourcePath] || driveBucketForPath(sourcePath);
            await apiRequest(endpoint, {
                method: "POST",
                body: JSON.stringify({
                    source_bucket: sourceBucket,
                    source_path: sourcePath,
                    dest_bucket: currentBucket || getEffectiveBucket() || sourceBucket,
                    dest_path: destPath,
                    scope: currentScope,
                }),
            });
            processed++;
        } catch (err) {
            failures.push(sourcePath);
            console.error("Failed to " + operation + " " + sourcePath + ":", err);
        }
    }
    if (operation === "cut") { clipboardFiles = []; clipboardFileBuckets = {}; clipboardOperation = null; }
    if (failures.length) {
        showNotification(
            (operation === "copy"
                ? driveT("drive-clipboard-copied", "Copied {count} item(s)", { count: processed })
                : driveT("drive-clipboard-moved", "Moved {count} item(s)", { count: processed }))
                + "; " + driveT("drive-clipboard-paste-failed", "{count} item(s) failed and were kept for retry", { count: failures.length }),
            "warning"
        );
    } else {
        showNotification(operation === "copy"
            ? driveT("drive-clipboard-copied", "Copied {count} item(s)", { count: processed })
            : driveT("drive-clipboard-moved", "Moved {count} item(s)", { count: processed }), "success");
    }
    loadFiles(currentPath, currentBucket);
}

async function restoreTrash(id) {
    try {
        await apiRequest("/trash/restore", {
            method: "POST",
            body: JSON.stringify({ id: id, scope: currentScope }),
        });
        showNotification(driveT("drive-item-restored", "Item restored"), "success");
        loadTrashFiles();
    } catch (err) {
        showNotification(driveT("drive-restore-failed", "Restore failed: {error}", { error: humanizeError(err.message) }), "error");
    }
}

async function emptyTrash() {
    var ok = await new Promise(function (resolve) {
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            try {
                window.GBModal.confirm(driveT("drive-permanently-delete-all-items-in-trash-this-canno", "Permanently delete all items in trash? This cannot be undone."), driveT("drive-confirm-title", "Confirm"), function () { resolve(true); }, function () { resolve(false); });
                return;
            } catch (e) {   }
        }
        resolve(false);
    });
    if (!ok) return;
    try {
        const result = await apiRequest("/trash/empty", { method: "POST", body: JSON.stringify({ scope: currentScope }) });
        if (result && result.failed) {
            showNotification(driveT("drive-empty-trash-failed", "Empty trash failed: {error}", { error: String(result.failed) }), "warning");
        } else {
            showNotification(driveT("drive-trash-emptied", "Trash emptied"), "success");
        }
        loadTrashFiles();
    } catch (err) {
        showNotification(driveT("drive-empty-trash-failed", "Empty trash failed: {error}", { error: humanizeError(err.message) }), "error");
    }
}

window.restoreTrash = restoreTrash;
window.emptyTrash = emptyTrash;
