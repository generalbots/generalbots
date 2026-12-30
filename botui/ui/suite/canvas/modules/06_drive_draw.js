(function () {
    "use strict";
    var board = window.GBCanvasBoards ? window.GBCanvasBoards.current() : window._canvasApp;
    if (!board) return;

    var __canvasRoot = (function () { var s = document.currentScript; return s && s.closest ? s.closest('[id^="window-body-canvas"]') : null; })();
    var __canvasWinId = __canvasRoot ? (__canvasRoot.dataset.windowId || __canvasRoot.id.replace("window-body-", "")) : "";
    var __canvasFileCtx = (function () {
        var ds = (__canvasRoot && __canvasRoot.dataset) || {};
        var m = (window.__CANVAS_FILE_CTX && __canvasWinId && window.__CANVAS_FILE_CTX[__canvasWinId]) || (window.__GB_WINDOW_FILE_CTX && __canvasWinId && window.__GB_WINDOW_FILE_CTX[__canvasWinId]) || {};
        var gp = window.__gbAppParams__ || {}, qs = new URLSearchParams(window.location.search);
        return { bucket: ds.gbFileBucket || m.bucket || window.__CANVAS_FILE_BUCKET || gp.bucket || qs.get("bucket") || "",
            path: ds.gbFilePath || m.path || window.__CANVAS_FILE_PATH || gp.file || qs.get("path") || "",
            scope: ds.gbFileScope || m.scope || window.__CANVAS_FILE_SCOPE || gp.scope || qs.get("scope") || "bot" };
    })();
    function __setCanvasPath(p) {
        __canvasFileCtx.path = p || "";
        if (__canvasRoot && __canvasRoot.dataset) __canvasRoot.dataset.gbFilePath = p || "";
        if (__canvasWinId) { window.__CANVAS_FILE_CTX = window.__CANVAS_FILE_CTX || {}; window.__CANVAS_FILE_CTX[__canvasWinId] = window.__CANVAS_FILE_CTX[__canvasWinId] || {}; window.__CANVAS_FILE_CTX[__canvasWinId].path = p || ""; }
    }
    function currentCanvasFile() {
        var p = __canvasFileCtx.path || "", b = __canvasFileCtx.bucket || "", s = __canvasFileCtx.scope || "bot";
        var folder = p ? (p.indexOf("/") === -1 ? "" : p.substring(0, p.lastIndexOf("/"))) : "";
        return { path: p, bucket: b, scope: s, folder: folder, name: p ? p.split("/").pop() : "" };
    }
    if (board) board._fileCtx = __canvasFileCtx;

    function driveFileOpen() {
        var f = currentCanvasFile();
        return !!f.bucket && !!f.path;
    }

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
        }).then(function (r) {
            if (!r.ok) throw new Error("Drive request failed (" + r.status + ")");
            return r.json();
        });
    }

    function encodeDraw(text) {
        var bytes = new TextEncoder().encode(text);
        var chunks = [];
        for (var i = 0; i < bytes.length; i += 8192) {
            chunks.push(String.fromCharCode.apply(null, bytes.subarray(i, i + 8192)));
        }
        return btoa(chunks.join(""));
    }

    function decodeDraw(content) {
        var binary = atob(content);
        var bytes = Uint8Array.from(binary, function (ch) { return ch.charCodeAt(0); });
        try {
            return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
        } catch (error) {
            // Earlier Canvas versions wrote a Latin-1 byte per character.
            return binary;
        }
    }

    function setStatus(text) {
        var status = board.byId("save-status");
        if (status) status.textContent = text;
    }

    function toCanvasElement(el) {
        if (!el) return null;
        var copy = Object.assign({}, el);
        delete copy.img;  
        if (copy.width === undefined && copy.w !== undefined) {
            copy.width = copy.w;
            copy.height = copy.h;
        }
        if (copy.imgSrc && !copy.img) {
            copy.img = new Image();
            copy.img.src = copy.imgSrc;
        }
        if (copy.width !== undefined || copy.type === "text" || copy.points) {
            if (copy.type === "text") copy.fontSize = copy.fontSize || 18;
            if (!copy.stroke) copy.stroke = "#000000";
            if (!copy.strokeWidth) copy.strokeWidth = 2;
            if (copy.id === undefined) copy.id = Date.now() + Math.floor(Math.random() * 10000);
            return copy;
        }
        var w = el.w || el.width || 160;
        var h = el.h || el.height || 90;
        var elem = {
            id: el.id || Date.now() + Math.floor(Math.random() * 10000),
            type: el.type || "rectangle",
            x: el.x || 0,
            y: el.y || 0,
            width: w,
            height: h,
            stroke: "var(--id-paper)",
            fill: el.text ? "var(--id-fill)" : "transparent",
            strokeWidth: 2,
        };
        if (el.text) { elem.text = el.text; elem.type = "text"; }
        return elem;
    }

    function serializeElements(els) {
        var codec = window.GBCanvasDrawCodec;
        if (codec && typeof codec.encodeElements === "function") {
            return codec.encodeElements(els);
        }
        var keys = ["id", "type", "x", "y", "x1", "y1", "x2", "y2", "width", "height", "stroke", "fill", "strokeWidth", "rotation", "opacity", "fontSize", "text", "points", "layer", "group", "locked"];
        return (els || []).map(function (el) {
            var copy = {};
            keys.forEach(function (k) {
                if (el[k] !== undefined) copy[k] = el[k];
            });
            if (el.img && el.img.src) copy.imgSrc = el.img.src;
            return copy;
        });
    }

    function canvasTitle() {
        var el = board.byId("canvas-name");
        var t = ((el && el.value) || "Untitled Canvas").trim();
        return t.replace(/\.draw$/i, "");
    }

    function importSvgAsElements(svgText) {
        if (window.GBCanvasSvgImport && typeof window.GBCanvasSvgImport.importAsElements === "function") {
            window.GBCanvasSvgImport.importAsElements(svgText, {
                app: board,
                bg: board.byId("canvas-bg-svg"),
                setStatus: setStatus,
            });
            return;
        }
        var bg = board.byId("canvas-bg-svg");
        if (bg) {
            var image = document.createElement("img");
            image.alt = "";
            image.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svgText);
            bg.replaceChildren(image);
        }
        if (board && typeof board.setCanvasBackgroundHidden === "function") {
            board.setCanvasBackgroundHidden();
        }
        setStatus("SVG kept as background");
    }

    function loadDriveDraw() {
        var f = currentCanvasFile();
        if (!f.path) return;
        var body = { path: f.path, scope: f.scope };
        if (f.bucket) body.bucket = f.bucket;
        api("/api/files/download", {
            method: "POST",
            body: JSON.stringify(body),
        })
            .then(function (d) {
                if (!d || !d.content) return;
                var text;
                try { text = decodeDraw(d.content); } catch (e) { return; }
                if (/\.svg$/i.test(f.path || "")) {
                    __setCanvasPath(f.path.replace(/\.svg$/i, ".draw"));
                    importSvgAsElements(text);
                    return;
                }
                var parsed;
                try {
                    parsed = window.GBCanvasDrawCodec
                        ? window.GBCanvasDrawCodec.decodeDocument(text)
                        : JSON.parse(text);
                } catch (e) { return; }
                var items = Array.isArray(parsed.elements) ? parsed.elements : [];
                var app = board;
                if (app && typeof app.setDocumentLayers === "function") {
                    app.setDocumentLayers(parsed.layers, parsed.activeLayerId);
                }
                if (app) app.connectors = Array.isArray(parsed.connectors) ? parsed.connectors : [];
                if (app && typeof app.setCanvasElements === "function") {
                    app.setCanvasElements(items.map(toCanvasElement).filter(Boolean));
                }
                if (parsed.generated && parsed.generated.svg) {
                    var bg = board.byId("canvas-bg-svg");
                    if (bg) {
                        var image = document.createElement("img");
                        image.alt = "";
                        image.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(parsed.generated.svg);
                        bg.replaceChildren(image);
                    }
                    if (app && typeof app.setCanvasBackgroundHidden === "function") {
                        app.setCanvasBackgroundHidden();
                    }
                }
                var nameEl = board.byId("canvas-name");
                if (nameEl) nameEl.value = parsed.title || f.name.replace(/\.draw$/i, "");
                setStatus("Loaded · " + f.name);
            })
            .catch(function () {   });
    }

    function saveDriveDraw() {
        var f = currentCanvasFile();
        var app = board;
        var els = app && typeof app.getCanvasElements === "function" ? app.getCanvasElements() : [];
        var drawDocument = {
            kind: "canvas-draw",
            version: 3,
            title: canvasTitle(),
            elements: els,
            connectors: app && Array.isArray(app.connectors) ? app.connectors : [],
            generated: window.GBCanvasDrawCodec && typeof window.GBCanvasDrawCodec.generatedBackgroundSnapshot === "function"
                ? window.GBCanvasDrawCodec.generatedBackgroundSnapshot(board) : null,
            layers: app && Array.isArray(app.layers) ? app.layers : undefined,
            activeLayerId: app ? app.activeLayerId : undefined,
        };
        var stored = window.GBCanvasDrawCodec && typeof window.GBCanvasDrawCodec.encodeDocument === "function"
            ? window.GBCanvasDrawCodec.encodeDocument(drawDocument)
            : {
                kind: "canvas-draw",
                version: 2,
                title: drawDocument.title,
                elements: serializeElements(els),
                connectors: drawDocument.connectors,
                generated: drawDocument.generated,
            };
        var content = JSON.stringify(stored);

        var name = canvasTitle();

        function desiredName(folder) {
            var safe = String(name || "Untitled Canvas")
                .replace(/[\/\\?%*:|"<>]/g, "-")
                .replace(/\.draw$/i, "");
            if (!safe) safe = "Untitled Canvas";
            var file = safe + ".draw";
            return folder ? folder + "/" + file : file;
        }

        function writeDraw(path, scope, bucket) {
            var writeBody = { path: path, content: encodeDraw(content), scope: scope };
            if (bucket) writeBody.bucket = bucket;
            return api("/api/files/write", {
                method: "POST",
                body: JSON.stringify(writeBody),
            }).then(function (result) {
                if (!result || result.success !== true) throw new Error("Drive write not confirmed");
                __setCanvasPath(path);
                setStatus("Saved · " + path.split("/").pop() + " ✓");
            });
        }

        if (!f.bucket && !f.path) {
            writeDraw(desiredName(""), "user", null).catch(function () {
                var blob = new Blob([content], { type: "application/json" });
                var link = document.createElement("a");
                link.download = name + ".draw";
                link.href = URL.createObjectURL(blob);
                link.click();
                setTimeout(function () { URL.revokeObjectURL(link.href); }, 4000);
                setStatus("Saved (download)");
            });
            return;
        }

        var folder = f.folder ||
            (f.path && f.path.indexOf("/") !== -1 ? f.path.substring(0, f.path.lastIndexOf("/")) : "");
        var target = desiredName(folder);
        var previous = f.path || "";

        var rename = previous && previous !== target
            ? api("/api/files/move", {
                method: "POST",
                body: JSON.stringify({
                    source_path: previous,
                    dest_path: target,
                    scope: f.scope,
                    source_bucket: f.bucket || null,
                    dest_bucket: f.bucket || null,
                }),
            }).catch(function () {   })
            : Promise.resolve();

        rename
            .then(function () { return writeDraw(target, f.scope, f.bucket); })
            .catch(function () {
                setStatus("Save failed");
            });
    }

    function newCanvas() {
        if (board._boardSocket) board._boardSocket.disconnect();
        board._serverCanvasId = "";
        board._openingBoard = null;
        board._boardLoadFailed = false;
        var picker = board.byId("canvas-open-board");
        if (picker) picker.disabled = false;
        var root = board.byId("canvas-app-root");
        if (root) delete root.dataset.canvasId;
        var app = board;
        if (app && typeof app.resetDrawDocument === "function") app.resetDrawDocument();
        if (app && typeof app.setCanvasElements === "function") app.setCanvasElements([]);
        var nameEl = board.byId("canvas-name");
        if (nameEl) nameEl.value = "Untitled Canvas";
        __setCanvasPath("");
        setStatus("New canvas — press Save");
    }

    var prevClear = board && board.clearCanvas;
    var prevUndo = board && board.undo;
    var prevRedo = board && board.redo;

    function isPromiseLike(value) {
        return !!value && typeof value.then === "function";
    }

    function driveSync(fn) {
        return function () {
            var result = fn ? fn.apply(this, arguments) : undefined;
            if (isPromiseLike(result)) {
                return result.then(function (cleared) {
                    if (cleared !== false && driveFileOpen()) saveDriveDraw();
                    return cleared;
                }, function () {
                    return false;
                });
            }
            if (driveFileOpen()) saveDriveDraw();
            return result;
        };
    }

    function saveCanvasDispatch() {
        if (board.signal && board.signal.aborted) return;
        if (driveFileOpen()) { saveDriveDraw(); return; }
        if (board.projectId && board.saveProjectDraw) { board.saveProjectDraw(); return; }
        saveDriveDraw();  
    }

    if (board) {
        board.saveCanvas = saveCanvasDispatch;
        board.clearCanvas = driveSync(prevClear);
        board.undo = driveSync(prevUndo);
        board.redo = driveSync(prevRedo);
        board.newCanvas = newCanvas;
    }
    window.saveCanvas = function () { return window._canvasApp && window._canvasApp.saveCanvas(); };
    window.newCanvas = function () { return window._canvasApp && window._canvasApp.newCanvas(); };
    window.clearCanvas = function canvasClearHandler() {
        var handler = window._canvasApp && window._canvasApp.clearCanvas;
        if (typeof handler !== "function") return Promise.resolve(false);
        return handler.apply(window._canvasApp, arguments);
    };

    (function waitBoot() {
        if (board.signal && board.signal.aborted) return;
        if (board.byId("main-canvas")) {
            var pending = null;
            var pendingName = "";
            try {
                pending = localStorage.getItem("gb-canvas-pending-svg");
                pendingName = localStorage.getItem("gb-canvas-pending-name") || "";
            } catch (e) {   }
            if (pending) {
                try {
                    localStorage.removeItem("gb-canvas-pending-svg");
                    localStorage.removeItem("gb-canvas-pending-name");
                } catch (e) {   }
                var nameEl = board.byId("canvas-name");
                if (nameEl && pendingName) nameEl.value = pendingName;
                importSvgAsElements(pending);
            } else {
                loadDriveDraw();
            }
        } else {
            setTimeout(waitBoot, 150);
        }
    })();
})();
