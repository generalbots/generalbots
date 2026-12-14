"use strict";
/* #3494 — move files with a destination preview, conflicts and undo.
 * Drag a row onto a folder (spring-open on hover) or use Move to… in the
 * selection bar/context menu. Only successful moves enter the undo history,
 * which survives list refreshes because it lives in this module. */

var DriveMove = {
    history: [],
    busy: false,
    springTimer: null,
    picker: null
};

function moveT(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    text = text == null ? "" : String(text);
    Object.keys(params || {}).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
}

function moveEsc(value) {
    return String(value == null ? "" : value)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;");
}

function moveRowFor(path) {
    try {
        return document.querySelector('[data-path="' + CSS.escape(path) + '"]');
    } catch (e) {
        return null;
    }
}

function moveIsFolder(path) {
    var row = moveRowFor(path);
    return !!row && row.dataset.type === "folder";
}

function moveBucket(path) {
    return driveBucketForPath(path) || getEffectiveBucket() || "";
}

function moveSelectedPaths() {
    if (selectedFiles && selectedFiles.size) return Array.from(selectedFiles);
    return [];
}

function moveBasename(path) {
    return String(path || "").split("/").filter(Boolean).pop() || "";
}

function moveJoin(folder, name) {
    return folder ? folder.replace(/\/+$/, "") + "/" + name : name;
}

function moveFolderOptions() {
    var options = { "": true };
    var paths = [currentPath || ""];
    (currentPath || "").split("/").filter(Boolean).forEach(function (part, index, all) {
        paths.push(all.slice(0, index + 1).join("/"));
    });
    document.querySelectorAll('[data-type="folder"][data-path]').forEach(function (row) {
        paths.push(row.dataset.path || "");
    });
    return paths.filter(function (path) {
        if (options[path]) return false;
        options[path] = true;
        return true;
    }).sort();
}

function moveCheckDescendants(paths, dest) {
    for (var i = 0; i < paths.length; i++) {
        if (moveIsFolder(paths[i]) && (dest === paths[i] || dest.indexOf(paths[i] + "/") === 0)) {
            return paths[i];
        }
    }
    return null;
}

function moveConflictNames(destPaths, listing) {
    var existing = {};
    (listing || []).forEach(function (file) {
        existing[file.name || moveBasename(file.path)] = true;
    });
    return destPaths.map(moveBasename).filter(function (name) { return !!existing[name]; });
}

async function moveStage(paths, destFolder, destBucket) {
    var dest = String(destFolder || "").replace(/\/+$/, "");
    var descendant = moveCheckDescendants(paths, dest);
    if (descendant) {
        return { error: moveT("drive-move-descendant", "Cannot move “{name}” into its own subfolder.", { name: moveBasename(descendant) }) };
    }
    var destPaths = paths.map(function (path) { return moveJoin(dest, moveBasename(path)); });
    var same = paths.every(function (path, index) { return destPaths[index] === path; });
    if (same) return { error: moveT("drive-move-same-folder", "Choose a different destination folder.") };
    var listing = null;
    var listingFailed = false;
    try {
        var params = new URLSearchParams();
        params.set("bucket", destBucket || getEffectiveBucket() || "");
        if (dest) params.set("path", dest);
        params.set("scope", currentScope);
        listing = await apiRequest("/list?" + params.toString());
    } catch (e) {
        listingFailed = true;
    }
    return {
        dest: dest,
        destBucket: destBucket || getEffectiveBucket(),
        destPaths: destPaths,
        conflicts: moveConflictNames(destPaths, listing),
        listingFailed: listingFailed,
        same: false
    };
}

async function moveExecute(paths, stage) {
    var results = { moved: [], failed: [] };
    for (var i = 0; i < paths.length; i++) {
        var source = paths[i];
        try {
            await apiRequest("/move", {
                method: "POST",
                body: JSON.stringify({
                    source_bucket: moveBucket(source),
                    source_path: source,
                    dest_bucket: stage.destBucket,
                    dest_path: stage.destPaths[i],
                    scope: currentScope
                })
            });
            results.moved.push({
                source_bucket: moveBucket(source),
                source_path: source,
                dest_bucket: stage.destBucket,
                dest_path: stage.destPaths[i],
                name: moveBasename(source)
            });
        } catch (err) {
            results.failed.push({ name: moveBasename(source), error: err.message || "move failed" });
        }
    }
    if (results.moved.length) {
        DriveMove.history.push({ at: Date.now(), moves: results.moved });
        if (DriveMove.history.length > 20) DriveMove.history.shift();
    }
    return results;
}

function moveRenderUndo() {
    var button = document.getElementById("driveUndoMove");
    if (!button) {
        button = document.createElement("button");
        button.type = "button";
        button.id = "driveUndoMove";
        button.className = "drive-undo-move";
        button.addEventListener("click", undoLastMove);
        document.body.appendChild(button);
    }
    var count = DriveMove.history.reduce(function (sum, batch) { return sum + batch.moves.length; }, 0);
    button.hidden = !count;
    button.textContent = moveT("drive-move-undo", "Undo move ({count})", { count: count });
    button.title = moveT("drive-move-undo-title", "Reverse the last successful move");
}

function moveRefresh() {
    moveRenderUndo();
    if (typeof loadFiles === "function") loadFiles(currentPath, currentBucket);
}

async function undoLastMove() {
    if (DriveMove.busy || !DriveMove.history.length) return;
    DriveMove.busy = true;
    var batch = DriveMove.history[DriveMove.history.length - 1];
    var remaining = [];
    var failed = 0;
    for (var i = batch.moves.length - 1; i >= 0; i--) {
        var item = batch.moves[i];
        try {
            await apiRequest("/move", {
                method: "POST",
                body: JSON.stringify({
                    source_bucket: item.dest_bucket,
                    source_path: item.dest_path,
                    dest_bucket: item.source_bucket,
                    dest_path: item.source_path,
                    scope: currentScope
                })
            });
        } catch (err) {
            failed += 1;
            remaining.unshift(item);
        }
    }
    if (remaining.length) batch.moves = remaining;
    else DriveMove.history.pop();
    DriveMove.busy = false;
    showNotification(failed
        ? moveT("drive-move-undo-partial", "Undo failed for {count} item(s).", { count: failed })
        : moveT("drive-move-undone", "Move undone."), failed ? "warning" : "success");
    moveRefresh();
}

function moveReport(stage, results, card) {
    var report = card.querySelector("[data-move-report]");
    if (!report) return;
    var html = '<p class="drive-move-summary" role="status" aria-live="polite">' +
        moveEsc(moveT("drive-move-complete", "Moved {moved} of {total} item(s) to {dest}.", {
            moved: results.moved.length,
            total: results.moved.length + results.failed.length,
            dest: stage.dest || "/"
        })) + "</p>";
    if (results.failed.length) {
        html += '<p class="drive-move-failures">' + moveEsc(moveT("drive-move-failed", "These items were not moved:")) + "</p><ul>";
        results.failed.forEach(function (failure) {
            html += "<li>" + moveEsc(failure.name) + " — " + moveEsc(failure.error) + "</li>";
        });
        html += "</ul>";
    }
    report.innerHTML = html;
    report.hidden = false;
}

function openMovePicker(paths) {
    var items = paths && paths.length ? paths : moveSelectedPaths();
    if (!items.length || DriveMove.busy) return;
    if (DriveMove.picker) DriveMove.picker.remove();
    var card = document.createElement("div");
    card.className = "drive-move-modal";
    card.setAttribute("role", "dialog");
    card.setAttribute("aria-modal", "true");
    card.setAttribute("aria-label", moveT("drive-move-title", "Move items"));
    var options = moveFolderOptions().map(function (path) {
        return '<option value="' + moveEsc(path) + '">' + moveEsc(path || "/") + "</option>";
    }).join("");
    card.innerHTML =
        '<div class="drive-move-box">' +
        '<header class="drive-move-head"><h3>' + moveEsc(moveT("drive-move-title", "Move items")) + "</h3>" +
        '<button type="button" class="drive-move-close" aria-label="' + moveEsc(moveT("action-close", "Close")) + '">&times;</button></header>' +
        '<p class="drive-move-count">' + moveEsc(moveT("drive-move-selected", "{count} item(s) selected", { count: items.length })) + "</p>" +
        '<label class="drive-move-field">' + moveEsc(moveT("drive-move-destination", "Destination folder")) +
        '<input type="text" data-move-dest value="' + moveEsc(currentPath || "") + '" list="driveMoveFolders" autocomplete="off">' +
        '<datalist id="driveMoveFolders">' + options + "</datalist></label>" +
        '<p class="drive-move-preview" data-move-preview role="status" aria-live="polite"></p>' +
        '<div class="drive-move-report" data-move-report hidden></div>' +
        '<footer class="drive-move-actions">' +
        '<button type="button" class="btn-secondary" data-move-cancel>' + moveEsc(moveT("action-cancel", "Cancel")) + "</button>" +
        '<button type="button" class="btn-primary" data-move-confirm>' + moveEsc(moveT("drive-move-confirm", "Move here")) + "</button>" +
        "</footer></div>";
    document.body.appendChild(card);
    DriveMove.picker = card;
    var input = card.querySelector("[data-move-dest]");
    var preview = card.querySelector("[data-move-preview]");
    var confirm = card.querySelector("[data-move-confirm]");
    var stage = null;
    var timer = null;

    function close() {
        clearTimeout(timer);
        card.remove();
        if (DriveMove.picker === card) DriveMove.picker = null;
    }

    async function refreshPreview() {
        preview.textContent = moveT("drive-move-checking", "Checking destination…");
        confirm.disabled = true;
        var bucket = currentBucket || getEffectiveBucket();
        stage = await moveStage(items, input.value, bucket);
        if (stage.error) {
            preview.textContent = stage.error;
            preview.dataset.state = "error";
            confirm.disabled = true;
            return;
        }
        preview.dataset.state = "";
        var text = moveT("drive-move-preview", "Move {count} item(s) to {dest}.", {
            count: items.length, dest: stage.dest || "/"
        });
        if (stage.conflicts.length) {
            text += " " + moveT("drive-move-conflicts", "{count} name conflict(s): {names}", {
                count: stage.conflicts.length, names: stage.conflicts.slice(0, 5).join(", ")
            });
        }
        if (stage.listingFailed) {
            text += " " + moveT("drive-move-conflicts-unknown", "Conflicts could not be checked.");
        }
        preview.textContent = text;
        confirm.disabled = false;
    }

    card.querySelector(".drive-move-close").addEventListener("click", close);
    card.querySelector("[data-move-cancel]").addEventListener("click", close);
    card.addEventListener("click", function (event) {
        if (event.target === card) close();
    });
    card.addEventListener("keydown", function (event) {
        if (event.key === "Escape") {
            event.preventDefault();
            close();
        }
    });
    input.addEventListener("input", function () {
        clearTimeout(timer);
        timer = setTimeout(refreshPreview, 300);
    });
    input.addEventListener("keydown", function (event) {
        if (event.key === "Enter" && !confirm.disabled) {
            event.preventDefault();
            confirm.click();
        }
    });
    confirm.addEventListener("click", async function () {
        if (!stage || stage.error || DriveMove.busy) return;
        DriveMove.busy = true;
        confirm.disabled = true;
        var results = await moveExecute(items, stage);
        DriveMove.busy = false;
        moveReport(stage, results, card);
        moveRenderUndo();
        if (typeof clearSelection === "function") clearSelection();
        if (!results.failed.length) {
            setTimeout(close, 500);
            moveRefresh();
        } else {
            confirm.disabled = false;
            showNotification(moveT("drive-move-partial", "Moved {moved} item(s); {failed} failed.", {
                moved: results.moved.length, failed: results.failed.length
            }), "warning");
        }
    });
    refreshPreview();
    input.focus();
    input.select();
}

function moveSelected() {
    openMovePicker(moveSelectedPaths());
}

function moveItem(path) {
    if (!path) return;
    var paths = selectedFiles && selectedFiles.has(path) ? Array.from(selectedFiles) : [path];
    openMovePicker(paths);
}

function bindDriveMove() {
    if (DriveMove.bound) return;
    DriveMove.bound = true;
    var container = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (!container) return;
    function decorate() {
        container.querySelectorAll(".file-card, .drive-file-item").forEach(function (row) {
            row.setAttribute("draggable", "true");
            if (row.dataset.type === "folder") row.dataset.moveDrop = "1";
        });
    }
    new MutationObserver(decorate).observe(container, { childList: true, subtree: true });
    decorate();
    document.addEventListener("dragstart", function (event) {
        var row = event.target.closest(".file-card, .drive-file-item");
        if (!row || !row.dataset.path) return;
        var paths = selectedFiles && selectedFiles.has(row.dataset.path)
            ? Array.from(selectedFiles) : [row.dataset.path];
        event.dataTransfer.setData("application/x-gb-drive-paths", JSON.stringify(paths));
        event.dataTransfer.effectAllowed = "move";
        row.classList.add("move-dragging");
    });
    document.addEventListener("dragend", function (event) {
        var row = event.target.closest(".file-card, .drive-file-item");
        if (row) row.classList.remove("move-dragging");
    });
    container.addEventListener("dragover", function (event) {
        var folder = event.target.closest('[data-type="folder"][data-path]');
        if (!folder || !event.dataTransfer.types.includes("application/x-gb-drive-paths")) return;
        event.preventDefault();
        event.stopPropagation();
        event.dataTransfer.dropEffect = "move";
        if (folder.dataset.moveOver === "1") return;
        folder.dataset.moveOver = "1";
        folder.classList.add("move-drop-target");
        clearTimeout(DriveMove.springTimer);
        DriveMove.springTimer = setTimeout(function () {
            if (folder.isConnected && folder.dataset.moveOver === "1") {
                loadFiles(folder.dataset.path, folder.dataset.bucket);
            }
        }, 700);
    });
    container.addEventListener("dragleave", function (event) {
        var folder = event.target.closest('[data-type="folder"][data-path]');
        if (!folder || folder.contains(event.relatedTarget)) return;
        folder.dataset.moveOver = "";
        folder.classList.remove("move-drop-target");
        clearTimeout(DriveMove.springTimer);
    });
    container.addEventListener("drop", function (event) {
        var folder = event.target.closest('[data-type="folder"][data-path]');
        if (!folder) return;
        var raw = event.dataTransfer.getData("application/x-gb-drive-paths");
        if (!raw) return;
        event.preventDefault();
        event.stopPropagation();
        folder.classList.remove("move-drop-target");
        clearTimeout(DriveMove.springTimer);
        var paths = [];
        try { paths = JSON.parse(raw) || []; } catch (e) { paths = []; }
        if (!paths.length) return;
        openMovePicker(paths);
    });
    moveRenderUndo();
}

window.DriveMove = DriveMove;
window.openMovePicker = openMovePicker;
window.undoLastMove = undoLastMove;
