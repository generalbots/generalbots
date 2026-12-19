(function () {
    "use strict";
    var C = window.GBCanvasBoards ? window.GBCanvasBoards.current() : window._canvasApp;
    if (!C) return;

    var pendingClear = null;

    function closest(node, selector) {
        if (!node || typeof node.closest !== "function") return null;
        try { return node.closest(selector); } catch (error) { return null; }
    }

    function byId(id) {
        if (C.byId) return C.byId(id);
        return typeof document !== "undefined" && document && typeof document.getElementById === "function"
            ? document.getElementById(id) : null;
    }

    function boardRoot() {
        return closest(C.canvas, "#canvas-app-root, [data-gb-app='canvas']") ||
            byId("canvas-app-root");
    }

    function boardHost(root) {
        return closest(root, '[id^="window-body-"], [id^="window-"]');
    }

    function fileContext() {
        var ctx = C._fileCtx || {};
        return {
            path: String(ctx.path || ""),
            bucket: String(ctx.bucket || "")
        };
    }

    function serialize(value) {
        try { return JSON.stringify(value === undefined ? null : value); } catch (error) { return null; }
    }

    function captureBoard() {
        var root = boardRoot();
        var context = fileContext();
        var history = Array.isArray(C.history) ? C.history : [];
        var nameEl = byId("canvas-name");
        return {
            root: root,
            host: boardHost(root),
            canvas: C.canvas,
            elements: C.elements,
            elementsJson: serialize(C.elements || []),
            layersJson: serialize(C.layers || []),
            activeLayerId: C.activeLayerId,
            historyLength: history.length,
            historyIndex: C.historyIndex,
            historyEntry: history[C.historyIndex],
            path: context.path,
            bucket: context.bucket,
            name: nameEl ? String(nameEl.value || "") : "",
            project: String((window.__gbAppParams__ && window.__gbAppParams__.project) || ""),
            search: typeof window.location !== "undefined" && window.location ? String(window.location.search || "") : ""
        };
    }

    function sameBoard(snapshot) {
        if (C.signal && C.signal.aborted) return false;
        var root = boardRoot();
        if (root !== snapshot.root) return false;
        if (root && root.isConnected === false) return false;
        if (snapshot.root && snapshot.root.isConnected === false) return false;
        if (boardHost(root) !== snapshot.host) return false;
        if (snapshot.host && snapshot.host.isConnected === false) return false;
        if (C.canvas !== snapshot.canvas) return false;
        var context = fileContext();
        if (context.path !== snapshot.path || context.bucket !== snapshot.bucket) return false;
        var history = Array.isArray(C.history) ? C.history : [];
        if (C.historyIndex !== snapshot.historyIndex || history.length !== snapshot.historyLength) return false;
        if (history[C.historyIndex] !== snapshot.historyEntry) return false;
        if (C.elements !== snapshot.elements) return false;
        if (serialize(C.elements || []) !== snapshot.elementsJson) return false;
        if (serialize(C.layers || []) !== snapshot.layersJson) return false;
        if (C.activeLayerId !== snapshot.activeLayerId) return false;
        var nameEl = byId("canvas-name");
        if ((nameEl ? String(nameEl.value || "") : "") !== snapshot.name) return false;
        if (String((window.__gbAppParams__ && window.__gbAppParams__.project) || "") !== snapshot.project) return false;
        if ((typeof window.location !== "undefined" && window.location ? String(window.location.search || "") : "") !== snapshot.search) return false;
        return true;
    }

    function applyClear() {
        C.elements = [];
        C.selectedElement = null;
        if (C.selectedElements && typeof C.selectedElements.clear === "function") C.selectedElements.clear();
        else C.selectedElements = typeof Set === "function" ? new Set() : null;
        C.dragSnapshot = null;
        C.dragCancelled = false;
        C.snapGuides = [];
        C.gapHints = [];
        C.isDrawing = false;
        if (typeof C.saveHistory === "function") C.saveHistory();
        if (typeof C.hideElementProperties === "function") C.hideElementProperties();
        if (typeof C.updateSelectionToolbar === "function") C.updateSelectionToolbar();
        if (typeof C.renderLayers === "function") C.renderLayers();
        if (typeof C.redraw === "function") C.redraw();
    }

    function clearMessage() {
        return window.gbT ? window.gbT("canvas-clear-confirm", "Clear all elements?") : "Clear all elements?";
    }

    C.requestClearCanvas = function requestClearCanvas() {
        if (pendingClear) return Promise.resolve(false);
        if (!Array.isArray(C.elements) || !C.elements.length) return Promise.resolve(false);
        if (!window.GBModal || typeof window.GBModal.confirm !== "function") return Promise.resolve(false);
        var snapshot = captureBoard();
        var answer;
        try {
            answer = window.GBModal.confirm(clearMessage());
        } catch (error) {
            return Promise.resolve(false);
        }
        var request = Promise.resolve(answer).then(function (confirmed) {
            if (confirmed !== true) return false;
            if (!sameBoard(snapshot)) return false;
            applyClear();
            return true;
        }, function () {
            return false;
        });
        pendingClear = request.then(function (cleared) {
            pendingClear = null;
            return cleared;
        }, function () {
            pendingClear = null;
            return false;
        });
        return pendingClear;
    };
})();
