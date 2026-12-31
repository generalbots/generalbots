(function () {
    "use strict";
    var C = window.GBCanvasBoards ? window.GBCanvasBoards.mount() : (window._canvasApp = window._canvasApp || {});
    C.byId = C.byId || function (name) { return document.getElementById(name); };
    C.releaseKeyboard = unbindCanvasKeyboard;
    C.currentTool = "select";
    C.isDrawing = false;
    C.startX = 0;
    C.startY = 0;
    C.previewX = null;
    C.previewY = null;
    C.points = [];
    C.elements = [];
    C.layers = [{ id: "layer_1", name: "Layer 1", hidden: false, locked: false }];
    C.connectors = [];
    C.activeLayerId = "layer_1";
    C.selectedElement = null;
    C.selectedElements = new Set();
    C.dragSnapshot = null;
    C.dragCancelled = false;
    C.snapGuides = [];
    C.gapHints = [];
    C.clipboard = null;
    C.history = [];
    C.historyIndex = -1;
    C.zoom = 1;
    C.panX = 0;
    C.panY = 0;
    C._fitActive = false;
    C.strokeColor = "#000000";
    C.fillColor = "#ffffff";
    C.strokeWidth = 2;
    C.fontSize = 18;
    C.canvas = null;
    C.ctx = null;
    C.gridType = "dots";
    C.snapToGrid = false;
    C.canvasBg = "var(--id-surface-solid)";
    C._bootAttempts = 0;
    C._maxBootAttempts = 40;
    C._bootTimer = null;
    function bootRoot() {
        return C.byId("canvas-app-root");
    }
    function bootError(message, withRetry) {
        var root = bootRoot();
        if (!root) return;
        root.setAttribute("data-gb-state", "error");
        var box = C.byId("canvas-boot-error");
        if (!box) {
            box = document.createElement("div");
            box.setAttribute("id", "canvas-boot-error");
            box.className = "gb-state gb-state-error";
            box.setAttribute("role", "alert");
            var msg = document.createElement("span");
            msg.className = "gb-state-msg";
            msg.textContent = message;
            box.appendChild(msg);
            if (withRetry) {
                var retry = document.createElement("button");
                retry.type = "button";
                retry.className = "btn-secondary";
                retry.setAttribute("id", "canvas-boot-retry");
                retry.textContent = window.gbT ? window.gbT("canvas-retry", "Retry") : "Retry";
                retry.addEventListener("click", function () {
                    C._bootAttempts = 0;
                    C.boot();
                });
                box.appendChild(retry);
            }
            root.appendChild(box);
        }
    }
    function clearBootError() {
        var root = bootRoot();
        if (root) root.removeAttribute("data-gb-state");
        var box = C.byId("canvas-boot-error");
        if (box && box.parentNode) box.parentNode.removeChild(box);
    }
    function scheduleBoot() {
        if (C._bootTimer) return;
        if (C._bootAttempts >= C._maxBootAttempts) {
            bootError(window.gbT
                ? window.gbT("canvas-boot-error", "Canvas could not start.")
                : "Canvas could not start.", true);
            return;
        }
        C._bootAttempts += 1;
        C._bootTimer = setTimeout(function () {
            C._bootTimer = null;
            C.boot();
        }, C._bootAttempts < 8 ? 120 : 350);
    }
    function bindCanvas() {
        // An HTMX swap in a sibling can fire before this window loads its renderer.
        if (typeof C.redraw !== "function") return false;
        var el = C.byId("main-canvas");
        if (!el) return false;
        C.canvas = el;
        C.ctx = el.getContext("2d");
        C.resizeCanvas();
        if (!C._resizeHooked) {
            C._resizeHooked = true;
            window.addEventListener("resize", C.resizeCanvas, { signal: C.signal });
            // Maximizing a desktop window changes the board without resizing the browser.
            const container = C.byId("canvas-container");
            if (container && typeof ResizeObserver === "function") {
                const observer = new ResizeObserver(() => {
                    if (!container.clientWidth || !container.clientHeight) return;
                    if (el.width !== container.clientWidth || el.height !== container.clientHeight) {
                        C.resizeCanvas();
                    }
                });
                observer.observe(container);
                C.signal.addEventListener("abort", () => observer.disconnect(), { once: true });
            }
        }
        if (!el.__gbCanvasBound) {
            el.__gbCanvasBound = true;
            el.addEventListener("pointerdown", C.handleMouseDown);
            el.addEventListener("pointermove", C.handleMouseMove);
            el.addEventListener("pointerup", C.handleMouseUp);
            el.addEventListener("wheel", C.handleWheel);
            el.addEventListener("contextmenu", function (e) {
                e.preventDefault();
                C.showContextMenu(e);
            });
        }
        hookCanvasKeyboard();
        // #3425 — the canvas may mount before the later modules (layers,
        // collaboration, selection) have finished loading. Rendering and
        // collaborator discovery are enhancements, not prerequisites for
        // pointer input: never let an absent optional module abort the bind.
        if (typeof C.renderLayers === "function") C.renderLayers();
        if (typeof C.loadCollaborators === "function") C.loadCollaborators();
        C._boundCanvas = el;
        C._booted = true;
        if (C.initServerBoards) C.initServerBoards();
        C._bootAttempts = 0;
        clearBootError();
        return true;
    }
    C.boot = function boot() {
        if ((C.signal && C.signal.aborted) || !bootRoot()) return false;
        if (C._booted && C._boundCanvas && C._boundCanvas === C.byId("main-canvas")) {
            return true;
        }
        if (bindCanvas()) return true;
        if (!C._booted) scheduleBoot();
        return false;
    };
    if (!C._htmxHooked) {
        C._htmxHooked = true;
        ["htmx:afterSwap", "htmx:load", "htmx:afterSettle"].forEach(function (name) {
            document.addEventListener(name, function () {
                C._bootAttempts = 0;
                C.boot();
            }, { signal: C.signal });
        });
    }
    C.setZoomLabel = function setZoomLabel() {
        const label = C.byId("zoom-level");
        if (label) label.textContent = Math.round(C.zoom * 100) + "%";
    }
    C.resizeCanvas = function resizeCanvas() {
        if (!C.canvas) return;
        const container = C.byId("canvas-container");
        if (!container) return;
        C.canvas.width = container.clientWidth || 800;
        C.canvas.height = container.clientHeight || 600;
        if (C._fitActive && typeof C.fitToScreen === "function") {
            C.fitToScreen();
            return;
        }
        C.redraw();
    }
    C.selectTool = function selectTool(tool) {
        C.currentTool = tool;
        const root = canvasBoardRoot();
        if (!root) return;
        root.querySelectorAll(".tool-btn[data-tool]").forEach((btn) => {
            const selected = btn.dataset.tool === tool;
            btn.classList.toggle("active", selected);
            btn.setAttribute("aria-pressed", String(selected));
        });
        const container = root.querySelector("#canvas-container");
        if (container) {
            if (tool === "select") container.style.cursor = "default";
            else if (tool === "pan") container.style.cursor = "grab";
            else if (tool === "text") container.style.cursor = "text";
            else container.style.cursor = "crosshair";
        }
    }
    C.canvasPoint = function canvasPoint(e) {
        const rect = C.canvas.getBoundingClientRect();
        let x = (e.clientX - rect.left - C.panX) / C.zoom;
        let y = (e.clientY - rect.top - C.panY) / C.zoom;
        if (C.snapToGrid) {
            x = Math.round(x / 20) * 20;
            y = Math.round(y / 20) * 20;
        }
        return { x, y };
    }
    C.handleMouseDown = function handleMouseDown(e) {
        if (e.button !== 0) return;
        const p = C.canvasPoint(e);
        C.startX = p.x;
        C.startY = p.y;
        C.previewX = C.startX;
        C.previewY = C.startY;
        C.points = [{ x: C.startX, y: C.startY }];
        C.isDrawing = true;
        C.dragMoved = false;
        C.dragCancelled = false;
        if (C.currentTool === "select") {
            const hit = C.findElementAt(C.startX, C.startY);
            if (hit) {
                C.selectElement(hit, e.shiftKey || e.ctrlKey || e.metaKey);
            } else if (!(e.shiftKey || e.ctrlKey || e.metaKey)) {
                C.clearSelection();
            }
            C.dragSnapshot = C.snapshotSelection();
            C.showElementProperties(C.selectedElement);
            C.updateSelectionToolbar();
        } else if (C.currentTool === "pan") {
            C.byId("canvas-container").style.cursor =
                "grabbing";
        }
    }
    C.handleMouseMove = function handleMouseMove(e) {
        if (!C.isDrawing || !C.canvas) return;
        const p = C.canvasPoint(e);
        if (C.currentTool === "pan") {
            C._fitActive = false;
            C.panX += e.movementX;
            C.panY += e.movementY;
            C.redraw();
        } else if (C.currentTool === "pencil" || C.currentTool === "brush" || C.currentTool === "eraser") {
            C.points.push(p);
            C.redraw();
        } else if (C.currentTool === "line" || C.currentTool === "arrow" || C.currentTool === "connector") {
            C.previewX = p.x;
            C.previewY = p.y;
            C.redraw();
        } else if (C.currentTool === "select" && C.dragSnapshot && C.dragSnapshot.length && !C.dragCancelled) {
            let dx = p.x - C.startX;
            let dy = p.y - C.startY;
            if (C.snapToGrid) {
                dx = Math.round(dx / 20) * 20;
                dy = Math.round(dy / 20) * 20;
            }
            const snap = C.computeSnap ? C.computeSnap(dx, dy) : { dx: dx, dy: dy };
            C.applySelectionMove(snap.dx, snap.dy);
            C.dragMoved = Math.abs(snap.dx) > 0.0001 || Math.abs(snap.dy) > 0.0001;
            C.redraw();
        }
    }
    C.handleMouseUp = function handleMouseUp(e) {
        if (!C.isDrawing) return;
        C.isDrawing = false;
        const p = C.canvasPoint(e);
        const endX = p.x;
        const endY = p.y;
        if (C.currentTool === "pan") {
            C.byId("canvas-container").style.cursor = "grab";
            return;
        }
        if (C.currentTool === "select") {
            if (C.dragCancelled) {
                C.dragCancelled = false;
                C.dragSnapshot = null;
                C.snapGuides = [];
                C.gapHints = [];
                C.updateSelectionToolbar();
                C.redraw();
                return;
            }
            if (C.dragSnapshot && C.dragMoved) C.saveHistory();
            C.dragSnapshot = null;
            C.snapGuides = [];
            C.gapHints = [];
            C.updateSelectionToolbar();
            C.redraw();
            return;
        }
        const base = {
            id: Date.now(),
            stroke: C.strokeColor,
            fill: C.fillColor,
            strokeWidth: C.strokeWidth,
            rotation: 0,
            opacity: 1,
        };
        let element = null;
        if (C.currentTool === "pencil" || C.currentTool === "brush" || C.currentTool === "eraser") {
            C.points.push({ x: endX, y: endY });
            element = Object.assign({}, base, {
                type: C.currentTool,
                points: C.points.slice(),
                x: C.startX,
                y: C.startY,
                width: 0,
                height: 0,
            });
        } else if (C.currentTool === "text") {
            const context = {
                elements: C.elements,
                layer: C.activeLayerId,
                x: C.startX,
                y: C.startY,
                fontSize: C.fontSize,
                base: base,
            };
            const label = window.gbT ? window.gbT("canvas-text-prompt", "Text content:") : "Text content:";
            const modal = window.GBModal || { prompt: prompt };
            const result = modal.prompt(label, "");
            const finish = function (value) { C.applyTextPrompt(context, value); };
            if (result && typeof result.then === "function") {
                result.then(finish, function () { return null; });
            } else {
                finish(result);
            }
            return;
        } else if (C.currentTool === "image") {
            C.pickImage(function (img) {
                if (!img) return;
                const w = img.width || 160;
                const h = img.height || 120;
                C.elements.push(
                    Object.assign({}, base, {
                        type: "image",
                        img: img,
                        x: C.startX,
                        y: C.startY,
                        width: w,
                        height: h,
                        layer: C.activeLayerId,
                    })
                );
                C.saveHistory();
                C.redraw();
            });
            return;
        } else if (C.currentTool === "line" || C.currentTool === "arrow" || C.currentTool === "connector") {
            element = Object.assign({}, base, {
                type: C.currentTool,
                x: Math.min(C.startX, endX),
                y: Math.min(C.startY, endY),
                width: Math.abs(endX - C.startX),
                height: Math.abs(endY - C.startY),
                x1: C.startX,
                y1: C.startY,
                x2: endX,
                y2: endY,
            });
        } else {
            element = Object.assign({}, base, {
                type: C.currentTool,
                x: Math.min(C.startX, endX),
                y: Math.min(C.startY, endY),
                width: Math.abs(endX - C.startX),
                height: Math.abs(endY - C.startY),
            });
        }
        if (element) {
            element.layer = C.activeLayerId;
            C.elements.push(element);
            C.saveHistory();
            C.redraw();
        }
    }
    C.handleWheel = function handleWheel(e) {
        if (!C.canvas) return;
        e.preventDefault();
        C._fitActive = false;
        C.zoom = Math.max(0.1, Math.min(5, C.zoom * (e.deltaY > 0 ? 0.9 : 1.1)));
        C.setZoomLabel();
        C.redraw();
    }
    function elementClosest(node, selector) {
        if (!node || typeof node.closest !== "function") return null;
        try { return node.closest(selector); } catch (err) { return null; }
    }
    function nodeContains(parent, child) {
        if (!parent || !child) return false;
        return typeof parent.contains === "function" ? parent.contains(child) : parent === child;
    }
    function isTextControl(node) {
        if (!node) return false;
        var tag = String(node.tagName || "").toUpperCase();
        if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || node.isContentEditable === true) return true;
        var own = typeof node.getAttribute === "function" ? node.getAttribute("contenteditable") : null;
        if (own !== null && own !== "false") return true;
        var host = elementClosest(node, "input, textarea, select, [contenteditable], .monaco-editor, .xterm, .ace_editor");
        if (!host) return false;
        var hostTag = String(host.tagName || "").toUpperCase();
        if (hostTag === "INPUT" || hostTag === "TEXTAREA" || hostTag === "SELECT") return true;
        if (host.classList && (host.classList.contains("monaco-editor") || host.classList.contains("xterm") ||
            host.classList.contains("ace_editor"))) return true;
        return (typeof host.getAttribute === "function" ? host.getAttribute("contenteditable") : null) !== "false";
    }
    function isOpenModal(node) {
        var host = elementClosest(node, ".modal, .gb-modal, .gb-modal-backdrop, [aria-modal='true'], dialog[open]");
        if (!host || host.hidden === true) return false;
        if ((host.classList && host.classList.contains("hidden")) || (host.style && host.style.display === "none")) return false;
        if (typeof host.getAttribute === "function" && host.getAttribute("aria-hidden") === "true") return false;
        return String(host.tagName || "").toUpperCase() !== "DIALOG" || !!host.open;
    }
    function canvasBoardRoot() {
        return elementClosest(C.canvas, "#canvas-app-root, [data-gb-app='canvas']") || C.byId("canvas-app-root");
    }
    function windowHostOf(node) { return elementClosest(node, '[id^="window-body-"], [id^="window-"]'); }
    function windowIdOf(host) {
        if (!host) return "";
        var id = host.dataset && host.dataset.windowId;
        if (!id && typeof host.getAttribute === "function") id = host.getAttribute("data-window-id");
        if (!id) id = String(host.id || "").replace(/^window-body-/, "").replace(/^window-/, "");
        return id || "";
    }
    function boardIsActive(target) {
        var root = canvasBoardRoot(), host = windowHostOf(root);
        if (root) {
            if (root.isConnected === false || root.inert === true || root.hidden === true || (root.style && root.style.display === "none")) return false;
        } else if (C.canvas && C.canvas.isConnected === false) return false;
        var focused = document.activeElement || null, targetHost = windowHostOf(target), focusedHost = windowHostOf(focused);
        if (host) {
            if (host.inert === true || (host.style && host.style.display === "none")) return false;
            if (host.classList && host.classList.contains("gb-window-parked")) return false;
            var id = windowIdOf(host), wm = window.WindowManager;
            if (wm && typeof wm.activeWindowId === "string" && wm.activeWindowId && id && wm.activeWindowId !== id) return false;
            var focusedWin = typeof document.querySelector === "function" ? document.querySelector(".window-focused") : null;
            if (focusedWin && focusedWin !== host && !nodeContains(focusedWin, host) && !nodeContains(host, focusedWin)) return false;
            if (targetHost && targetHost !== host && !nodeContains(host, target)) return false;
            if (focusedHost && focusedHost !== host && !nodeContains(host, focused)) return false;
        } else if (targetHost || focusedHost) return false;
        else if (root && focused && focused !== document.body && !nodeContains(root, focused)) return false;
        if (root) {
            var tr = elementClosest(target, "#canvas-app-root, [data-gb-app='canvas']");
            var fr = elementClosest(focused, "#canvas-app-root, [data-gb-app='canvas']");
            if ((tr && tr !== root) || (fr && fr !== root)) return false;
        }
        return true;
    }
    function unbindCanvasKeyboard() {
        if (C._keydownHandler && typeof document.removeEventListener === "function") document.removeEventListener("keydown", C._keydownHandler);
        if (C._closeHandler && typeof document.removeEventListener === "function") document.removeEventListener("gb-window-close", C._closeHandler);
        C._keydownHooked = false; C._closeHandler = null;
    }
    function hookCanvasKeyboard() {
        if (!C._keydownHooked) {
            C._keydownHooked = true;
            C._keydownHandler = C._keydownHandler || function (event) { C.handleKeyDown(event); };
            document.addEventListener("keydown", C._keydownHandler);
        }
        if (!C._closeHandler && typeof document.addEventListener === "function") {
            C._closeHandler = function (event) {
                var closedId = event && event.detail && event.detail.id ? String(event.detail.id) : "";
                if (C._boardWindowId && (!closedId || closedId === C._boardWindowId)) unbindCanvasKeyboard();
            };
            document.addEventListener("gb-window-close", C._closeHandler);
        }
        C._boardWindowId = windowIdOf(windowHostOf(canvasBoardRoot()));
    }
    C.handleKeyDown = function handleKeyDown(e) {
        if (!e || e.defaultPrevented || e.__gbCompositionKey || e.isComposing === true || e.keyCode === 229 || e.which === 229) return;
        var kb = window.GBKeyboard;
        if (kb) {
            if (typeof kb.isComposing === "function" && kb.isComposing(e)) return;
            if (typeof kb.commandAllowed === "function" && !kb.commandAllowed(e, {})) return;
            if (typeof kb.topDialog === "function" && kb.topDialog()) return;
        }
        var target = e.target || {}, focused = document.activeElement || target;
        // Keyboard events can be retargeted to the canvas/window shell when a
        // title input or prompt owns focus (notably during HTMX swaps and IME
        // composition). Inspect the composed path as the authoritative focus
        // boundary so destructive shortcuts never leak into the board model.
        if (typeof e.composedPath === "function") {
            var path = e.composedPath();
            for (var pathIndex = 0; pathIndex < path.length; pathIndex += 1) {
                if (isTextControl(path[pathIndex])) return;
            }
        }
        if (isTextControl(target) || isTextControl(focused)) return;
        if (isOpenModal(target) || isOpenModal(focused) || !boardIsActive(target)) return;
        var key = String(e.key || "");
        if (key === "Escape" && C.dragSnapshot) { e.preventDefault(); C.cancelSelectionMove(); return; }
        var mod = e.ctrlKey || e.metaKey, lower = key.toLowerCase();
        if (!mod && !e.altKey && !e.shiftKey && /^[a-z]$/.test(lower)) {
            const root = canvasBoardRoot();
            if (!root || !root.contains(target) || !root.contains(focused)) return;
            // Export can keep focus on its opener while the modal is visible.
            if (isOpenModal(root.querySelector("#export-modal"))) return;
            const button = root.querySelector('.tool-btn[data-tool][aria-keyshortcuts="' + lower.toUpperCase() + '"]');
            if (button && !button.disabled && button.getAttribute("aria-disabled") !== "true") {
                e.preventDefault();
                C.selectTool(button.dataset.tool);
            }
            return;
        }
        if (!mod && !e.altKey && (key === "ArrowLeft" || key === "ArrowRight" || key === "ArrowUp" || key === "ArrowDown") &&
            C.nudgeSelection && C.selectedElements && C.selectedElements.size) {
            e.preventDefault();
            var step = e.shiftKey ? 10 : 1;
            if (key === "ArrowLeft") C.nudgeSelection(-step, 0);
            else if (key === "ArrowRight") C.nudgeSelection(step, 0);
            else if (key === "ArrowUp") C.nudgeSelection(0, -step);
            else C.nudgeSelection(0, step);
            return;
        }
        if (key === "Delete" && C.selectedElements && C.selectedElements.size) { C.deleteSelected(); return; }
        if (!mod || e.altKey) return;
        if (lower === "z") { C.undo(); return; }
        if (lower === "y") { C.redo(); return; }
        if (lower === "c" && C.selectedElement) { C.copySelected(); return; }
        if (lower === "v") { C.pasteClipboard(); return; }
        if (lower === "d" && C.selectedElement) { C.duplicateSelected(); return; }
        if (lower === "g" && C.selectedElements && C.selectedElements.size) {
            e.preventDefault();
            if (e.shiftKey) C.ungroupSelection(); else C.groupSelection();
            return;
        }
        if (e.shiftKey && lower === "l" && C.selectedElements && C.selectedElements.size) { e.preventDefault(); C.toggleLockSelected(); return; }
        if (lower === "s") { e.preventDefault(); if (typeof window.saveCanvas === "function") window.saveCanvas(); return; }
        if (lower === "n") { e.preventDefault(); if (typeof window.newCanvas === "function") window.newCanvas(); }
    };
})();
