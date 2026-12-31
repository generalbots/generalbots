(function () {
    "use strict";

    function decode(row, index) {
        if (!row || !["rectangle", "ellipse", "line", "arrow", "connector", "text",
            "sticky", "frame", "freehand_path", "image"].includes(row.element_type) ||
            ![row.x, row.y, row.width, row.height].every(Number.isFinite)) {
            throw new Error("Invalid board element");
        }
        var p = row.properties || {};
        var el = {
            id: row.id || "version_" + index, type: row.element_type,
            x: row.x, y: row.y, width: row.width, height: row.height,
            rotation: row.rotation || 0, locked: !!row.locked, group: row.group, layer: row.layer,
            fill: p.fill_color, stroke: p.stroke_color, strokeWidth: p.stroke_width,
            opacity: p.opacity, text: p.text, fontSize: p.font_size
        };
        if (el.type === "freehand_path") {
            el.type = "pencil";
            el.points = String(p.path_data || "").split(/[ML]/).slice(1).map(function (pair) {
                var coords = pair.trim().split(/[ ,]+/).map(Number);
                if (coords.length !== 2 || !coords.every(Number.isFinite)) throw new Error("Invalid path");
                return { x: coords[0], y: coords[1] };
            });
        }
        if (el.type === "image") el.imgSrc = p.image_url;
        return el;
    }

    function restore(C, rows) {
        if (!Array.isArray(rows)) throw new Error("Invalid board");
        var elements = rows.map(decode);
        var layers = rows.filter(function (row) { return row.layer; }).map(function (row) {
            return { id: row.layer, name: row.layer_name || row.layer,
                hidden: row.layer_hidden, locked: row.layer_locked };
        });
        C.selectedElements.clear();
        C.selectedElement = null;
        C.elements = [];
        C.setDocumentLayers(layers);
        C.replaceCanvasElements(elements);
    }

    function init(C, io) {
        var picker = C.byId("canvas-open-board");
        if (!picker || C._boardPicker === picker || C.projectId || (C._fileCtx && C._fileCtx.path)) return;
        C._boardPicker = picker;
        function failed(error) {
            io.status(io.errorText(error, "canvas-board-failed", "Could not load board"));
        }
        async function open(id) {
            if (!id || C._openingBoard || io.busy()) return;
            var request = {};
            C._openingBoard = request;
            var before = C.historyIndex;
            var original = C.elements;
            picker.disabled = true;
            try {
                if (C.elements.length) {
                    var message = io.t("canvas-board-replace", "Replace the current drawing?");
                    var accepted = window.GBModal && typeof window.GBModal.confirm === "function"
                        ? await window.GBModal.confirm(message) : window.confirm(message);
                    if (accepted !== true || C._openingBoard !== request || (C.signal && C.signal.aborted)) return;
                }
                io.status(io.t("canvas-loading", "Loading canvas…"));
                var url = "/api/canvas/" + encodeURIComponent(id);
                var [board, versions] = await Promise.all([io.api(url), io.api(url + "/versions")]);
                if (C._openingBoard !== request || (C.signal && C.signal.aborted)) return;
                if (!board || board.id !== id || !Array.isArray(versions) ||
                    before !== C.historyIndex || original !== C.elements || C.isDrawing) {
                    throw new Error("Board changed while loading");
                }
                var latest = versions[0];
                if (versions.length && (!latest || latest.canvas_id !== id)) throw new Error("Invalid version");
                var rows = latest ? latest.elements_snapshot : board.elements;
                restore(C, rows);
                var bg = C.byId("canvas-bg-svg");
                if (bg) bg.replaceChildren();
                C.history = [JSON.stringify(C.elements)];
                C.historyIndex = 0;
                C.byId("canvas-name").value = board.name;
                io.remember(id);
                C._boardLoadFailed = false;
                io.status(C.elements.length ? board.name : io.t("canvas-board-empty", "Empty board"));
            } catch (error) {
                if (C._openingBoard !== request || (C.signal && C.signal.aborted)) return;
                C._boardLoadFailed = !C._serverCanvasId;
                failed(error);
            } finally {
                if (C._openingBoard === request) {
                    C._openingBoard = null;
                    picker.disabled = false;
                }
            }
        }
        picker.onchange = function () {
            var id = picker.value;
            picker.value = "";
            return open(id);
        };
        var initial = io.readId();
        if (initial) open(initial);
        return io.api("/api/canvas").then(function (boards) {
            if (!Array.isArray(boards)) throw new Error("Invalid board list");
            boards.forEach(function (board) {
                var option = document.createElement("option");
                option.value = board.id;
                option.textContent = board.name;
                picker.appendChild(option);
            });
            picker.hidden = !boards.length;
        }).catch(function (error) { if (!initial) failed(error); });
    }

    window.GBCanvasServerBoards = { init: init, restore: restore };
})();
