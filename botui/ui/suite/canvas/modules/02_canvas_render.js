(function () {
    "use strict";
    var C = window.GBCanvasBoards ? window.GBCanvasBoards.current() : window._canvasApp;
    function finiteNumber(value, fallback) {
        return typeof value === "number" && isFinite(value) ? value : fallback;
    }

    function hasLineEndpoints(el) {
        return !!el && el.x1 !== undefined && el.y1 !== undefined &&
            el.x2 !== undefined && el.y2 !== undefined &&
            el.x1 !== null && el.y1 !== null && el.x2 !== null && el.y2 !== null;
    }

    function lineEndpoints(el) {
        if (!el) return { x1: 0, y1: 0, x2: 0, y2: 0 };
        if (hasLineEndpoints(el)) {
            var x1 = finiteNumber(el.x1, 0);
            var y1 = finiteNumber(el.y1, 0);
            return { x1: x1, y1: y1, x2: finiteNumber(el.x2, x1), y2: finiteNumber(el.y2, y1) };
        }
        var x = finiteNumber(el.x, 0);
        var y = finiteNumber(el.y, 0);
        return {
            x1: x,
            y1: y,
            x2: x + finiteNumber(el.width, 0),
            y2: y + finiteNumber(el.height, 0),
        };
    }

    C.arrowWings = function arrowWings(points, strokeWidth) {
        var angle = Math.atan2(points.y2 - points.y1, points.x2 - points.x1);
        var head = Math.max(8, finiteNumber(strokeWidth, 2) * 3);
        return [-Math.PI / 6, Math.PI / 6].map(function (offset) {
            return {
                x: points.x2 - head * Math.cos(angle + offset),
                y: points.y2 - head * Math.sin(angle + offset)
            };
        });
    };

    function strokeDirectional(el, points) {
        C.ctx.beginPath();
        C.ctx.moveTo(points.x1, points.y1);
        if (el.type === "connector") {
            var midX = points.x1 + (points.x2 - points.x1) / 2;
            C.ctx.bezierCurveTo(midX, points.y1, midX, points.y2, points.x2, points.y2);
        } else {
            C.ctx.lineTo(points.x2, points.y2);
        }
        C.ctx.stroke();
        if (el.type === "arrow") {
            C.ctx.beginPath();
            C.arrowWings(points, el.strokeWidth || C.strokeWidth).forEach(function (wing) {
                C.ctx.moveTo(points.x2, points.y2);
                C.ctx.lineTo(wing.x, wing.y);
            });
            C.ctx.stroke();
        }
    }

    C.drawGrid = function drawGrid() {
        if (!C.ctx) return;
        var zoom = C.zoom > 0 ? C.zoom : 1;
        var view = C.visibleWorldRect ? C.visibleWorldRect() : {
            x: -(C.panX || 0) / zoom,
            y: -(C.panY || 0) / zoom,
            w: C.canvas.width / zoom,
            h: C.canvas.height / zoom
        };
        var step = 20;
        while (step * zoom < 8) step *= 2;
        var startX = Math.floor(view.x / step) * step;
        var startY = Math.floor(view.y / step) * step;
        C.ctx.save();
        C.ctx.strokeStyle = "var(--border-color, var(--id-gray-300))";
        C.ctx.fillStyle = "var(--border-color, var(--id-gray-300))";
        C.ctx.lineWidth = 0.5 / zoom;
        if (C.gridType === "dots") {
            var size = 1 / zoom;
            for (var x = startX; x <= view.x + view.w; x += step) {
                for (var y = startY; y <= view.y + view.h; y += step) {
                    C.ctx.fillRect(x, y, size, size);
                }
            }
        } else if (C.gridType === "lines" || C.gridType === "squares") {
            for (var lineX = startX; lineX <= view.x + view.w; lineX += step) {
                C.ctx.beginPath();
                C.ctx.moveTo(lineX, view.y);
                C.ctx.lineTo(lineX, view.y + view.h);
                C.ctx.stroke();
            }
            for (var lineY = startY; lineY <= view.y + view.h; lineY += step) {
                C.ctx.beginPath();
                C.ctx.moveTo(view.x, lineY);
                C.ctx.lineTo(view.x + view.w, lineY);
                C.ctx.stroke();
            }
        }
        C.ctx.restore();
    }

    C.backgroundPaint = function backgroundPaint() {
        // Neither the bitmap context nor an exported standalone SVG inherits suite variables.
        if (C.canvasBg !== "var(--id-surface-solid)") return C.canvasBg;
        if (typeof getComputedStyle !== "function") return "transparent";
        return getComputedStyle(C.canvas).getPropertyValue("--id-surface-solid").trim() || "transparent";
    };

    C.redraw = function redraw() {
        if (!C.ctx) return;
        C.ctx.clearRect(0, 0, C.canvas.width, C.canvas.height);
        C.ctx.fillStyle = C.backgroundPaint();
        C.ctx.fillRect(0, 0, C.canvas.width, C.canvas.height);
        C.ctx.save();
        C.ctx.translate(C.panX, C.panY);
        C.ctx.scale(C.zoom, C.zoom);
        C.drawGrid();
        C.elements.forEach(function (el) {
            if (C.isElementVisible ? !C.isElementVisible(el) : false) return;
            C.drawElement(el);
        });
        if (C.isDrawing && (C.currentTool === "pencil" || C.currentTool === "brush" || C.currentTool === "eraser" ||
            C.currentTool === "line" || C.currentTool === "arrow" || C.currentTool === "connector")) {
            C.drawInProgress();
        }
        if (C.selectedElements && C.selectedElements.size && C.drawSelectionSet) {
            C.drawSelectionSet();
        } else if (C.selectedElement) {
            C.drawSelection(C.selectedElement);
        }
        if (C.drawDragOrigins) C.drawDragOrigins();
        if (C.drawSnapGuides) C.drawSnapGuides();
        C.ctx.restore();
        C.drawMiniMap();
    }

    C.drawMiniMap = function drawMiniMap() {
        var mm = C.byId("mini-map-canvas");
        if (!mm) return;
        var mctx = mm.getContext("2d");
        var W = mm.width || 160, H = mm.height || 100;
        mctx.clearRect(0, 0, W, H);
        mctx.fillStyle = "color-mix(in srgb, var(--id-surface-solid) 60%, transparent)";
        mctx.fillRect(0, 0, W, H);
        if (!C.elements.length) return;
        var minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
        C.elements.forEach(function (el) {
            if (el.x != null) { minX = Math.min(minX, el.x); minY = Math.min(minY, el.y); }
            if (el.x != null) { maxX = Math.max(maxX, el.x + (el.width || 50)); maxY = Math.max(maxY, el.y + (el.height || 30)); }
        });
        var cw = C.canvas.width || 1200, ch = C.canvas.height || 800;
        var pad = 8;
        var scale = Math.min((W - pad * 2) / cw, (H - pad * 2) / ch);
        mctx.setTransform(scale, 0, 0, scale, pad, pad);
        mctx.fillStyle = "var(--palette-3b82f6)";
        C.elements.forEach(function (el) {
            if (el.x == null) return;
            mctx.fillRect(el.x, el.y, Math.max(2, el.width || 10), Math.max(2, el.height || 8));
        });
        mctx.setTransform(1, 0, 0, 1, 0, 0);
    }

    C.loadCollaborators = function loadCollaborators() {
        var list = C.byId("collaborators-list");
        if (!list) return;
        var security = window.GBSecurity;
        var session = window.GBSession;
        var authenticated = !!(
            (security && typeof security.getToken === "function" && security.getToken()) ||
            (session && typeof session.isAuthenticated === "function" && session.isAuthenticated()) ||
            window.__GB_COOKIE_SESSION__
        );
        if (!authenticated) {
            list.innerHTML = '<div class="collaborator-empty">No collaborators</div>';
            return;
        }
        var headers = security && typeof security.buildAuthHeaders === "function"
            ? security.buildAuthHeaders({}) : {};
        var send = session && typeof session.fetch === "function"
            ? session.fetch.bind(session) : fetch;
        var board = C._serverCanvasId;
        send(board ? "/api/canvas/" + encodeURIComponent(board) + "/collaborators" : "/api/canvas/collaborators", { headers: headers })
            .then(function (r) {
                if (!r.ok) throw new Error("fetch failed");
                return r.json();
            })
            .then(function (data) {
                if (board !== C._serverCanvasId) return;
                var people = Array.isArray(data)
                    ? data
                    : (data && (data.collaborators || data.users)) || [];
                if (!people.length) {
                    list.innerHTML = '<div class="collaborator-empty">No collaborators</div>';
                    return;
                }
                list.replaceChildren();
                people.forEach(function (p) {
                    var name = String(p.name || p.email || p.username || p.permission || "User");
                    var badge = document.createElement("div");
                    badge.className = "collaborator";
                    badge.title = name;
                    badge.textContent = name.charAt(0).toUpperCase();
                    list.appendChild(badge);
                });
            })
            .catch(function () {
                if (board !== C._serverCanvasId) return;
                list.innerHTML = '<div class="collaborator-empty">No collaborators</div>';
            });
    }

    C.drawInProgress = function drawInProgress() {
        if (!C.ctx) return;
        if (C.currentTool === "line" || C.currentTool === "arrow" || C.currentTool === "connector") {
            var endX = C.previewX !== null && C.previewX !== undefined
                ? C.previewX
                : (C.points.length > 1 ? C.points[C.points.length - 1].x : C.startX);
            var endY = C.previewY !== null && C.previewY !== undefined
                ? C.previewY
                : (C.points.length > 1 ? C.points[C.points.length - 1].y : C.startY);
            if (endX === C.startX && endY === C.startY) return;
            C.ctx.save();
            C.ctx.strokeStyle = C.strokeColor;
            C.ctx.lineWidth = C.strokeWidth;
            C.ctx.lineCap = "round";
            C.ctx.lineJoin = "round";
            strokeDirectional(
                { type: C.currentTool, strokeWidth: C.strokeWidth },
                { x1: C.startX, y1: C.startY, x2: endX, y2: endY }
            );
            C.ctx.restore();
            return;
        }
        if (C.points.length < 2) return;
        C.ctx.save();
        C.ctx.strokeStyle = C.strokeColor;
        C.ctx.lineWidth = C.currentTool === "eraser" ? C.strokeWidth * 4 : C.strokeWidth;
        C.ctx.lineCap = "round";
        C.ctx.lineJoin = "round";
        if (C.currentTool === "eraser") C.ctx.globalCompositeOperation = "destination-out";
        C.ctx.beginPath();
        C.ctx.moveTo(C.points[0].x, C.points[0].y);
        for (let i = 1; i < C.points.length; i++) {
            C.ctx.lineTo(C.points[i].x, C.points[i].y);
        }
        C.ctx.stroke();
        C.ctx.restore();
    }

    C.drawElement = function drawElement(el) {
        C.ctx.save();
        C.ctx.globalAlpha = el.opacity == null ? 1 : el.opacity;
        C.ctx.translate(el.x + el.width / 2, el.y + el.height / 2);
        C.ctx.rotate(((el.rotation || 0) * Math.PI) / 180);
        C.ctx.translate(-(el.x + el.width / 2), -(el.y + el.height / 2));
        C.ctx.strokeStyle = el.stroke;
        C.ctx.fillStyle = el.fill;
        C.ctx.lineWidth = el.strokeWidth || 2;
        C.ctx.lineCap = "round";
        C.ctx.lineJoin = "round";

        switch (el.type) {
            case "rectangle":
                C.ctx.strokeRect(el.x, el.y, el.width, el.height);
                if (el.fill && el.fill !== "transparent") {
                    C.ctx.fillRect(el.x, el.y, el.width, el.height);
                }
                break;
            case "ellipse":
                C.ctx.beginPath();
                C.ctx.ellipse(
                    el.x + el.width / 2,
                    el.y + el.height / 2,
                    el.width / 2,
                    el.height / 2,
                    0,
                    0,
                    Math.PI * 2
                );
                C.ctx.stroke();
                if (el.fill && el.fill !== "transparent") C.ctx.fill();
                break;
            case "line":
            case "arrow":
            case "connector":
                strokeDirectional(el, lineEndpoints(el));
                break;
            case "pencil":
            case "brush":
            case "eraser":
                if (!el.points || el.points.length < 2) break;
                if (el.type === "eraser") C.ctx.globalCompositeOperation = "destination-out";
                C.ctx.beginPath();
                C.ctx.moveTo(el.points[0].x, el.points[0].y);
                for (let i = 1; i < el.points.length; i++) {
                    C.ctx.lineTo(el.points[i].x, el.points[i].y);
                }
                C.ctx.stroke();
                break;
            case "text":
                C.ctx.fillStyle = el.stroke;
                C.ctx.font = (el.fontSize || 18) + "px Inter, sans-serif";
                C.ctx.fillText(el.text || "", el.x, el.y + (el.fontSize || 18));
                break;
            case "sticky":
                C.ctx.fillStyle = "var(--palette-fef9c3)";
                C.ctx.fillRect(el.x, el.y, el.width, el.height);
                C.ctx.strokeRect(el.x, el.y, el.width, el.height);
                C.ctx.fillStyle = "var(--palette-6b4b00)";
                C.ctx.font = "14px Inter, sans-serif";
                C.ctx.fillText(el.text || "", el.x + 6, el.y + 20);
                break;
            case "frame":
                C.ctx.setLineDash([6, 4]);
                C.ctx.strokeRect(el.x, el.y, el.width, el.height);
                C.ctx.setLineDash([]);
                C.ctx.fillStyle = el.stroke;
                C.ctx.font = "12px Inter, sans-serif";
                C.ctx.fillText(el.text || "Frame", el.x + 4, el.y - 4);
                break;
            case "image":
                if (el.img && el.img.complete) {
                    C.ctx.drawImage(el.img, el.x, el.y, el.width, el.height);
                } else {
                    C.ctx.strokeRect(el.x, el.y, el.width, el.height);
                }
                break;
        }
        C.ctx.restore();
    }

    C.drawSelection = function drawSelection(el) {
        var zoom = C.zoom > 0 ? C.zoom : 1;
        var box = C.elementBox ? C.elementBox(el) : { x: el.x, y: el.y, w: el.width || 0, h: el.height || 0 };
        var pad = 5 / zoom;
        C.ctx.strokeStyle = "var(--palette-0a84ff)";
        C.ctx.lineWidth = 1 / zoom;
        C.ctx.setLineDash([5 / zoom, 5 / zoom]);
        C.ctx.strokeRect(box.x - pad, box.y - pad, box.w + pad * 2, box.h + pad * 2);
        C.ctx.setLineDash([]);
    }

    C.drawSelectionFrame = function drawSelectionFrame(bounds) {
        if (!bounds) return;
        var zoom = C.zoom > 0 ? C.zoom : 1;
        var pad = 7 / zoom;
        C.ctx.save();
        C.ctx.strokeStyle = "var(--id-accent)";
        C.ctx.lineWidth = 1.5 / zoom;
        C.ctx.setLineDash([7 / zoom, 5 / zoom]);
        C.ctx.strokeRect(bounds.x - pad, bounds.y - pad, bounds.w + pad * 2, bounds.h + pad * 2);
        C.ctx.restore();
    }

    C.findElementAt = function findElementAt(x, y) {
        var pad = 5 / (C.zoom > 0 ? C.zoom : 1);
        for (let i = C.elements.length - 1; i >= 0; i--) {
            const el = C.elements[i];
            if (el.x == null && el.x1 == null) continue;
            if (C.isElementVisible && !C.isElementVisible(el)) continue;
            var box = C.elementBox ? C.elementBox(el) : { x: el.x, y: el.y, w: el.width || 0, h: el.height || 0 };
            if (
                x >= box.x - pad &&
                x <= box.x + box.w + pad &&
                y >= box.y - pad &&
                y <= box.y + box.h + pad
            ) {
                return el;
            }
        }
        return null;
    }

    C.showElementProperties = function showElementProperties(el) {
        const panel = C.byId("element-properties");
        if (!panel) return;
        panel.classList.toggle("hidden", !el);
        if (!el) return;
        const set = function (id, val) {
            const input = C.byId(id);
            if (input) input.value = val;
        };
        set("prop-x", Math.round(el.x));
        set("prop-y", Math.round(el.y));
        set("prop-width", Math.round(el.width));
        set("prop-height", Math.round(el.height));
        set("prop-rotation", el.rotation || 0);
        set("prop-opacity", Math.round((el.opacity == null ? 1 : el.opacity) * 100));
        set("prop-stroke", el.stroke || "var(--palette-000000)");
        set("prop-fill", el.fill || "var(--id-surface-solid)");
    }

    C.hideElementProperties = function hideElementProperties() {
        const panel = C.byId("element-properties");
        if (panel) panel.classList.add("hidden");
    }

})();
