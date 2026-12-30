(function () {
    "use strict";
    var board = window.GBCanvasBoards ? window.GBCanvasBoards.current() : window._canvasApp;
    if (!board) return;

    // A later deep link can change the shell parameters while this board stays open.
    board.projectId = (window.__gbAppParams__ || {}).project ||
        new URLSearchParams(window.location.search).get("project") || "";

    function api(url, opts) {
        opts = opts || {};
        var headers = Object.assign({ "Content-Type": "application/json" }, opts.headers || {});
        var security = window.GBSecurity;
        headers = security && typeof security.buildAuthHeaders === "function"
            ? security.buildAuthHeaders(headers) : headers;
        return fetch(url, {
            method: opts.method || "GET",
            headers: headers,
            body: opts.body || undefined,
        }).then(function (r) { return r.json(); });
    }

    function toProjectElement(el) {
        if (!el) return null;
        var copy = Object.assign({}, el);
        if (copy.width === undefined && copy.w !== undefined) {
            copy.width = copy.w;
            copy.height = copy.h;
        }
        if (copy.imgSrc && !copy.img) {
            copy.img = new Image();
            copy.img.src = copy.imgSrc;
        }
        if (copy.id === undefined) copy.id = Date.now() + Math.floor(Math.random() * 10000);
        return copy;
    }

    function loadProjectDraw() {
        var pid = board.projectId;
        if (!pid || !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(pid)) return;
        api("/api/vibe/projects/" + encodeURIComponent(pid) +
            "/files/content?path=" + encodeURIComponent("project.draw"))
            .then(function (d) {
                if (board.signal && board.signal.aborted) return;
                if (!d || !d.content) return;
                var parsed;
                try {
                    parsed = window.GBCanvasDrawCodec
                        ? window.GBCanvasDrawCodec.decodeDocument(d.content)
                        : JSON.parse(d.content);
                } catch (e) { return; }
                var bg = board.byId("canvas-bg-svg");
                if (parsed.generated && parsed.generated.svg) {
                    if (bg) {
                        var image = document.createElement("img");
                        image.alt = "";
                        image.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(parsed.generated.svg);
                        bg.replaceChildren(image);
                    }
                    var app = board;
                    if (app && typeof app.setCanvasBackgroundHidden === "function") {
                        app.setCanvasBackgroundHidden();
                    }
                }
                var name = board.byId("canvas-name");
                if (name) name.value = (parsed.title || "project") + " · project.draw";

                var app = board;
                if (app && typeof app.setDocumentLayers === "function") {
                    app.setDocumentLayers(parsed.layers, parsed.activeLayerId);
                }
                if (app) app.connectors = Array.isArray(parsed.connectors) ? parsed.connectors : [];

                var items = Array.isArray(parsed.elements) ? parsed.elements : [];
                if (app && typeof app.replaceCanvasElements === "function") {
                    app.replaceCanvasElements(items.map(toProjectElement).filter(Boolean));
                } else if (app && typeof app.setCanvasElements === "function") {
                    app.setCanvasElements(items.map(toProjectElement).filter(Boolean));
                }
            })
            .catch(function () {   });
    }

    document.addEventListener('gb:vibe-app-refresh', function (event) {
        var detail = event && event.detail ? event.detail : {};
        var pid = board.projectId;
        var refreshProject = detail.project || detail.project_id || detail.projectId || "";
        if (refreshProject && String(refreshProject) !== String(pid)) return;
        loadProjectDraw();
    }, { signal: board.signal });

    function saveProjectDraw() {
        if (board.signal && board.signal.aborted) return;
        var pid = board.projectId;
        if (!pid || !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(pid)) return;
        var app = board;
        var els = app && typeof app.getCanvasElements === "function" ? app.getCanvasElements() : [];
        var drawDocument = {
            kind: "vibe-design",
            version: 3,
            title: "project",
            elements: els,
            connectors: app && Array.isArray(app.connectors) ? app.connectors : [],
            generated: window.GBCanvasDrawCodec && typeof window.GBCanvasDrawCodec.generatedBackgroundSnapshot === "function"
                ? window.GBCanvasDrawCodec.generatedBackgroundSnapshot(board) : null,
            layers: app && Array.isArray(app.layers) ? app.layers : undefined,
            activeLayerId: app ? app.activeLayerId : undefined,
        };
        var stored = window.GBCanvasDrawCodec
            ? window.GBCanvasDrawCodec.encodeDocument(drawDocument)
            : {
                kind: "vibe-design",
                version: 2,
                title: "project",
                elements: els,
                connectors: drawDocument.connectors,
                generated: drawDocument.generated,
            };
        api("/api/vibe/projects/" + encodeURIComponent(pid) + "/files", {
            method: "POST",
            body: JSON.stringify({ path: "project.draw", content: JSON.stringify(stored) }),
        })
            .then(function () {
                var status = board.byId("save-status");
                if (status) status.textContent = "Saved · project.draw ✓";
            })
            .catch(function () {
                var status = board.byId("save-status");
                if (status) status.textContent = (window.gbT ? window.gbT("canvas-saved-local", "Saved (local)") : "Saved (local)");
            });
    }

    var origSave = board && board.saveCanvas;
    var origClear = board && board.clearCanvas;
    var origUndo = board && board.undo;
    var origRedo = board && board.redo;

    function syncSave() {
        if (origSave) origSave();
        saveProjectDraw();
    }
    function syncClear() {
        if (!origClear) return Promise.resolve(false);
        var result = origClear.apply(this, arguments);
        return Promise.resolve(result).then(function (cleared) {
            if (cleared !== false) saveProjectDraw();
            return cleared;
        }, function () {
            return false;
        });
    }
    function syncUndo() {
        if (origUndo) origUndo();
        saveProjectDraw();
    }
    function syncRedo() {
        if (origRedo) origRedo();
        saveProjectDraw();
    }
    if (board) {
        board.saveCanvas = syncSave;
        board.clearCanvas = syncClear;
        board.undo = syncUndo;
        board.redo = syncRedo;
        board.saveProjectDraw = saveProjectDraw;
        window.saveProjectDraw = function () { return window._canvasApp && window._canvasApp.saveProjectDraw(); };
    }

    (function waitBoot() {
        if (board.signal && board.signal.aborted) return;
        if (board.byId("main-canvas")) {
            loadProjectDraw();
        } else {
            setTimeout(waitBoot, 150);
        }
    })();
})();
