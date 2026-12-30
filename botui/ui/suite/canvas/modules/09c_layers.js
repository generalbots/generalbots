(function () {
    "use strict";
    /*
     * #3498 — layer list + document layer state.
     *
     * A `.draw` document now carries its layers and active layer, so reopening
     * a board keeps the same layer order, names, visibility and lock state.
     * The list selects elements by id (not by array position), ignores zoom and
     * pan entirely, and restores keyboard focus when a re-render replaces the
     * focused row.
     */
    var C = window.GBCanvasBoards ? window.GBCanvasBoards.current() : window._canvasApp;
    if (!C) return;

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function escape(value) {
        return String(value).replace(/&/g, "&amp;").replace(/</g, "&lt;")
            .replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    }

    function layerId(layer, index) {
        if (layer && layer.id !== undefined && layer.id !== null) return String(layer.id);
        return "layer_" + (index + 1);
    }

    function normalizeLayers(layers) {
        var seen = Object.create(null);
        var next = [];
        (Array.isArray(layers) ? layers : []).forEach(function (layer, index) {
            if (!layer) return;
            var id = layerId(layer, index);
            if (seen[id]) return;
            seen[id] = true;
            next.push({
                id: id,
                name: layer.name !== undefined && layer.name !== null ? String(layer.name) : id,
                hidden: !!layer.hidden,
                locked: !!layer.locked
            });
        });
        if (!next.length) {
            next.push({ id: "layer_1", name: "Layer 1", hidden: false, locked: false });
        }
        return next;
    }

    C.setDocumentLayers = function setDocumentLayers(layers, activeLayerId) {
        C.layers = normalizeLayers(layers);
        var wanted = activeLayerId !== undefined && activeLayerId !== null ? String(activeLayerId) : "";
        var active = C.layers.filter(function (layer) { return layer.id === wanted; })[0];
        C.activeLayerId = active ? active.id : C.layers[0].id;
        C.ensureElementLayers();
    };

    C.ensureElementLayers = function ensureElementLayers() {
        C.layers = normalizeLayers(C.layers);
        var seen = Object.create(null);
        C.layers.forEach(function (layer) { seen[layer.id] = true; });
        (C.elements || []).forEach(function (el, index) {
            if (!el || el.layer === undefined || el.layer === null) return;
            var id = String(el.layer);
            if (seen[id]) return;
            seen[id] = true;
            C.layers.push({ id: id, name: id, hidden: false, locked: false });
        });
    };

    C.resetDrawDocument = function resetDrawDocument() {
        C.setDocumentLayers([], null);
        C.connectors = [];
    };

    function focusState() {
        var active = document.activeElement;
        if (!active || typeof active.getAttribute !== "function") return null;
        var elementId = active.getAttribute("data-element-id");
        var layer = active.getAttribute("data-layer-id");
        var act = active.getAttribute("data-act");
        if (elementId === null && !layer) return null;
        return { elementId: elementId, layer: layer, act: act };
    }

    function restoreFocus(list, state) {
        if (!state) return;
        var nodes = list.querySelectorAll("button");
        for (var i = 0; i < nodes.length; i += 1) {
            var node = nodes[i];
            if (state.elementId !== null) {
                if (node.getAttribute("data-element-id") === state.elementId &&
                    node.getAttribute("data-act") === state.act) {
                    if (typeof node.focus === "function") node.focus();
                    return;
                }
            } else if (node.getAttribute("data-layer-id") === state.layer &&
                node.getAttribute("data-act") === state.act) {
                if (typeof node.focus === "function") node.focus();
                return;
            }
        }
    }

    C.renderLayers = function renderLayers() {
        var list = C.byId("layers-list");
        if (!list) return;
        var focus = focusState();
        var groups = Object.create(null);
        C.layers.forEach(function (layer) { groups[layer.id] = []; });
        var firstId = C.layers.length ? C.layers[0].id : "";
        C.elements.forEach(function (el) {
            var layer = C.layerFor(el);
            var id = layer ? layer.id : firstId;
            if (!groups[id]) groups[id] = [];
            groups[id].push(el);
        });

        var html = "";
        C.layers.slice().reverse().forEach(function (layer) {
            html += '<div class="layer-item' + (layer.id === C.activeLayerId ? " active" : "") +
                '" data-layer-id="' + escape(layer.id) + '">' +
                '<button type="button" class="layer-visibility" data-act="vis" data-layer-id="' + escape(layer.id) +
                '" aria-label="' + t("canvas-toggle-layer", "Toggle layer visibility") + '">' +
                (layer.hidden ? "◌" : "◉") + "</button>" +
                '<span class="layer-name">' + escape(layer.name) + "</span>" +
                '<button type="button" class="layer-lock" data-act="lock" data-layer-id="' + escape(layer.id) +
                '" aria-label="' + t("canvas-lock-layer", "Lock layer") + '">' +
                (layer.locked ? "🔒" : "🔓") + "</button></div>";
            (groups[layer.id] || []).slice().reverse().forEach(function (el) {
                var selected = C.selectedElements && C.selectedElements.has(el);
                var index = C.elements.indexOf(el);
                html += '<button type="button" class="layer-element' + (selected ? " active" : "") +
                    '" data-element-index="' + index + '" data-element-id="' + escape(el.id) +
                    '" data-layer-id="' + escape(layer.id) + '">' +
                    '<span class="layer-element-type">' + escape(el.type) + "</span>" +
                    '<span class="layer-element-id">' + (el.group ? "▣ " : "") +
                    (C.isElementLocked(el) ? "🔒" : "") + "</span></button>";
            });
        });
        list.innerHTML = html;

        list.querySelectorAll(".layer-item").forEach(function (item) {
            item.addEventListener("click", function (e) {
                var id = item.getAttribute("data-layer-id");
                var act = e.target && e.target.getAttribute ? e.target.getAttribute("data-act") : null;
                var layer = C.layers.filter(function (candidate) { return candidate.id === id; })[0];
                if (act === "vis") {
                    if (layer) {
                        layer.hidden = !layer.hidden;
                        C.renderLayers();
                        C.redraw();
                    }
                    return;
                }
                if (act === "lock") {
                    if (layer) {
                        layer.locked = !layer.locked;
                        C.renderLayers();
                        C.redraw();
                    }
                    return;
                }
                C.activeLayerId = id;
                C.renderLayers();
            });
        });
        list.querySelectorAll(".layer-element").forEach(function (item) {
            item.addEventListener("click", function (e) {
                var id = item.getAttribute("data-element-id");
                var el = C.findElementById(id);
                if (!el) {
                    var index = parseInt(item.getAttribute("data-element-index"), 10);
                    el = C.elements[index];
                }
                if (el) {
                    var layer = C.layerFor(el);
                    if (layer && layer.hidden) {
                        layer.hidden = false;
                        C.redraw();
                    }
                    C.selectElement(el, !!(e.shiftKey || e.ctrlKey || e.metaKey));
                }
            });
        });
        restoreFocus(list, focus);
    };
})();
