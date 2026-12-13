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
    var C = window._canvasApp;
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

    C.elementBox = function elementBox(el) {
        if (!el) return null;
        if (el.x1 !== undefined && el.y1 !== undefined && el.x2 !== undefined && el.y2 !== undefined &&
            (el.width === undefined || el.width === null)) {
            var x1 = number(el.x1, 0);
            var y1 = number(el.y1, 0);
            var x2 = number(el.x2, x1);
            var y2 = number(el.y2, y1);
            return {
                x: Math.min(x1, x2),
                y: Math.min(y1, y2),
                w: Math.abs(x2 - x1),
                h: Math.abs(y2 - y1)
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
