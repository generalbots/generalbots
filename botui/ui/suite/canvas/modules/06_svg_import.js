(function () {
    "use strict";
    var board = window.GBCanvasBoards ? window.GBCanvasBoards.current() : window._canvasApp;

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function importAsElements(svgText, opts) {
        opts = opts || {};
        var app = opts.app || window._canvasApp;
        var bg = opts.bg || document.getElementById("canvas-bg-svg");
        var setStatus = opts.setStatus || function () {};
        var doc;
        try { doc = new DOMParser().parseFromString(svgText, "image/svg+xml"); } catch (e) { doc = null; }
        var root = doc && doc.documentElement;
        if (!root || root.nodeName.toLowerCase() !== "svg" || doc.querySelector("parsererror")) {
            setStatus(t("canvas-svg-read-error", "Could not read SVG"));
            return;
        }
        function keepBackground(reason) {
            if (!bg) { setStatus(t("canvas-svg-read-error", "Could not read SVG")); return; }
            // Keep unsupported SVG in an isolated image document.
            var image = document.createElement("img");
            image.alt = "";
            image.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svgText);
            bg.replaceChildren(image);
            if (app && typeof app.setCanvasBackgroundHidden === "function") app.setCanvasBackgroundHidden();
            setStatus(t("canvas-svg-background", "SVG kept as background —") + " " + reason);
        }
        var sansMarkers = svgText.replace(/marker-(?:start|mid|end)\s*=\s*"url\([^"]*\)"/gi, "");
        sansMarkers = sansMarkers.replace(/marker-(?:start|mid|end)\s*=\s*'url\([^']*\)'/gi, "");
        if (/url\s*\(/i.test(sansMarkers)) {
            keepBackground(t("canvas-svg-reason-url", "uses gradients/filters"));
            return;
        }
        if (root.querySelector("[transform]")) {
            keepBackground(t("canvas-svg-reason-transforms", "uses transforms"));
            return;
        }

        var MAPPABLE = { rect: 1, circle: 1, ellipse: 1, line: 1, text: 1, polyline: 1, polygon: 1, path: 1 };
        var STRUCTURAL = { svg: 1, g: 1, title: 1, desc: 1, defs: 1, style: 1, metadata: 1, switch: 1, marker: 1 };
        var num = function (v, d) { var n = parseFloat(v); return isNaN(n) ? (d || 0) : n; };
        var strokeOf = function (n) { var v = n.getAttribute("stroke"); return v && v !== "none" ? v : "var(--id-paper)"; };
        var fillOf = function (n) { var v = n.getAttribute("fill"); return v && v !== "none" ? v : "transparent"; };
        var swOf = function (n) { return num(n.getAttribute("stroke-width"), 2); };
        var parsePoints = function (raw) {
            return (raw || "").trim().split(/[\s,]+/).reduce(function (acc, tok, i, arr) {
                if (i % 2 === 0 && arr[i + 1] !== undefined) acc.push({ x: num(tok), y: num(arr[i + 1]) });
                return acc;
            }, []);
        };
        var bboxOfPoints = function (ps) {
            if (!ps.length) return { x: 0, y: 0, width: 0, height: 0 };
            var xs = ps.map(function (p) { return p.x; }), ys = ps.map(function (p) { return p.y; });
            var minX = Math.min.apply(Math, xs), maxX = Math.max.apply(Math, xs);
            var minY = Math.min.apply(Math, ys), maxY = Math.max.apply(Math, ys);
            return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
        };
        function parseSimplePath(d) {
            var t = String(d || "").replace(/,/g, " ").trim();
            var re = /([MLHVZmlhvz])|([-+]?(?:\d*\.\d+|\d+)(?:e[-+]?\d+)?)/g;
            var tokens = [], m;
            while ((m = re.exec(t)) !== null) tokens.push(m[1] || parseFloat(m[2]));
            var i = 0, cmd = "", x = 0, y = 0, sx = 0, sy = 0, segs = [], seg = null;
            function flush() { if (seg && seg.length > 1) segs.push(seg); seg = null; }
            while (i < tokens.length) {
                var tok = tokens[i++];
                if (typeof tok === "string") { cmd = tok; if (cmd === "Z" || cmd === "z") { if (seg) seg.push({ x: sx, y: sy }); flush(); cmd = ""; } continue; }
                i--;
                if (cmd === "M" || cmd === "m") {
                    flush();
                    x = (cmd === "m" ? x : 0) + tokens[i++]; y = (cmd === "m" ? y : 0) + tokens[i++];
                    sx = x; sy = y; seg = [{ x: x, y: y }]; cmd = (cmd === "M" ? "L" : "l");
                } else if (cmd === "L" || cmd === "l") {
                    x = (cmd === "l" ? x : 0) + tokens[i++]; y = (cmd === "l" ? y : 0) + tokens[i++];
                    if (!seg) seg = [{ x: x, y: y }]; else seg.push({ x: x, y: y });
                } else if (cmd === "H" || cmd === "h") {
                    x = (cmd === "h" ? x : 0) + tokens[i++]; if (!seg) seg = [{ x: x, y: y }]; else seg.push({ x: x, y: y });
                } else if (cmd === "V" || cmd === "v") {
                    y = (cmd === "v" ? y : 0) + tokens[i++]; if (!seg) seg = [{ x: x, y: y }]; else seg.push({ x: x, y: y });
                } else { return null; }
            }
            flush();
            return segs.length ? segs : null;
        }

        // Curved connector written by Canvas/export: M x1 y1 C c1x c1y c2x c2y x2 y2
        function parseConnectorPath(d) {
            var match = String(d || "").trim().match(
                /^M\s*([-+]?(?:\d*\.\d+|\d+)(?:e[-+]?\d+)?)[\s,]+([-+]?(?:\d*\.\d+|\d+)(?:e[-+]?\d+)?)\s*C\s*([-+]?(?:\d*\.\d+|\d+)(?:e[-+]?\d+)?)[\s,]+([-+]?(?:\d*\.\d+|\d+)(?:e[-+]?\d+)?)[\s,]+([-+]?(?:\d*\.\d+|\d+)(?:e[-+]?\d+)?)[\s,]+([-+]?(?:\d*\.\d+|\d+)(?:e[-+]?\d+)?)[\s,]+([-+]?(?:\d*\.\d+|\d+)(?:e[-+]?\d+)?)[\s,]+([-+]?(?:\d*\.\d+|\d+)(?:e[-+]?\d+)?)\s*$/i
            );
            if (!match) return null;
            var x1 = parseFloat(match[1]), y1 = parseFloat(match[2]);
            var x2 = parseFloat(match[7]), y2 = parseFloat(match[8]);
            if ([x1, y1, x2, y2].some(function (value) { return !isFinite(value); })) return null;
            return { x1: x1, y1: y1, x2: x2, y2: y2 };
        }

        var unsupported = 0;
        root.querySelectorAll("*").forEach(function (n) {
            var name = n.nodeName.toLowerCase();
            if (STRUCTURAL[name]) return;
            if (!MAPPABLE[name]) { unsupported++; return; }
            if (name === "path" && !parseSimplePath(n.getAttribute("d")) && !parseConnectorPath(n.getAttribute("d"))) unsupported++;
        });
        if (unsupported > 0) {
            keepBackground(unsupported + " " + t("canvas-svg-reason-unsupported", "unsupported element(s)"));
            return;
        }

        var seed = 0, out = [];
        var add = function (type, base) { base.id = "svg" + (++seed) + "_" + Date.now(); base.type = type; base.layer = app && app.activeLayerId ? app.activeLayerId : undefined; out.push(base); };
        // The first full-size solid rectangle is the exported board background.
        // Parsing "100%" as a pixel length creates an extra 100px square.
        var background = null;
        root.querySelectorAll("rect").forEach(function (n) {
            if (n === root.firstElementChild && n.getAttribute("width") === "100%" &&
                n.getAttribute("height") === "100%" && !n.hasAttribute("stroke") &&
                !n.hasAttribute("x") && !n.hasAttribute("y") &&
                /^#[0-9a-f]{6}$/i.test(n.getAttribute("fill")) &&
                app && typeof app.setCanvasBackground === "function") {
                background = n.getAttribute("fill");
                return;
            }
            add("rectangle", { x: num(n.getAttribute("x")), y: num(n.getAttribute("y")),
                width: num(n.getAttribute("width")), height: num(n.getAttribute("height")),
                stroke: strokeOf(n), fill: fillOf(n), strokeWidth: swOf(n),
                opacity: num(n.getAttribute("opacity"), 1) });
        });
        root.querySelectorAll("circle").forEach(function (n) {
            var r = num(n.getAttribute("r"));
            add("ellipse", { x: num(n.getAttribute("cx")) - r, y: num(n.getAttribute("cy")) - r,
                width: 2 * r, height: 2 * r, stroke: strokeOf(n), fill: fillOf(n), strokeWidth: swOf(n) });
        });
        root.querySelectorAll("ellipse").forEach(function (n) {
            var rx = num(n.getAttribute("rx")), ry = num(n.getAttribute("ry"));
            add("ellipse", { x: num(n.getAttribute("cx")) - rx, y: num(n.getAttribute("cy")) - ry,
                width: 2 * rx, height: 2 * ry, stroke: strokeOf(n), fill: fillOf(n), strokeWidth: swOf(n) });
        });
        root.querySelectorAll("line").forEach(function (n) {
            var x1 = num(n.getAttribute("x1")), y1 = num(n.getAttribute("y1"));
            var x2 = num(n.getAttribute("x2")), y2 = num(n.getAttribute("y2"));
            var marker = n.getAttribute("marker-end") || "";
            var type = marker && /url\(/i.test(marker) ? "arrow" : "line";
            add(type, { x1: x1, y1: y1, x2: x2, y2: y2, x: Math.min(x1, x2), y: Math.min(y1, y2),
                width: Math.abs(x2 - x1), height: Math.abs(y2 - y1), stroke: strokeOf(n), strokeWidth: swOf(n),
                opacity: num(n.getAttribute("opacity"), 1) });
        });
        root.querySelectorAll("text").forEach(function (n) {
            var fs = num(n.getAttribute("font-size"), 18), fill = n.getAttribute("fill");
            var content = (n.textContent || "").trim();
            add("text", { x: num(n.getAttribute("x")), y: num(n.getAttribute("y")) - fs, fontSize: fs, text: content,
                width: content.length * fs * 0.6, height: fs * 1.4, stroke: fill && fill !== "none" ? fill : "var(--id-paper)" });
        });
        root.querySelectorAll("polyline, polygon").forEach(function (n) {
            var ps = parsePoints(n.getAttribute("points"));
            if (n.nodeName.toLowerCase() === "polygon" && ps.length > 2) {
                var a = ps[0], b = ps[ps.length - 1];
                if (a.x !== b.x || a.y !== b.y) ps = ps.concat([{ x: a.x, y: a.y }]);
            }
            add("pencil", Object.assign({ points: ps, stroke: strokeOf(n), strokeWidth: swOf(n) }, bboxOfPoints(ps)));
        });
        root.querySelectorAll("path").forEach(function (n) {
            var d = n.getAttribute("d");
            var connector = parseConnectorPath(d);
            if (connector) {
                add("connector", {
                    x1: connector.x1, y1: connector.y1, x2: connector.x2, y2: connector.y2,
                    x: Math.min(connector.x1, connector.x2), y: Math.min(connector.y1, connector.y2),
                    width: Math.abs(connector.x2 - connector.x1), height: Math.abs(connector.y2 - connector.y1),
                    stroke: strokeOf(n), strokeWidth: swOf(n), opacity: num(n.getAttribute("opacity"), 1)
                });
                return;
            }
            (parseSimplePath(d) || []).forEach(function (ps) {
                add("pencil", Object.assign({ points: ps, stroke: strokeOf(n), strokeWidth: swOf(n) }, bboxOfPoints(ps)));
            });
        });
        if (!out.length) {
            keepBackground(t("canvas-svg-reason-empty", "no mappable shapes"));
            return;
        }
        if (background) app.setCanvasBackground(background);
        if (app && typeof app.setCanvasElements === "function") app.setCanvasElements(out);
        if (bg) bg.innerHTML = "";
        setStatus(t("canvas-svg-imported", "Imported") + " " + out.length + " " + t("canvas-svg-imported-suffix", "SVG shape(s) — editable"));
    }

    function importSvgFile() {
        var app = board || window._canvasApp;
        if (!app) return;
        var input = document.createElement("input");
        input.type = "file";
        input.accept = ".svg,image/svg+xml";
        input.onchange = function () {
            var file = input.files && input.files[0];
            if (!file) return;
            var reader = new FileReader();
            reader.onload = function () {
                importAsElements(String(reader.result || ""), {
                    app: app,
                    bg: app.byId ? app.byId("canvas-bg-svg") : document.getElementById("canvas-bg-svg"),
                    setStatus: function (text) {
                        var status = app.byId ? app.byId("save-status") : document.getElementById("save-status");
                        if (status) status.textContent = text;
                    }
                });
            };
            reader.onerror = function () {
                var status = app.byId ? app.byId("save-status") : document.getElementById("save-status");
                if (status) status.textContent = t("canvas-svg-read-error", "Could not read SVG");
            };
            reader.readAsText(file);
        };
        input.click();
    }

    if (board) board.importSvg = importSvgFile;
    window.importSvg = function () {
        var app = window._canvasApp;
        if (app && typeof app.importSvg === "function") return app.importSvg();
        return importSvgFile();
    };
    window.GBCanvasSvgImport = { importAsElements: importAsElements, importSvgFile: importSvgFile };
})();
