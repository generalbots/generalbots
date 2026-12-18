(function () {
    "use strict";
    /*
     * #3498 — shared selection/geometry model for Canvas.
     *
     * Snapping, hit testing, the layer list and the selection toolbar all need
     * the same answers: which layer an element belongs to, whether it can be
     * seen or edited, and what its world-space box is. Keeping them here makes
     * those answers independent of the current zoom, pan and load order.
     */
    var C = window.GBCanvasBoards ? window.GBCanvasBoards.current() : window._canvasApp;
    if (!C) return;

    C.selectedList = function selectedList() {
        return C.selectedElements ? Array.from(C.selectedElements).filter(function (el) {
            return C.elements.indexOf(el) !== -1;
        }) : [];
    };

    C.findElementById = function findElementById(id) {
        if (id === undefined || id === null) return null;
        var wanted = String(id);
        for (var i = 0; i < C.elements.length; i += 1) {
            if (C.elements[i] && String(C.elements[i].id) === wanted) return C.elements[i];
        }
        return null;
    };

    C.layerFor = function layerFor(el) {
        if (!el) return null;
        var layers = C.layers || [];
        if (el.layer !== undefined && el.layer !== null) {
            var wanted = String(el.layer);
            for (var i = 0; i < layers.length; i += 1) {
                if (String(layers[i].id) === wanted) return layers[i];
            }
            return null;
        }
        return layers.length ? layers[0] : null;
    };

    C.isElementVisible = function isElementVisible(el) {
        var layer = C.layerFor(el);
        return !layer || !layer.hidden;
    };

    C.isElementLocked = function isElementLocked(el) {
        if (!el) return true;
        var layer = C.layerFor(el);
        return !!el.locked || !!(layer && layer.locked);
    };

    function number(value, fallback) {
        return typeof value === "number" && isFinite(value) ? value : fallback;
    }

    function hasLineEndpoints(el) {
        return !!el && el.x1 !== undefined && el.y1 !== undefined &&
            el.x2 !== undefined && el.y2 !== undefined &&
            el.x1 !== null && el.y1 !== null && el.x2 !== null && el.y2 !== null;
    }

    C.hasLineEndpoints = function hasLineEndpointsExport(el) {
        return hasLineEndpoints(el);
    };

    C.elementEndpoints = function elementEndpoints(el) {
        if (!el) return { x1: 0, y1: 0, x2: 0, y2: 0 };
        if (hasLineEndpoints(el)) {
            var x1 = number(el.x1, 0);
            var y1 = number(el.y1, 0);
            return { x1: x1, y1: y1, x2: number(el.x2, x1), y2: number(el.y2, y1) };
        }
        var x = number(el.x, 0);
        var y = number(el.y, 0);
        return { x1: x, y1: y, x2: x + number(el.width, 0), y2: y + number(el.height, 0) };
    };

    C.translateElementBy = function translateElementBy(el, dx, dy) {
        if (!el) return;
        var endpoints = hasLineEndpoints(el) ? C.elementEndpoints(el) : null;
        el.x = number(el.x, 0) + dx;
        el.y = number(el.y, 0) + dy;
        if (endpoints) {
            el.x1 = endpoints.x1 + dx;
            el.y1 = endpoints.y1 + dy;
            el.x2 = endpoints.x2 + dx;
            el.y2 = endpoints.y2 + dy;
        }
    };

    C.resizeElementDimension = function resizeElementDimension(el, prop, value) {
        if (!el) return;
        var next = number(value, 0);
        if ((prop === "width" || prop === "height") && hasLineEndpoints(el)) {
            var endpoints = C.elementEndpoints(el);
            var origin = number(prop === "width" ? el.x : el.y, 0);
            var oldSize = number(el[prop], prop === "width" ? endpoints.x2 - endpoints.x1 : endpoints.y2 - endpoints.y1);
            var oldMin = oldSize < 0 ? origin + oldSize : origin;
            var oldSpan = Math.abs(oldSize);
            var newMin = next < 0 ? origin + next : origin;
            var newSpan = Math.abs(next);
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
        el[prop] = next;
    };

    C.elementBox = function elementBox(el) {
        if (!el) return null;
        var directional = el.type === "line" || el.type === "arrow" || el.type === "connector";
        if (hasLineEndpoints(el) && (directional || el.width === undefined || el.width === null)) {
            var endpoints = C.elementEndpoints(el);
            return {
                x: Math.min(endpoints.x1, endpoints.x2),
                y: Math.min(endpoints.y1, endpoints.y2),
                w: Math.abs(endpoints.x2 - endpoints.x1),
                h: Math.abs(endpoints.y2 - endpoints.y1)
            };
        }
        var width = number(el.width, 0);
        var height = number(el.height, 0);
        var x = number(el.x, 0);
        var y = number(el.y, 0);
        return {
            x: width < 0 ? x + width : x,
            y: height < 0 ? y + height : y,
            w: Math.abs(width),
            h: Math.abs(height)
        };
    };

    C.unionBounds = function unionBounds(boxes) {
        var list = (boxes || []).filter(Boolean);
        if (!list.length) return null;
        var minX = Infinity;
        var minY = Infinity;
        var maxX = -Infinity;
        var maxY = -Infinity;
        list.forEach(function (box) {
            minX = Math.min(minX, box.x);
            minY = Math.min(minY, box.y);
            maxX = Math.max(maxX, box.x + box.w);
            maxY = Math.max(maxY, box.y + box.h);
        });
        return { x: minX, y: minY, w: maxX - minX, h: maxY - minY };
    };

    C.selectionBounds = function selectionBounds(elements) {
        return C.unionBounds((elements || []).map(C.elementBox));
    };

    C.screenPx = function screenPx(pixels) {
        var zoom = C.zoom > 0 ? C.zoom : 1;
        return pixels / zoom;
    };

    C.visibleWorldRect = function visibleWorldRect() {
        var zoom = C.zoom > 0 ? C.zoom : 1;
        var width = C.canvas && C.canvas.width ? C.canvas.width : 2000;
        var height = C.canvas && C.canvas.height ? C.canvas.height : 2000;
        return {
            x: -(C.panX || 0) / zoom,
            y: -(C.panY || 0) / zoom,
            w: width / zoom,
            h: height / zoom
        };
    };
})();
