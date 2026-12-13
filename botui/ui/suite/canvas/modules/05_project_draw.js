(function () {
    "use strict";

    function currentProjectId() {
        var p = window.__gbAppParams__ || {};
        var qs = new URLSearchParams(window.location.search);
        return p.project || qs.get("project") || "";
    }

    function api(url, opts) {
        opts = opts || {};
        var headers = Object.assign({ "Content-Type": "application/json" }, opts.headers || {});
        var token = "";
        if (window.getGBAccessToken) { token = window.getGBAccessToken() || ""; }
        if (!token) token = window.localStorage.getItem("gb-access-token") || "";
        if (!token) token = window.sessionStorage.getItem("gb-access-token") || "";
        if (window.GB_TOKEN) token = window.GB_TOKEN;
        if (token) headers["Authorization"] = "Bearer " + token;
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
        var pid = currentProjectId();
        if (!pid || !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(pid)) return;
        api("/api/vibe/projects/" + encodeURIComponent(pid) +
            "/files/content?path=" + encodeURIComponent("project.draw"))
            .then(function (d) {
                if (!d || !d.content) return;
                var parsed;
                try {
                    parsed = window.GBCanvasDrawCodec
                        ? window.GBCanvasDrawCodec.decodeDocument(d.content)
                        : JSON.parse(d.content);
                } catch (e) { return; }
                var bg = document.getElementById("canvas-bg-svg");
                if (parsed.generated && parsed.generated.svg) {
                    if (bg) bg.innerHTML = parsed.generated.svg;
                    var app = window._canvasApp;
                    if (app && typeof app.setCanvasBackgroundHidden === "function") {
                        app.setCanvasBackgroundHidden();
                    }
                }
                var name = document.getElementById("canvas-name");
                if (name) name.value = (parsed.title || "project") + " · project.draw";

                var items = Array.isArray(parsed.elements) ? parsed.elements : [];
                if (!items.length) return;
                var app = window._canvasApp;
                if (app && typeof app.appendCanvasElements === "function") {
                    app.appendCanvasElements(items.map(toProjectElement).filter(Boolean));
                }
            })
            .catch(function () {   });
    }

    document.addEventListener('gb:vibe-app-refresh', function () {
        var app = window._canvasApp;
        if (app && typeof app.clearCanvas === 'function') app.clearCanvas();
        loadProjectDraw();
    });

    function saveProjectDraw() {
        var pid = currentProjectId();
        if (!pid || !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(pid)) return;
        var app = window._canvasApp;
        var els = app && typeof app.getCanvasElements === "function" ? app.getCanvasElements() : [];
        var designElements = els.map(function (el) {
            var design = {
                id: el.id,
                type: el.type,
                x: el.x,
                y: el.y,
                w: el.width,
                h: el.height,
            };
            ["x1", "y1", "x2", "y2", "stroke", "fill", "strokeWidth", "rotation", "opacity", "fontSize", "points", "layer"].forEach(function (k) {
                if (el[k] !== undefined) design[k] = el[k];
            });
            if (el.text) design.text = el.text;
            if (el.img && el.img.src) design.imgSrc = el.img.src;
            return design;
        });
        var content = {
            kind: "vibe-design",
            version: 2,
            title: "project",
            elements: designElements,
            connectors: [],
            generated: currentGenerated(),
        };
        api("/api/vibe/projects/" + encodeURIComponent(pid) + "/files", {
            method: "POST",
            body: JSON.stringify({ path: "project.draw", content: JSON.stringify(content, null, 2) }),
        })
            .then(function () {
                var status = document.getElementById("save-status");
                if (status) status.textContent = "Saved · project.draw ✓";
            })
            .catch(function () {
                var status = document.getElementById("save-status");
                if (status) status.textContent = (window.gbT ? window.gbT("canvas-saved-local", "Saved (local)") : "Saved (local)");
            });
    }

    var origSave = window._canvasApp && window._canvasApp.saveCanvas;
    var origClear = window._canvasApp && window._canvasApp.clearCanvas;
    var origUndo = window._canvasApp && window._canvasApp.undo;
    var origRedo = window._canvasApp && window._canvasApp.redo;

    function syncSave() {
        if (origSave) origSave();
        saveProjectDraw();
    }
    function syncClear() {
        if (origClear) origClear();
        saveProjectDraw();
    }
    function syncUndo() {
        if (origUndo) origUndo();
        saveProjectDraw();
    }
    function syncRedo() {
        if (origRedo) origRedo();
        saveProjectDraw();
    }
    if (window._canvasApp) {
        window._canvasApp.saveCanvas = syncSave;
        window._canvasApp.clearCanvas = syncClear;
        window._canvasApp.undo = syncUndo;
        window._canvasApp.redo = syncRedo;
        Object.assign(window, {
            saveCanvas: syncSave,
            clearCanvas: syncClear,
            undo: syncUndo,
            redo: syncRedo,
        });
        window.saveProjectDraw = saveProjectDraw;
    }

    (function waitBoot() {
        if (document.getElementById("main-canvas")) {
            loadProjectDraw();
        } else {
            setTimeout(waitBoot, 150);
        }
    })();
})();
