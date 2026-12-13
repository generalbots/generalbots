// Tree moves for the Workspace app (#3550).
// Dragging is a convenience only: the server validates the cycle, keeps block
// content untouched, and returns an undo placement plus a 409 on a stale tree.
(function () {
    "use strict";

    var dragging = null;
    var undo = null;

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function editor() {
        return window.WorkspaceEditor || null;
    }

    function status(text) {
        var host = editor();
        if (host && host.status) host.status(text);
    }

    function refreshTree() {
        var host = editor();
        if (host && host.refreshTree) host.refreshTree();
    }

    function flushSave() {
        var host = editor();
        return host && host.flushSave ? host.flushSave() : Promise.resolve();
    }

    function tree() {
        return document.getElementById("page-tree");
    }

    function inTree(node) {
        var host = tree();
        return Boolean(host && node && host.contains(node));
    }

    function rowOf(node) {
        return node && node.closest ? node.closest(".page-row") : null;
    }

    function itemOf(node) {
        return node && node.closest ? node.closest(".page-item") : null;
    }

    function placement(row) {
        if (!row) return { parent_id: null, position: null };
        var parent = row.getAttribute("data-parent-id");
        var position = row.getAttribute("data-position");
        return {
            parent_id: parent || null,
            position: position === null ? null : Number(position),
        };
    }

    function setUndo(next) {
        undo = next;
        var button = document.getElementById("workspace-undo-btn");
        if (button) button.hidden = !undo;
    }

    function clearMarkers() {
        document.querySelectorAll("#page-tree .page-row.drop-target").forEach(function (row) {
            row.classList.remove("drop-target");
        });
        var host = tree();
        if (host) host.classList.remove("drop-root");
    }

    function handleError(error) {
        if (error && error.code === "save-failed") return;
        if (error && error.code === "cycle") {
            status(t("workspace-move-cycle", "A page cannot be moved inside itself or its own subpage"));
            return;
        }
        if (error && error.code === "conflict") {
            setUndo(null);
            status(t("workspace-move-conflict", "This page changed elsewhere. The tree was refreshed."));
            refreshTree();
            return;
        }
        status(t("workspace-move-failed", "Could not move page"));
    }

    function movePage(pageId, parentId, position, expected) {
        return fetch("/api/ui/pages/" + encodeURIComponent(pageId) + "/move", {
            method: "PUT",
            credentials: "same-origin",
            headers: { "Content-Type": "application/json", Accept: "application/json" },
            body: JSON.stringify({
                parent_id: parentId,
                position: position,
                expected: expected || null,
            }),
        })
            .then(function (response) {
                return response.json().catch(function () { return {}; }).then(function (body) {
                    if (!response.ok) {
                        var error = new Error(body.error || "move-failed");
                        error.code = body.error || "move-failed";
                        throw error;
                    }
                    return body;
                });
            })
            .then(function (body) {
                if (body && body.undo) {
                    setUndo({ pageId: pageId, placement: body.undo, expected: body.moved });
                } else {
                    setUndo(null);
                }
                status(t("workspace-move-moved", "Page moved"));
                refreshTree();
                return body;
            });
    }

    function perform(pageId, parentId, position, expected) {
        flushSave()
            .then(function () {
                return movePage(pageId, parentId, position, expected);
            })
            .catch(handleError);
    }

    function canDrop(row) {
        if (!dragging || !row) return false;
        if (row === dragging.row) return false;
        var source = itemOf(dragging.row);
        var target = itemOf(row);
        return !(source && target && source.contains(target));
    }

    function dropTarget(row, event) {
        var target = placement(row);
        var rect = row.getBoundingClientRect();
        var ratio = rect.height ? (event.clientY - rect.top) / rect.height : 0.5;
        if (ratio < 0.3) {
            return { parent_id: target.parent_id, position: target.position };
        }
        if (ratio > 0.7) {
            return { parent_id: target.parent_id, position: target.position + 1 };
        }
        return { parent_id: row.getAttribute("data-page-id"), position: null };
    }

    document.addEventListener("dragstart", function (event) {
        if (!inTree(event.target)) return;
        var row = rowOf(event.target);
        if (!row || !row.getAttribute("data-page-id")) return;
        dragging = { row: row, id: row.getAttribute("data-page-id"), placement: placement(row) };
        row.classList.add("dragging");
        if (event.dataTransfer) {
            event.dataTransfer.effectAllowed = "move";
            event.dataTransfer.setData("application/x-gb-workspace-page", dragging.id);
        }
    });

    document.addEventListener("dragend", function () {
        clearMarkers();
        if (dragging && dragging.row) dragging.row.classList.remove("dragging");
        dragging = null;
    });

    document.addEventListener("dragover", function (event) {
        if (!dragging) return;
        if (!inTree(event.target)) {
            if (event.dataTransfer) event.dataTransfer.dropEffect = "none";
            return;
        }
        var row = rowOf(event.target);
        if (row && canDrop(row)) {
            event.preventDefault();
            clearMarkers();
            row.classList.add("drop-target");
        } else if (!row) {
            event.preventDefault();
            clearMarkers();
            tree().classList.add("drop-root");
        }
    });

    document.addEventListener("drop", function (event) {
        if (!dragging) return;
        var moved = dragging;
        if (!inTree(event.target)) {
            // A page drag outside the tree must not become a text drop in the
            // block editor; the page only moves inside the tree (#3550).
            event.preventDefault();
            clearMarkers();
            dragging = null;
            return;
        }
        var row = rowOf(event.target);
        if (!row) {
            event.preventDefault();
            clearMarkers();
            dragging = null;
            perform(moved.id, null, null, moved.placement);
            return;
        }
        if (!canDrop(row)) {
            event.preventDefault();
            clearMarkers();
            dragging = null;
            return;
        }
        event.preventDefault();
        var target = dropTarget(row, event);
        clearMarkers();
        dragging = null;
        perform(moved.id, target.parent_id, target.position, moved.placement);
    });

    function undoMove() {
        if (!undo || !undo.placement) return;
        var previous = undo;
        setUndo(null);
        perform(previous.pageId, previous.placement.parent_id, previous.placement.position, previous.expected);
    }

    function init() {
        var button = document.getElementById("workspace-undo-btn");
        if (button) {
            button.addEventListener("click", undoMove);
            if (window.GBIcons) button.innerHTML = window.GBIcons.html("undo", 14);
        }
        setUndo(undo);
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", init);
    } else {
        init();
    }

    window.WorkspaceMove = { movePage: movePage, undo: undoMove };
})();
