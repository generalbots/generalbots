"use strict";

(function (window) {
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

    window.GBCanvasGeometry = {
        hasEndpoints: hasEndpoints,
        number: number,
        endpointsOf: endpointsOf,
        translateElement: translateElement,
        resizeElementDimension: resizeElementDimension
    };
})(window);
