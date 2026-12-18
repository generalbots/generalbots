(function () {
    "use strict";
    var C = window.GBCanvasBoards ? window.GBCanvasBoards.current() : window._canvasApp;
    function hasEndpoints(el) {
        return !!el && el.x1 !== undefined && el.y1 !== undefined &&
            el.x2 !== undefined && el.y2 !== undefined &&
            el.x1 !== null && el.y1 !== null && el.x2 !== null && el.y2 !== null;
    }
    function number(value, fallback) {
        return typeof value === "number" && isFinite(value) ? value : fallback;
    }
    function endpointsOf(el) {
        if (hasEndpoints(el)) {
            var x1 = number(el.x1, 0);
            var y1 = number(el.y1, 0);
            return { x1: x1, y1: y1, x2: number(el.x2, x1), y2: number(el.y2, y1) };
        }
        var x = number(el.x, 0);
        var y = number(el.y, 0);
        return { x1: x, y1: y, x2: x + number(el.width, 0), y2: y + number(el.height, 0) };
    }
    function translateElement(el, dx, dy) {
        var endpoints = hasEndpoints(el) ? endpointsOf(el) : null;
        el.x = number(el.x, 0) + dx;
        el.y = number(el.y, 0) + dy;
        if (!endpoints) return;
        el.x1 = endpoints.x1 + dx;
        el.y1 = endpoints.y1 + dy;
        el.x2 = endpoints.x2 + dx;
        el.y2 = endpoints.y2 + dy;
    }
    function resizeElementDimension(el, prop, value) {
        if (prop !== "width" && prop !== "height") {
            el[prop] = value;
            return;
        }
        if (hasEndpoints(el)) {
            var endpoints = endpointsOf(el);
            var origin = number(prop === "width" ? el.x : el.y, 0);
            var oldSize = number(el[prop], prop === "width" ? endpoints.x2 - endpoints.x1 : endpoints.y2 - endpoints.y1);
            var oldMin = oldSize < 0 ? origin + oldSize : origin;
            var oldSpan = Math.abs(oldSize);
            var newMin = value < 0 ? origin + value : origin;
            var newSpan = Math.abs(value);
            var first = number(prop === "width" ? endpoints.x1 : endpoints.y1, oldMin);
            var second = number(prop === "width" ? endpoints.x2 : endpoints.y2, oldMin);
            if (oldSpan > 0) {
                first = newMin + ((first - oldMin) / oldSpan) * newSpan;
                second = newMin + ((second - oldMin) / oldSpan) * newSpan;
            } else {
                first = newMin;
                second = newMin + newSpan;
            }
            if (prop === "width") {
                el.x1 = first;
                el.x2 = second;
            } else {
                el.y1 = first;
                el.y2 = second;
            }
        }
        el[prop] = value;
    }
    var MIN_ZOOM = 0.1, MAX_ZOOM = 5, FIT_PADDING = 32;
    function elementVisible(el) {
        if (!el) return false;
        if (typeof C.isElementVisible === "function") return C.isElementVisible(el);
        var layer = (C.layers || []).filter(function (l) { return l && el.layer !== undefined && el.layer !== null && String(l.id) === String(el.layer); })[0];
        return !layer || !layer.hidden;
    }
    function elementWorldBounds(el) {
        if (!el) return null;
        var type = String(el.type || "");
        var x = number(el.x, 0), y = number(el.y, 0);
        var w = number(el.width, 0), h = number(el.height, 0);
        if (type === "text") {
            var fs = number(el.fontSize, 18);
            if (!(w > 0)) w = String(el.text || "").length * fs * 0.6;
            if (!(h > 0)) h = fs * 1.4;
        }
        var cx = x + w / 2, cy = y + h / 2, a = number(el.rotation, 0) * Math.PI / 180;
        var cos = Math.cos(a), sin = Math.sin(a);
        var minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
        var add = function (px, py) {
            if (!isFinite(px) || !isFinite(py)) return;
            var dx = px - cx, dy = py - cy;
            var rx = cx + dx * cos - dy * sin, ry = cy + dx * sin + dy * cos;
            if (rx < minX) minX = rx; if (ry < minY) minY = ry;
            if (rx > maxX) maxX = rx; if (ry > maxY) maxY = ry;
        };
        var addBox = function (bx, by, bw, bh) { add(bx, by); add(bx + bw, by); add(bx + bw, by + bh); add(bx, by + bh); };
        if (type === "line" || type === "arrow" || type === "connector") {
            var pts = hasEndpoints(el) ? endpointsOf(el) : { x1: x, y1: y, x2: x + w, y2: y + h };
            add(pts.x1, pts.y1); add(pts.x2, pts.y2);
        } else if ((type === "pencil" || type === "brush" || type === "eraser") && Array.isArray(el.points) && el.points.length) {
            el.points.forEach(function (p) { if (p) add(number(p.x, 0), number(p.y, 0)); });
        } else if (type === "frame") {
            addBox(x, y, w, h);
            add(x + 4, y - 16);
            add(x + 4 + String(el.text || "Frame").length * 7, y - 4);
        } else {
            addBox(x, y, w, h);
        }
        if (!isFinite(minX) || !isFinite(minY) || !isFinite(maxX) || !isFinite(maxY)) return null;
        var sw = Math.max(1, number(el.strokeWidth, number(C.strokeWidth, 2)));
        var pad = type === "arrow" ? Math.max(8, sw * 3) : sw / 2;
        return { minX: minX - pad, minY: minY - pad, maxX: maxX + pad, maxY: maxY + pad };
    }
    function artworkBounds() {
        var b = { minX: Infinity, minY: Infinity, maxX: -Infinity, maxY: -Infinity };
        (C.elements || []).forEach(function (el) {
            if (!elementVisible(el)) return;
            var box = elementWorldBounds(el);
            if (!box) return;
            b.minX = Math.min(b.minX, box.minX); b.minY = Math.min(b.minY, box.minY);
            b.maxX = Math.max(b.maxX, box.maxX); b.maxY = Math.max(b.maxY, box.maxY);
        });
        if (!isFinite(b.minX) || !isFinite(b.minY) || !isFinite(b.maxX) || !isFinite(b.maxY)) return null;
        return { x: b.minX, y: b.minY, w: Math.max(0, b.maxX - b.minX), h: Math.max(0, b.maxY - b.minY) };
    }
    function viewportSize() {
        var box = C.byId("canvas-container");
        var w = number(box && box.clientWidth, number(C.canvas && C.canvas.width, 800));
        var h = number(box && box.clientHeight, number(C.canvas && C.canvas.height, 600));
        w = Math.max(1, Math.round(w));
        h = Math.max(1, Math.round(h));
        if (C.canvas) {
            if (C.canvas.width !== w) C.canvas.width = w;
            if (C.canvas.height !== h) C.canvas.height = h;
        }
        return { width: w, height: h };
    }
    var finiteNumber = number;
    C.applyTextPrompt = function applyTextPrompt(context, value) {
        if (C.signal && C.signal.aborted) return null;
        if (!context || C.elements !== context.elements) return null;
        if (typeof value !== "string") return null;
        var text = value.trim();
        if (!text) return null;
        var finiteNumber = function (value, fallback) {
            return typeof value === "number" && isFinite(value) ? value : fallback;
        };
        var fontSize = finiteNumber(context.fontSize, finiteNumber(C.fontSize, 18));
        if (!(fontSize > 0)) fontSize = 18;
        var glyphs = typeof Array.from === "function" ? Array.from(text).length : text.length;
        var width = finiteNumber(glyphs * fontSize * 0.6, fontSize * 0.6);
        if (!(width > 0)) width = fontSize * 0.6;
        var height = finiteNumber(fontSize * 1.4, 25.2);
        if (!(height > 0)) height = 25.2;
        var element = Object.assign({}, context.base || {}, {
            id: Date.now(),
            type: "text",
            text: text,
            fontSize: fontSize,
            x: finiteNumber(context.x, 0),
            y: finiteNumber(context.y, 0),
            width: width,
            height: height,
            layer: context.layer !== undefined ? context.layer : C.activeLayerId,
        });
        // A new or imported board may have no undo baseline. Record it only
        // after acceptance, without publishing a second collaboration edit.
        if (C.historyIndex === -1 && C.history && !C.history.length) {
            C.history.push(JSON.stringify(C.elements));
            C.historyIndex = 0;
        }
        C.elements.push(element);
        if (typeof C.saveHistory === "function") C.saveHistory();
        if (typeof C.redraw === "function") C.redraw();
        return element;
    };
    C.saveHistory = function saveHistory() {
        C.history = C.history.slice(0, C.historyIndex + 1);
        C.history.push(JSON.stringify(C.elements));
        C.historyIndex = C.history.length - 1;
    }

    function restoreHistory(index) {
        var selectedIds = [];
        if (C.selectedList) selectedIds = C.selectedList().map(function (el) { return String(el.id); });
        else if (C.selectedElements) selectedIds = Array.from(C.selectedElements).map(function (el) { return String(el.id); });
        var primaryId = C.selectedElement && C.selectedElement.id !== undefined
            ? String(C.selectedElement.id) : "";
        C.historyIndex = index;
        C.elements = JSON.parse(C.history[index]);
        if (C.ensureElementLayers) C.ensureElementLayers();
        var lookup = {};
        C.elements.forEach(function (el) {
            if (el && el.id !== undefined) lookup[String(el.id)] = el;
        });
        var next = new Set();
        selectedIds.forEach(function (id) {
            if (lookup[id]) next.add(lookup[id]);
        });
        C.selectedElements = next;
        C.selectedElement = primaryId && lookup[primaryId]
            ? lookup[primaryId]
            : (Array.from(next)[0] || null);
        C.dragSnapshot = null;
        C.dragCancelled = false;
        C.snapGuides = [];
        C.gapHints = [];
        C.redraw();
        if (C.updateSelectionToolbar) C.updateSelectionToolbar();
        if (C.renderLayers) C.renderLayers();
        if (C.selectedElement && C.showElementProperties) C.showElementProperties(C.selectedElement);
        else if (C.hideElementProperties) C.hideElementProperties();
    }

    C.undo = function undo() {
        if (C.historyIndex > 0) restoreHistory(C.historyIndex - 1);
    }

    C.redo = function redo() {
        if (C.historyIndex < C.history.length - 1) restoreHistory(C.historyIndex + 1);
    }

    C.setStrokeColor = function setStrokeColor(color) {
        C.strokeColor = color;
        if (C.selectedElement) {
            C.selectedElement.stroke = color;
            C.saveHistory();
            C.redraw();
        }
    }

    C.setFillColor = function setFillColor(color) {
        C.fillColor = color;
        if (C.selectedElement) {
            C.selectedElement.fill = color;
            C.saveHistory();
            C.redraw();
        }
    }

    C.setStrokeWidth = function setStrokeWidth(width) {
        C.strokeWidth = parseInt(width) || 2;
        if (C.selectedElement) {
            C.selectedElement.strokeWidth = C.strokeWidth;
            C.saveHistory();
            C.redraw();
        }
    }

    C.zoomIn = function zoomIn() {
        C._fitActive = false;
        C.zoom = Math.min(MAX_ZOOM, C.zoom * 1.2);
        C.setZoomLabel();
        C.redraw();
    }

    C.zoomOut = function zoomOut() {
        C._fitActive = false;
        C.zoom = Math.max(MIN_ZOOM, C.zoom / 1.2);
        C.setZoomLabel();
        C.redraw();
    }

    C.resetZoom = function resetZoom() {
        C._fitActive = false;
        C.zoom = 1;
        C.panX = 0;
        C.panY = 0;
        C.setZoomLabel();
        C.redraw();
    }

    C.fitToScreen = function fitToScreen() {
        var viewport = viewportSize();
        var bounds = artworkBounds();
        if (!bounds) {
            C.resetZoom();
            return;
        }
        var padX = Math.min(FIT_PADDING, viewport.width / 4);
        var padY = Math.min(FIT_PADDING, viewport.height / 4);
        var availableW = Math.max(1, viewport.width - padX * 2);
        var availableH = Math.max(1, viewport.height - padY * 2);
        var scaleX = bounds.w > 0 ? availableW / bounds.w : Infinity;
        var scaleY = bounds.h > 0 ? availableH / bounds.h : Infinity;
        var zoom = Math.min(scaleX, scaleY);
        if (!isFinite(zoom) || zoom <= 0) zoom = 1;
        zoom = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, zoom));
        var centerX = bounds.x + bounds.w / 2;
        var centerY = bounds.y + bounds.h / 2;
        C.zoom = zoom;
        C.panX = viewport.width / 2 - centerX * zoom;
        C.panY = viewport.height / 2 - centerY * zoom;
        C._fitActive = true;
        C.setZoomLabel();
        C.redraw();
    }

    C.clearCanvas = function clearCanvas() {
        if (typeof C.requestClearCanvas === "function") {
            return C.requestClearCanvas.apply(C, arguments);
        }
        return Promise.resolve(false);
    };

    C.copySelected = function copySelected() {
        if (!C.selectedElement) return;
        C.clipboard = JSON.parse(JSON.stringify(C.selectedElement));
    }

    C.duplicateSelected = function duplicateSelected() {
        if (!C.selectedElement) return;
        const copy = JSON.parse(JSON.stringify(C.selectedElement));
        copy.id = Date.now();
        translateElement(copy, 20, 20);
        C.elements.push(copy);
        C.selectedElement = copy;
        C.saveHistory();
        C.redraw();
    }

    C.pasteClipboard = function pasteClipboard() {
        if (!C.clipboard) return;
        const copy = JSON.parse(JSON.stringify(C.clipboard));
        copy.id = Date.now();
        translateElement(copy, 20, 20);
        C.elements.push(copy);
        C.selectedElement = copy;
        C.saveHistory();
        C.redraw();
    }

    C.deleteSelected = function deleteSelected() {
        if (!C.selectedElement) return;
        C.elements = C.elements.filter(function (el) {
            return el !== C.selectedElement;
        });
        C.selectedElement = null;
        C.hideElementProperties();
        C.saveHistory();
        C.redraw();
    }

    C.addLayer = function addLayer() {
        const newId = "layer_" + (C.layers.length + 1);
        C.layers.push({ id: newId, name: "Layer " + C.layers.length, hidden: false });
        C.activeLayerId = newId;
        C.renderLayers();
    }

    C.bringToFront = function bringToFront() {
        if (!C.selectedElement) return;
        C.elements = C.elements.filter(function (el) {
            return el !== C.selectedElement;
        });
        C.elements.push(C.selectedElement);
        C.saveHistory();
        C.redraw();
    }

    C.sendToBack = function sendToBack() {
        if (!C.selectedElement) return;
        C.elements = C.elements.filter(function (el) {
            return el !== C.selectedElement;
        });
        C.elements.unshift(C.selectedElement);
        C.saveHistory();
        C.redraw();
    }

    C.togglePropertiesPanel = function togglePropertiesPanel() {
        const panel = C.byId("properties-panel");
        if (panel) panel.classList.toggle("collapsed");
        if (typeof C.resizeCanvas === "function") {
            C.resizeCanvas();
            setTimeout(function () {
                if (typeof C.resizeCanvas === "function") C.resizeCanvas();
            }, 220);
        }
    }

    C.toggleSnapToGrid = function toggleSnapToGrid(enabled) {
        C.snapToGrid = !!enabled;
        const checkbox = C.byId("snap-grid");
        if (checkbox) checkbox.checked = C.snapToGrid;
    }

    C.setGridType = function setGridType(type) {
        C.gridType = type || "none";
        C.redraw();
    }

    C.setCanvasBackground = function setCanvasBackground(color) {
        C.canvasBg = color || "var(--id-surface-solid)";
        const picker = C.byId("canvas-bg");
        if (picker) picker.value = C.canvasBg;
        C.redraw();
    }

    C.updateElementProperty = function updateElementProperty(prop, value) {
        if (!C.selectedElement) return;
        const el = C.selectedElement;
        if (prop === "strokeColor") el.stroke = value;
        else if (prop === "fillColor") el.fill = value;
        else if (prop === "opacity") el.opacity = parseInt(value) / 100;
        else if (prop === "rotation") el.rotation = parseInt(value) || 0;
        else if (prop === "x") {
            const next = parseInt(value) || 0;
            translateElement(el, next - number(el.x, 0), 0);
        } else if (prop === "y") {
            const next = parseInt(value) || 0;
            translateElement(el, 0, next - number(el.y, 0));
        } else if (prop === "width" || prop === "height") {
            resizeElementDimension(el, prop, parseInt(value) || 0);
        }
        C.saveHistory();
        C.redraw();
    }

    C.renameCanvas = function renameCanvas(name) {
        const input = C.byId("canvas-name");
        if (input && name) input.value = name;
        const status = C.byId("save-status");
        if (status) status.textContent = (window.gbT ? window.gbT("canvas-saved", "Saved") : "Saved");
    }

    C.showContextMenu = function showContextMenu(e) {
        var menu = C.byId("context-menu");
        if (!menu) return;
        menu.classList.remove("hidden");
        menu.style.position = "fixed";
        menu.style.left = e.clientX + "px";
        menu.style.top = e.clientY + "px";
        var close = function () { menu.classList.add("hidden"); document.removeEventListener("click", close); };
        setTimeout(function () { document.addEventListener("click", close); }, 0);
    }

    C.pickImage = function pickImage(done) {
        const input = document.createElement("input");
        input.type = "file";
        input.accept = "image/*";
        input.onchange = function () {
            const file = input.files && input.files[0];
            if (!file) {
                done(null);
                return;
            }
            const reader = new FileReader();
            reader.onload = function () {
                const img = new Image();
                img.onload = function () {
                    done(img);
                };
                img.onerror = function () {
                    done(null);
                };
                img.src = reader.result;
            };
            reader.readAsDataURL(file);
        };
        input.click();
    }

})();
