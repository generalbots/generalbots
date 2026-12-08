"use strict";

/* Server revisions come from botdrive (/api/files/versions/*); the dialog and
   the restore flow live in the shared module so the Drive app, the assistant
   inline view and the chat picker render the same history (#3291).
   Device-local revisions (editor auto-saves) are listed below the server ones. */

function driveVersionStorageKey(path, bucket) {
    return "gb_file_versions_" + (bucket || "") + "_" + path;
}

function readLocalVersions(path, bucket) {
    try {
        return gbStoreGet(driveVersionStorageKey(path, bucket), []);
    } catch (error) {
        if (window.gbLogError) gbLogError(error, "readLocalVersions");
        else console.error("readLocalVersions", error);
        return [];
    }
}

function showVersionHistory(path, name) {
    var bucket = driveBucketForPath(path);
    var fileName = name || path.split("/").pop() || "file";
    var localVersions = readLocalVersions(path, bucket).map(function (version, index) {
        return {
            label: version.label || "",
            when: version.timestamp,
            size: version.size || 0,
            onRestore: function () { return restoreVersion(path, index, bucket); }
        };
    });
    window.GBDriveFileActions.driveApp().versions({
        path: path,
        name: fileName,
        returnFocus: document.activeElement,
        localVersions: localVersions
    });
}

/* Restores a revision kept in this browser (editor auto-save). Server
   revisions are restored by the shared dialog through /versions/restore. */
async function restoreVersion(path, index, bucket) {
    var targetBucket = bucket || driveBucketForPath(path);
    var entry = readLocalVersions(path, targetBucket)[index];
    if (!entry || !entry.content) {
        throw new Error("local version content is unavailable");
    }
    await apiRequest("/write", {
        method: "POST",
        body: JSON.stringify({ bucket: targetBucket, path: path, content: entry.content, scope: currentScope }),
    });
    showNotification(gbT("drive-version-restored", "Version restored"), "success");
    await loadFiles(currentPath, currentBucket);
}

function saveFileVersion(path, content, bucket) {
    var versionBucket = bucket || driveBucketForPath(path);
    var storageKey = driveVersionStorageKey(path, versionBucket);
    var versions = readLocalVersions(path, versionBucket);
    versions.unshift({ timestamp: Date.now(), size: content.length, content: content });
    if (versions.length > 20) versions = versions.slice(0, 20);
    try {
        localStorage.setItem(storageKey, JSON.stringify(versions));
    } catch (error) {
        if (window.gbLogError) gbLogError(error, "saveFileVersion");
        else console.error("saveFileVersion", error);
    }
}
