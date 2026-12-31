(function () {
    "use strict";
    var C = window.GBCanvasBoards ? window.GBCanvasBoards.current() : window._canvasApp;
    C.exportCanvas = function exportCanvas() {
        const modal = C.byId("export-modal");
        if (modal) modal.classList.remove("hidden");
    }

    C.closeExportModal = function closeExportModal() {
        const modal = C.byId("export-modal");
        if (modal) modal.classList.add("hidden");
    }

    C.doExport = function doExport() {
        const format = (C.byId("export-format") || {}).value || "png";
        const scale = parseInt((C.byId("export-scale") || {}).value || "2");
        const bg = (C.byId("export-bg") || {}).checked;
        const name = (C.byId("canvas-name") || {}).value || "canvas";

        if (format === "png") {
            const exporter = window.GBArtifactExport;
            if (exporter && typeof exporter.rasterise === "function") {
                exporter.rasterise(C.composeSvg(bg), { scale: scale })
                    .then(function (out) { return exporter.toBlob(out, "image/png"); })
                    .then(function (blob) { return exporter.saveBlob(blob, name + ".png"); })
                    .catch(function () { C.pngFromBitmap(name, scale, bg); });
            } else {
                C.pngFromBitmap(name, scale, bg);
            }
        } else if (format === "json") {
            const blob = new Blob([JSON.stringify({ elements: C.elements, zoom: C.zoom, panX: C.panX, panY: C.panY })], {
                type: "application/json",
            });
            const link = document.createElement("a");
            link.download = name + ".json";
            link.href = URL.createObjectURL(blob);
            link.click();
        } else if (format === "svg") {
            C.exportSvg(name, bg);
        } else if (format === "pdf") {
            C.exportPdf(name, bg);
        }
        C.closeExportModal();
    }

    C.pngFromBitmap = function pngFromBitmap(name, scale, bg) {
        const out = document.createElement("canvas");
        out.width = C.canvas.width * scale;
        out.height = C.canvas.height * scale;
        const outCtx = out.getContext("2d");
        if (bg) {
            outCtx.fillStyle = C.canvasBg;
            outCtx.fillRect(0, 0, out.width, out.height);
        }
        outCtx.save();
        outCtx.scale(scale, scale);
        outCtx.drawImage(C.canvas, 0, 0);
        outCtx.restore();
        const link = document.createElement("a");
        link.download = name + ".png";
        link.href = out.toDataURL("image/png");
        link.click();
    }

    C.visibleElements = function visibleElements() {
        return C.elements.filter(function (el) {
            if (C.isElementVisible) return C.isElementVisible(el);
            var layer = C.layers.filter(function (l) { return l.id === el.layer; })[0];
            return !layer || !layer.hidden;
        });
    }

    C.backgroundLayerSvg = function backgroundLayerSvg() {
        const host = C.byId("canvas-bg-svg");
        if (!host) return "";
        const image = host.querySelector("img");
        if (image && image.src.startsWith("data:image/svg+xml;charset=utf-8,")) {
            return '<image width="100%" height="100%" href="' + image.src + '"/>';
        }
        const layer = host.querySelector("svg");
        const markup = layer ? layer.outerHTML : String(host.innerHTML || "").trim();
        if (!markup) return "";
        const exporter = window.GBArtifactExport;
        if (exporter && typeof exporter.serialize === "function") {
            return exporter.serialize(markup, {
                width: "100%",
                height: "100%",
                background: null,
            });
        }
        return markup;
    }

    C.composeSvg = function composeSvg(bg) {
        const w = C.canvas.width, h = C.canvas.height;
        let svg = '<svg xmlns="http://www.w3.org/2000/svg" width="' + w + '" height="' + h +
            '" viewBox="0 0 ' + w + " " + h + '">';
        if (bg) svg += '<rect width="100%" height="100%" fill="' + C.backgroundPaint() + '"/>';
        const layer = C.backgroundLayerSvg();
        if (layer) svg += layer;
        C.visibleElements().forEach(function (el) {
            const esc = function (s) {
                return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;")
                    .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
            };
            const stroke = esc(el.stroke || C.strokeColor);
            const fill = el.fill && el.fill !== "transparent" ? esc(el.fill) : "none";
            const sw = el.strokeWidth || C.strokeWidth;
            if (el.type === "rectangle" || el.type === "frame") {
                svg += '<rect x="' + el.x + '" y="' + el.y + '" width="' + el.width + '" height="' + el.height +
                    '" stroke="' + stroke + '" fill="' + fill + '" stroke-width="' + sw + '"/>';
            } else if (el.type === "ellipse") {
                svg += '<ellipse cx="' + (el.x + el.width / 2) + '" cy="' + (el.y + el.height / 2) +
                    '" rx="' + (el.width / 2) + '" ry="' + (el.height / 2) +
                    '" stroke="' + stroke + '" fill="' + fill + '" stroke-width="' + sw + '"/>';
            } else if (el.type === "line" || el.type === "arrow" || el.type === "connector") {
                const lx1 = el.x1 !== undefined ? el.x1 : el.x;
                const ly1 = el.y1 !== undefined ? el.y1 : el.y;
                const lx2 = el.x2 !== undefined ? el.x2 : el.x + el.width;
                const ly2 = el.y2 !== undefined ? el.y2 : el.y + el.height;
                const paint = ' fill="none" stroke="' + stroke + '" stroke-width="' + sw + '"/>';
                if (el.type === "connector") {
                    const mid = lx1 + (lx2 - lx1) / 2;
                    svg += '<path d="M ' + lx1 + ' ' + ly1 + ' C ' + mid + ' ' + ly1 + ' ' +
                        mid + ' ' + ly2 + ' ' + lx2 + ' ' + ly2 + '"' + paint;
                } else {
                    svg += '<line x1="' + lx1 + '" y1="' + ly1 + '" x2="' + lx2 + '" y2="' + ly2 + '"' + paint;
                    if (el.type === "arrow") {
                        const wings = C.arrowWings({ x1: lx1, y1: ly1, x2: lx2, y2: ly2 }, sw);
                        svg += '<polyline points="' + wings[0].x + ',' + wings[0].y + ' ' + lx2 + ',' +
                            ly2 + ' ' + wings[1].x + ',' + wings[1].y + '"' + paint;
                    }
                }
            } else if (el.type === "text") {
                svg += '<text x="' + el.x + '" y="' + el.y + '" font-size="' + (el.fontSize || 18) +
                    '" fill="' + stroke + '">' + esc(el.text) + "</text>";
            } else if (el.type === "image" && el.img && el.img.src) {
                svg += '<image x="' + el.x + '" y="' + el.y + '" width="' + el.width + '" height="' + el.height +
                    '" href="' + esc(el.img.src) + '"/>';
            } else if (el.points && el.points.length) {
                const pts = el.points.map(function (p) { return p.x + "," + p.y; }).join(" ");
                svg += '<polyline points="' + pts + '" stroke="' + stroke + '" fill="none" stroke-width="' + sw + '"/>';
            }
        });
        return svg + "</svg>";
    }

    C.exportSvg = function exportSvg(name, bg) {
        const svg = C.composeSvg(bg);
        const blob = new Blob([svg], { type: "image/svg+xml" });
        const link = document.createElement("a");
        link.download = name + ".svg";
        link.href = URL.createObjectURL(blob);
        link.click();
    }

    C.exportPdf = function exportPdf(name, bg) {
        const exporter = window.GBArtifactExport;
        if (exporter && typeof exporter.rasterise === "function") {
            exporter.rasterise(C.composeSvg(bg), { scale: 1 })
                .then(function (out) { C.writePdf(name, out); })
                .catch(function () { C.writePdf(name, C.bitmapCanvas(bg)); });
            return;
        }
        C.writePdf(name, C.bitmapCanvas(bg));
    }

    C.bitmapCanvas = function bitmapCanvas(bg) {
        const w = C.canvas.width, h = C.canvas.height;
        const out = document.createElement("canvas");
        out.width = w;
        out.height = h;
        const outCtx = out.getContext("2d");
        if (bg) { outCtx.fillStyle = C.canvasBg; outCtx.fillRect(0, 0, w, h); }
        outCtx.drawImage(C.canvas, 0, 0);
        return out;
    }

    C.writePdf = function writePdf(name, source) {
        const w = source.width, h = source.height;
        const jpegUrl = source.toDataURL("image/jpeg", 0.92);
        const bin = atob(jpegUrl.split(",")[1]);
        const jpeg = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) jpeg[i] = bin.charCodeAt(i);

        const parts = [];
        let offset = 0;
        const objOffsets = [];
        const push = function (b) {
            parts.push(b);
            offset += (typeof b === "string" ? b.length : b.length);
        };
        const pad10 = function (n) { return ("0000000000" + n).slice(-10); };
        push("%PDF-1.3\n");
        const obj = function (body) { objOffsets.push(offset); push((objOffsets.length) + " 0 obj\n" + body + "\nendobj\n"); };
        obj("<< /Type /Catalog /Pages 2 0 R >>");
        obj("<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
        obj("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 " + w + " " + h +
            "] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>");
        objOffsets.push(offset);
        push("4 0 obj\n<< /Type /XObject /Subtype /Image /Width " + w + " /Height " + h +
            " /ColorSpace /DeviceRGB /Filter /DCTDecode /BitsPerComponent 8 /Length " + jpeg.length +
            " >>\nstream\n");
        push(jpeg);
        push("\nendstream\nendobj\n");
        const content = "q\n" + w + " 0 0 " + h + " 0 0 cm /Im0 Do\nQ\n";
        obj("<< /Length " + content.length + " >>\nstream\n" + content + "\nendstream");
        const xrefStart = offset;
        let xref = "xref\n0 " + (objOffsets.length + 1) + "\n0000000000 65535 f \n";
        for (let k = 0; k < objOffsets.length; k++) xref += pad10(objOffsets[k]) + " 00000 n \n";
        push(xref);
        push("trailer\n<< /Size " + (objOffsets.length + 1) + " /Root 1 0 R >>\nstartxref\n" + xrefStart + "\n%%EOF");
        const blob = new Blob(parts, { type: "application/pdf" });
        const link = document.createElement("a");
        link.download = name + ".pdf";
        link.href = URL.createObjectURL(blob);
        link.click();
    }

    C.saveCanvas = function saveCanvas() {
        const status = C.byId("save-status");
        if (status) status.textContent = (window.gbT ? window.gbT("canvas-saved", "Saved ✓") : "Saved ✓");
        C.doExport();
    }

    var __canvasCtxRoot = (function () {
        var s = document.currentScript;
        return s && s.closest ? s.closest('[id^="window-body-canvas"]') : null;
    })();
    var __canvasCtxWinId = __canvasCtxRoot
        ? (__canvasCtxRoot.dataset.windowId || __canvasCtxRoot.id.replace("window-body-", "")) : "";
    function __canvasCtx() {
        var ds = (__canvasCtxRoot && __canvasCtxRoot.dataset) || {};
        var m = (window.__CANVAS_FILE_CTX && __canvasCtxWinId && window.__CANVAS_FILE_CTX[__canvasCtxWinId]) ||
            (window.__GB_WINDOW_FILE_CTX && __canvasCtxWinId && window.__GB_WINDOW_FILE_CTX[__canvasCtxWinId]) || {};
        var gp = window.__gbAppParams__ || {};
        var qs = new URLSearchParams(window.location.search);
        return {
            path: ds.gbFilePath || m.path || window.__CANVAS_FILE_PATH || gp.file || qs.get("path") || "",
            bucket: ds.gbFileBucket || m.bucket || window.__CANVAS_FILE_BUCKET || gp.bucket || qs.get("bucket") || "",
            project: gp.project || qs.get("project") || "",
        };
    }

    function canvasShareLink() {
        var fc = __canvasCtx();
        if (!fc.path && !fc.project && !C._serverCanvasId) return "";
        var params = new URLSearchParams({ app: "canvas" });
        if (!fc.path && !fc.project) params.set("canvasId", C._serverCanvasId);
        if (fc.path) params.set("path", fc.path);
        if (fc.bucket) params.set("bucket", fc.bucket);
        if (fc.project) params.set("project", fc.project);
        return window.location.origin + window.location.pathname + "?" + params.toString();
    }

    function shareAudience(callback) {
        var headers = { Accept: "application/json" };
        var security = window.GBSecurity;
        headers = security && typeof security.buildAuthHeaders === "function"
            ? security.buildAuthHeaders(headers) : headers;
        fetch(C._serverCanvasId ? "/api/canvas/" + encodeURIComponent(C._serverCanvasId) + "/collaborators" : "/api/canvas/collaborators", { headers: headers })
            .then(function (r) { return r.ok ? r.json() : []; })
            .then(function (data) {
                var people = Array.isArray(data) ? data
                    : (data && (data.collaborators || data.users)) || [];
                callback(people.length);
            })
            .catch(function () { callback(0); });
    }

    function reportShare(url, people, copied) {
        var audience = people > 0
            ? people + " collaborator(s) are listed for this canvas"
            : "No collaborators are listed; link access follows the file's permissions";
        var headline = copied
            ? (window.gbT ? window.gbT("canvas-share-copied", "Share link copied to clipboard") : "Share link copied to clipboard")
            : (window.gbT ? window.gbT("canvas-share-manual", "Copy this link to share it") : "Copy this link to share it");
        (window.GBModal || { alert: alert }).alert(headline + "\n" + url + "\n" + audience);
    }

    C.shareCanvas = function shareCanvas() {
        var url = canvasShareLink();
        if (!url) {
            (window.GBModal || { alert: alert }).alert(
                "Save the canvas first (Save → .draw): an unsaved drawing has no file to share."
            );
            return;
        }
        var copy = function (copied) {
            shareAudience(function (people) { reportShare(url, people, copied); });
        };
        if (window.gbCopyText) {
            Promise.resolve(window.gbCopyText(url))
                .then(function () { copy(true); })
                .catch(function () { copy(false); });
        } else {
            try {
                navigator.clipboard.writeText(url).then(function () { copy(true); }).catch(function () { copy(false); });
            } catch (ignore) {
                copy(false);
            }
        }
    }

    C.toggleCollaborate = function toggleCollaborate() {
        var url = canvasShareLink();
        shareAudience(function (people) {
            var lines = [];
            lines.push(url ? "Share link ready for this canvas." : "This canvas is not saved yet — save it to share.");
            lines.push(people > 0
                ? people + " collaborator(s) have access."
                : "No collaborators have access yet.");
            var connected = !!(window.GBCollab && window.GBCollab.connected);
            lines.push(connected
                ? "Real-time collaboration session active."
                : "Collaboration session not connected yet.");
            (window.GBModal || { alert: alert }).alert(lines.join("\n"));
        });
    }

    Object.assign(C, {
        selectTool: C.selectTool,
        setStrokeColor: C.setStrokeColor,
        setFillColor: C.setFillColor,
        setStrokeWidth: C.setStrokeWidth,
        setGridType: C.setGridType,
        setCanvasBackground: C.setCanvasBackground,
        setCanvasBackgroundHidden: function () {
            C.canvasBg = "transparent";
            C.redraw();
        },
        toggleSnapToGrid: C.toggleSnapToGrid,
        updateElementProperty: C.updateElementProperty,
        clearCanvas: C.clearCanvas,
        undo: C.undo,
        redo: C.redo,
        zoomIn: C.zoomIn,
        zoomOut: C.zoomOut,
        resetZoom: C.resetZoom,
        fitToScreen: C.fitToScreen,
        exportCanvas: C.exportCanvas,
        closeExportModal: C.closeExportModal,
        doExport: C.doExport,
        saveCanvas: C.saveCanvas,
        shareCanvas: C.shareCanvas,
        toggleCollaborate: C.toggleCollaborate,
        togglePropertiesPanel: C.togglePropertiesPanel,
        copySelected: C.copySelected,
        pasteClipboard: C.pasteClipboard,
        duplicateSelected: C.duplicateSelected,
        deleteSelected: C.deleteSelected,
        addLayer: C.addLayer,
        bringToFront: C.bringToFront,
        sendToBack: C.sendToBack,
        renameCanvas: C.renameCanvas,
        getCanvasElements: function () { return C.elements; },
        setCanvasElements: function (arr) {
            C.elements = Array.isArray(arr) ? arr : [];
            if (C.ensureElementLayers) C.ensureElementLayers();
            C.saveHistory();
            C.redraw();
            if (C.updateSelectionToolbar) C.updateSelectionToolbar();
            if (C.renderLayers) C.renderLayers();
        },
        replaceCanvasElements: function (arr) {
            C.elements = Array.isArray(arr) ? arr : [];
            if (C.ensureElementLayers) C.ensureElementLayers();
            C.redraw();
            if (C.updateSelectionToolbar) C.updateSelectionToolbar();
            if (C.renderLayers) C.renderLayers();
        },
        appendCanvasElements: function (arr) {
            if (Array.isArray(arr)) arr.forEach(function (el) { C.elements.push(el); });
            if (C.ensureElementLayers) C.ensureElementLayers();
            C.saveHistory();
            C.redraw();
            if (C.updateSelectionToolbar) C.updateSelectionToolbar();
            if (C.renderLayers) C.renderLayers();
        },
        canvasSaveMethods: { saveCanvas: C.saveCanvas, clearCanvas: C.clearCanvas, undo: C.undo, redo: C.redo },
    });
    // Keep Canvas state private. In particular, C.history is the drawing undo
    // stack and must never be assigned to window.history, which is the
    // browser navigation History object and is read-only in some browsers.
    // Inline handlers still need a small, reviewed compatibility surface.
    [
        "selectTool",
        "setStrokeColor",
        "setFillColor",
        "setStrokeWidth",
        "setGridType",
        "setCanvasBackground",
        "setCanvasBackgroundHidden",
        "toggleSnapToGrid",
        "updateElementProperty",
        "clearCanvas",
        "undo",
        "redo",
        "zoomIn",
        "zoomOut",
        "resetZoom",
        "fitToScreen",
        "exportCanvas",
        "closeExportModal",
        "doExport",
        "saveCanvas",
        "shareCanvas",
        "toggleCollaborate",
        "togglePropertiesPanel",
        "copySelected",
        "pasteClipboard",
        "duplicateSelected",
        "deleteSelected",
        "addLayer",
        "bringToFront",
        "sendToBack",
        "renameCanvas",
        "getCanvasElements",
        "setCanvasElements",
        "replaceCanvasElements",
        "appendCanvasElements",
    ].forEach(function (name) {
        window[name] = function canvasHandler() {
            var board = window._canvasApp;
            var handler = board && board[name];
            if (typeof handler !== "function") {
                throw new Error("Canvas handler unavailable: " + name);
            }
            return handler.apply(board, arguments);
        };
    });
    C.initCollab = function initCollab() {
        if (!window.GBCollab) return;
        var fc = __canvasCtx();
        var docId = fc.path || (fc.bucket ? fc.bucket + "/canvas" : "");
        if (!docId) return;
        var applyingRemote = false;
        window.GBCollab.connect({
            app: "canvas",
            docId: docId,
            collaboratorsEl: C.byId("collaborators") || null,
            onConnect: function () {},
            onDisconnect: function () {},
            onEdit: function (msg) {
                if (!msg || !msg.content) return;
                try {
                    var els = JSON.parse(msg.content);
                    if (!Array.isArray(els)) return;
                    applyingRemote = true;
                    C.elements = els;
                    if (C.ensureElementLayers) C.ensureElementLayers();
                    if (typeof C.redraw === "function") C.redraw();
                    if (typeof C.renderLayers === "function") C.renderLayers();
                    applyingRemote = false;
                } catch (e) { applyingRemote = false; }
            }
        });
        if (!C._collabHooked) {
            C._collabHooked = true;
            var origSaveHistory = C.saveHistory;
            C.saveHistory = function () {
                if (origSaveHistory) origSaveHistory();
                if (applyingRemote) return;
                if (window.GBCollab && window.GBCollab.connected) {
                    try { window.GBCollab.sendEdit({ content: JSON.stringify(C.elements || []) }); } catch (e) { window.gbLogError ? gbLogError(e, "saveHistory") : console.error("saveHistory", e); }
                }
            };
        }
    };
    C.boot();
    setTimeout(function () { if (typeof C.initCollab === "function") C.initCollab(); }, 800);
})();
