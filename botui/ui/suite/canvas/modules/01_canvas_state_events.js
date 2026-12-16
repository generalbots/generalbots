(function () {
    "use strict";
    var C = (window._canvasApp = window._canvasApp || {});
    C.currentTool = "select";
    C.isDrawing = false;
    C.startX = 0;
    C.startY = 0;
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
        return document.getElementById("canvas-app-root");
    }

    function bootError(message, withRetry) {
        var root = bootRoot();
        if (!root) return;
        root.setAttribute("data-gb-state", "error");
        var box = document.getElementById("canvas-boot-error");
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
        var box = document.getElementById("canvas-boot-error");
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
        var el = document.getElementById("main-canvas");
        if (!el) return false;
        C.canvas = el;
        C.ctx = el.getContext("2d");
        C.resizeCanvas();
        if (!C._resizeHooked) {
            C._resizeHooked = true;
            window.addEventListener("resize", C.resizeCanvas);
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
        if (!C._keydownHooked) {
            C._keydownHooked = true;
            document.addEventListener("keydown", C.handleKeyDown);
        }
        // #3425 — the canvas may mount before the later modules (layers,
        // collaboration, selection) have finished loading. Rendering and
        // collaborator discovery are enhancements, not prerequisites for
        // pointer input: never let an absent optional module abort the bind.
        if (typeof C.renderLayers === "function") C.renderLayers();
        if (typeof C.loadCollaborators === "function") C.loadCollaborators();
        C._boundCanvas = el;
        C._booted = true;
        C._bootAttempts = 0;
        clearBootError();
        return true;
    }

    C.boot = function boot() {
        if (!bootRoot()) return false;
        if (C._booted && C._boundCanvas && C._boundCanvas === document.getElementById("main-canvas")) {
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
            });
        });
    }

    C.showContextMenu = function showContextMenu(e) {
        var menu = document.getElementById("context-menu");
        if (!menu) return;
        menu.classList.remove("hidden");
        menu.style.position = "fixed";
        menu.style.left = e.clientX + "px";
        menu.style.top = e.clientY + "px";
        var close = function () { menu.classList.add("hidden"); document.removeEventListener("click", close); };
        setTimeout(function () { document.addEventListener("click", close); }, 0);
    }

    C.setZoomLabel = function setZoomLabel() {
        const label = document.getElementById("zoom-level");
        if (label) label.textContent = Math.round(C.zoom * 100) + "%";
    }

    C.resizeCanvas = function resizeCanvas() {
        if (!C.canvas) return;
        const container = document.getElementById("canvas-container");
        if (!container) return;
        C.canvas.width = container.clientWidth || 800;
        C.canvas.height = container.clientHeight || 600;
        C.redraw();
    }

    C.selectTool = function selectTool(tool) {
        C.currentTool = tool;
        document.querySelectorAll(".tool-btn").forEach((btn) => {
            btn.classList.toggle("active", btn.dataset.tool === tool);
        });
        const container = document.getElementById("canvas-container");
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
            document.getElementById("canvas-container").style.cursor =
                "grabbing";
        }
    }

    C.handleMouseMove = function handleMouseMove(e) {
        if (!C.isDrawing || !C.canvas) return;
        const p = C.canvasPoint(e);
        if (C.currentTool === "pan") {
            C.panX += e.movementX;
            C.panY += e.movementY;
            C.redraw();
        } else if (C.currentTool === "pencil" || C.currentTool === "brush" || C.currentTool === "eraser") {
            C.points.push(p);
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
            document.getElementById("canvas-container").style.cursor = "grab";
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
            const text = (window.GBModal||{prompt:prompt}).prompt("Text content:", "");
            if (text === null || text === "") return;
            element = Object.assign({}, base, {
                type: "text",
                text: text,
                fontSize: C.fontSize,
                x: C.startX,
                y: C.startY,
                width: text.length * C.fontSize * 0.6,
                height: C.fontSize * 1.4,
            });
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

    C.handleWheel = function handleWheel(e) {
        if (!C.canvas) return;
        e.preventDefault();
        C.zoom = Math.max(0.1, Math.min(5, C.zoom * (e.deltaY > 0 ? 0.9 : 1.1)));
        C.setZoomLabel();
        C.redraw();
    }

    C.handleKeyDown = function handleKeyDown(e) {
        if (e.key === "Escape" && C.dragSnapshot) {
            e.preventDefault();
            C.cancelSelectionMove();
            return;
        }
        var target = e.target || {};
        var tag = String(target.tagName || "").toUpperCase();
        var typing = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target.isContentEditable;
        // Tool hints are active only while focus belongs to this Canvas app.
        // Keep the toolbar and drawing surface in scope, but leave other suite
        // apps, browser shortcuts, editable labels and IME composition alone.
        var root = document.getElementById("canvas-app-root");
        var inModal = target.closest && target.closest('[role="dialog"], .modal, [aria-modal="true"]');
        if (!e.isComposing && !e.ctrlKey && !e.metaKey && !e.altKey && !typing && root &&
            !inModal && root.contains && root.contains(target)) {
            var toolByKey = {
                v: "select", h: "pan", p: "pencil", b: "brush", e: "eraser",
                r: "rectangle", o: "ellipse", l: "line", a: "arrow", t: "text",
                s: "sticky", i: "image", c: "connector", f: "frame"
            };
            var tool = toolByKey[String(e.key || "").toLowerCase()];
            if (tool) {
                C.selectTool(tool);
                e.preventDefault();
                return;
            }
        }
        if (!typing && C.nudgeSelection && C.selectedElements && C.selectedElements.size &&
            ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].indexOf(e.key) !== -1) {
            e.preventDefault();
            var step = e.shiftKey ? 10 : 1;
            if (e.key === "ArrowLeft") C.nudgeSelection(-step, 0);
            else if (e.key === "ArrowRight") C.nudgeSelection(step, 0);
            else if (e.key === "ArrowUp") C.nudgeSelection(0, -step);
            else C.nudgeSelection(0, step);
            return;
        }
        if (e.key === "Delete" && C.selectedElements && C.selectedElements.size) {
            C.deleteSelected();
        }
        if (e.ctrlKey && e.key === "z") C.undo();
        if (e.ctrlKey && e.key === "y") C.redo();
        if (e.ctrlKey && e.key === "c" && C.selectedElement) C.copySelected();
        if (e.ctrlKey && e.key === "v") C.pasteClipboard();
        if (e.ctrlKey && e.key === "d" && C.selectedElement) C.duplicateSelected();
        if (e.ctrlKey && e.key.toLowerCase() === "g" && C.selectedElements && C.selectedElements.size) {
            e.preventDefault();
            if (e.shiftKey) C.ungroupSelection();
            else C.groupSelection();
        }
        if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "l" && C.selectedElements && C.selectedElements.size) {
            e.preventDefault();
            C.toggleLockSelected();
        }
        if (e.ctrlKey && e.key.toLowerCase() === "s") {
            e.preventDefault();
            if (typeof window.saveCanvas === "function") window.saveCanvas();
        }
        if (e.ctrlKey && e.key.toLowerCase() === "n") {
            e.preventDefault();
            if (typeof window.newCanvas === "function") window.newCanvas();
        }
    }

})();
