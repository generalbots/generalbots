(function () {
    "use strict";
    var C = window._canvasApp;
    if (!C) return;

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback) : fallback;
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }

    function selectedList() {
        return C.selectedElements ? Array.from(C.selectedElements).filter(function (el) {
            return C.elements.indexOf(el) !== -1;
        }) : [];
    }

    C.selectElement = function selectElement(el, additive) {
        if (!C.selectedElements) C.selectedElements = new Set();
        if (!el) {
            C.clearSelection();
            return;
        }
        var groupId = el.group;
        if (additive) {
            var candidates = groupId ? C.elements.filter(function (item) { return item.group === groupId; }) : [el];
            var allIn = candidates.every(function (item) { return C.selectedElements.has(item); });
            candidates.forEach(function (item) {
                if (allIn) C.selectedElements.delete(item);
                else C.selectedElements.add(item);
            });
        } else {
            C.selectedElements.clear();
            if (groupId) {
                C.elements.forEach(function (item) {
                    if (item.group === groupId) C.selectedElements.add(item);
                });
            } else {
                C.selectedElements.add(el);
            }
        }
        C.selectedElement = C.selectedElements.has(el) ? el : (selectedList()[0] || null);
        C.redraw();
        C.updateSelectionToolbar();
        C.renderLayers();
        if (C.updateChat) C.updateChat();
    };

    C.clearSelection = function clearSelection() {
        if (C.selectedElements) C.selectedElements.clear();
        C.selectedElement = null;
        C.hideElementProperties();
        C.redraw();
        C.updateSelectionToolbar();
        C.renderLayers();
    };

    C.snapshotSelection = function snapshotSelection() {
        return selectedList().map(function (el) {
            return {
                el: el,
                x: el.x,
                y: el.y,
                points: el.points ? el.points.map(function (p) { return { x: p.x, y: p.y }; }) : null
            };
        });
    };

    C.applySelectionMove = function applySelectionMove(dx, dy) {
        (C.dragSnapshot || []).forEach(function (snap) {
            var el = snap.el;
            if (el.locked) return;
            el.x = snap.x + dx;
            el.y = snap.y + dy;
            if (snap.points && el.points) {
                el.points = snap.points.map(function (p) { return { x: p.x + dx, y: p.y + dy }; });
            }
        });
        if (C.selectedElement) C.showElementProperties(C.selectedElement);
    };

    C.cancelSelectionMove = function cancelSelectionMove() {
        (C.dragSnapshot || []).forEach(function (snap) {
            snap.el.x = snap.x;
            snap.el.y = snap.y;
            if (snap.points) snap.el.points = snap.points.map(function (p) { return { x: p.x, y: p.y }; });
        });
        C.dragSnapshot = null;
        C.snapGuides = [];
        C.gapHints = [];
        C.redraw();
        C.updateSelectionToolbar();
    };

    function boxOf(el) {
        return { x: el.x, y: el.y, w: el.width || 0, h: el.height || 0 };
    }

    C.computeSnap = function computeSnap(dx, dy) {
        var primary = C.selectedElement;
        var snapshot = (C.dragSnapshot || []).filter(function (s) { return s.el === primary; })[0];
        if (!primary || !snapshot) return { dx: dx, dy: dy };
        var box = boxOf(primary);
        box.x = snapshot.x + dx;
        box.y = snapshot.y + dy;
        var worldW = C.canvas ? C.canvas.width / C.zoom : 2000;
        var worldH = C.canvas ? C.canvas.height / C.zoom : 2000;
        var targets = [{ x: 0, y: 0, w: worldW, h: worldH }];
        C.elements.forEach(function (item) {
            if (C.selectedElements && C.selectedElements.has(item)) return;
            if (item.x == null) return;
            targets.push(boxOf(item));
        });
        var snapX = 0;
        var snapY = 0;
        var bestX = 7;
        var bestY = 7;
        var guideX = null;
        var guideY = null;
        targets.forEach(function (target) {
            [target.x, target.x + target.w / 2, target.x + target.w].forEach(function (line, index) {
                [box.x, box.x + box.w / 2, box.x + box.w].forEach(function (edge) {
                    var delta = line - edge;
                    if (Math.abs(delta) < bestX) {
                        bestX = Math.abs(delta);
                        snapX = delta;
                        guideX = { x: line, canvas: target === targets[0] && index === 0 };
                    }
                });
            });
            [target.y, target.y + target.h / 2, target.y + target.h].forEach(function (line) {
                [box.y, box.y + box.h / 2, box.y + box.h].forEach(function (edge) {
                    var delta = line - edge;
                    if (Math.abs(delta) < bestY) {
                        bestY = Math.abs(delta);
                        snapY = delta;
                        guideY = { x: line };
                    }
                });
            });
        });
        C.snapGuides = [];
        if (guideX && bestX <= 6) C.snapGuides.push({ axis: "x", at: guideX.x, canvas: guideX.canvas });
        if (guideY && bestY <= 6) C.snapGuides.push({ axis: "y", at: guideY.x });
        C.gapHints = computeGapHints(box, dx + snapX, dy + snapY);
        return { dx: dx + snapX, dy: dy + snapY };
    };

    function computeGapHints(box, finalDx, finalDy) {
        var gaps = [];
        var moved = { x: box.x + finalDx, y: box.y + finalDy, w: box.w, h: box.h };
        var row = C.elements.filter(function (item) {
            if (C.selectedElements && C.selectedElements.has(item)) return false;
            if (item.x == null) return false;
            return item.y < moved.y + moved.h && item.y + (item.height || 0) > moved.y;
        }).sort(function (a, b) { return a.x - b.x; });
        var left = null;
        var right = null;
        row.forEach(function (item) {
            var itemBox = boxOf(item);
            if (itemBox.x + itemBox.w <= moved.x) {
                if (!left || itemBox.x + itemBox.w > left.x + left.w) left = itemBox;
            } else if (itemBox.x >= moved.x + moved.w) {
                if (!right || itemBox.x < right.x) right = itemBox;
            }
        });
        if (left && right) {
            var gapLeft = moved.x - (left.x + left.w);
            var gapRight = right.x - (moved.x + moved.w);
            if (Math.abs(gapLeft - gapRight) <= 2 && gapLeft >= 0 && gapRight >= 0) {
                gaps.push({ x: left.x + left.w, y: moved.y + moved.h / 2, text: t("canvas-equal-gaps", "equal gaps") });
            }
        }
        return gaps;
    };

    C.drawSnapGuides = function drawSnapGuides() {
        if (!C.ctx) return;
        var worldW = C.canvas.width / C.zoom;
        var worldH = C.canvas.height / C.zoom;
        C.ctx.save();
        C.ctx.strokeStyle = "var(--id-accent)";
        C.ctx.lineWidth = 1 / C.zoom;
        C.ctx.setLineDash([5 / C.zoom, 4 / C.zoom]);
        (C.snapGuides || []).forEach(function (guide) {
            C.ctx.beginPath();
            if (guide.axis === "x") {
                C.ctx.moveTo(guide.at, 0);
                C.ctx.lineTo(guide.at, worldH);
            } else {
                C.ctx.moveTo(0, guide.at);
                C.ctx.lineTo(worldW, guide.at);
            }
            C.ctx.stroke();
        });
        C.ctx.setLineDash([]);
        (C.gapHints || []).forEach(function (hint) {
            C.ctx.fillStyle = "var(--id-accent)";
            C.ctx.font = (11 / C.zoom) + "px sans-serif";
            C.ctx.fillText(hint.text, hint.x, hint.y);
        });
        C.ctx.restore();
    };

    C.drawDragOrigins = function drawDragOrigins() {
        if (!C.ctx || !C.dragSnapshot || !C.dragSnapshot.length) return;
        C.ctx.save();
        C.ctx.strokeStyle = "var(--id-muted)";
        C.ctx.lineWidth = 1 / C.zoom;
        C.ctx.setLineDash([4 / C.zoom, 4 / C.zoom]);
        C.dragSnapshot.forEach(function (snap) {
            var el = snap.el;
            if (el.x == null) return;
            C.ctx.strokeRect(snap.x, snap.y, el.width || 40, el.height || 30);
        });
        C.ctx.restore();
    };

    C.drawSelectionSet = function drawSelectionSet() {
        selectedList().forEach(function (el) {
            C.drawSelection(el);
        });
    };

    C.updateSelectionToolbar = function updateSelectionToolbar() {
        var toolbar = document.getElementById("canvas-selection-toolbar");
        if (!toolbar) return;
        var count = selectedList().length;
        toolbar.hidden = count === 0;
        var label = document.getElementById("canvas-selection-count");
        if (label) label.textContent = count + " " + t("canvas-selected", "selected");
        toolbar.querySelectorAll("[data-group-action]").forEach(function (button) {
            var action = button.getAttribute("data-group-action");
            button.disabled = (action === "group") ? count < 2 : count === 0;
        });
    };

    C.groupSelection = function groupSelection() {
        var list = selectedList();
        if (list.length < 2) {
            C.setStatus ? C.setStatus(t("canvas-group-needs-two", "Select at least two elements to group")) : null;
            return;
        }
        var id = "group_" + Date.now();
        list.forEach(function (el) { el.group = id; });
        C.saveHistory();
        C.redraw();
        C.updateSelectionToolbar();
        C.renderLayers();
    };

    C.ungroupSelection = function ungroupSelection() {
        var list = selectedList();
        if (!list.length) return;
        list.forEach(function (el) { delete el.group; });
        C.saveHistory();
        C.redraw();
        C.updateSelectionToolbar();
        C.renderLayers();
    };

    C.toggleLockSelected = function toggleLockSelected() {
        var list = selectedList();
        if (!list.length) return;
        var lock = !list.every(function (el) { return el.locked; });
        list.forEach(function (el) { el.locked = lock; });
        C.saveHistory();
        C.updateSelectionToolbar();
        C.renderLayers();
    };

    C.deleteSelected = function deleteSelected() {
        var list = selectedList();
        if (!list.length) return;
        C.elements = C.elements.filter(function (el) { return list.indexOf(el) === -1; });
        if (C.selectedElements) C.selectedElements.clear();
        C.selectedElement = null;
        C.hideElementProperties();
        C.saveHistory();
        C.redraw();
        C.updateSelectionToolbar();
        C.renderLayers();
    };

    C.duplicateSelection = function duplicateSelection() {
        var list = selectedList();
        if (!list.length) return;
        var groupMap = {};
        var copies = list.map(function (el) {
            var copy = JSON.parse(JSON.stringify(el));
            copy.x += 20;
            copy.y += 20;
            if (copy.group) {
                if (!groupMap[copy.group]) groupMap[copy.group] = "group_" + Date.now() + "_" + Object.keys(groupMap).length;
                copy.group = groupMap[copy.group];
            }
            return copy;
        });
        copies.forEach(function (copy) { C.elements.push(copy); });
        C.selectedElements = new Set(copies);
        C.selectedElement = copies[0];
        C.saveHistory();
        C.redraw();
        C.updateSelectionToolbar();
        C.renderLayers();
    };

    C.bringToFront = function bringToFront() {
        var list = selectedList();
        if (!list.length) return;
        C.elements = C.elements.filter(function (el) { return list.indexOf(el) === -1; }).concat(list);
        C.saveHistory();
        C.redraw();
        C.renderLayers();
    };

    C.sendToBack = function sendToBack() {
        var list = selectedList();
        if (!list.length) return;
        C.elements = list.concat(C.elements.filter(function (el) { return list.indexOf(el) === -1; }));
        C.saveHistory();
        C.redraw();
        C.renderLayers();
    };

    C.moveSelectedLayer = function moveSelectedLayer(direction) {
        var list = selectedList();
        if (!list.length) return;
        if (direction > 0) {
            for (var i = C.elements.length - 2; i >= 0; i--) {
                if (list.indexOf(C.elements[i]) !== -1 && list.indexOf(C.elements[i + 1]) === -1) {
                    var item = C.elements.splice(i, 1)[0];
                    C.elements.splice(i + 1, 0, item);
                }
            }
        } else {
            for (var j = 1; j < C.elements.length; j++) {
                if (list.indexOf(C.elements[j]) !== -1 && list.indexOf(C.elements[j - 1]) === -1) {
                    var moved = C.elements.splice(j, 1)[0];
                    C.elements.splice(j - 1, 0, moved);
                }
            }
        }
        C.saveHistory();
        C.redraw();
        C.renderLayers();
    };

    C.renderLayers = function renderLayers() {
        var list = document.getElementById("layers-list");
        if (!list) return;
        var html = "";
        C.layers.slice().reverse().forEach(function (layer) {
            html += '<div class="layer-item' + (layer.id === C.activeLayerId ? " active" : "") + '" data-layer-id="' + layer.id + '">'
                + '<button type="button" class="layer-visibility" data-act="vis" aria-label="' + t("canvas-toggle-layer", "Toggle layer visibility") + '">' + (layer.hidden ? "◌" : "◉") + "</button>"
                + '<span class="layer-name">' + layer.name + "</span>"
                + '<button type="button" class="layer-lock" data-act="lock" aria-label="' + t("canvas-lock-layer", "Lock layer") + '">' + (layer.locked ? "🔒" : "🔓") + "</button></div>";
            C.elements.filter(function (el) { return el.layer === layer.id; }).slice().reverse().forEach(function (el) {
                var selected = C.selectedElements && C.selectedElements.has(el);
                html += '<button type="button" class="layer-element' + (selected ? " active" : "") + '" data-element-index="' + C.elements.indexOf(el) + '">'
                    + '<span class="layer-element-type">' + el.type + "</span>"
                    + '<span class="layer-element-id">' + (el.group ? "▣ " : "") + (el.locked ? "🔒" : "") + "</span></button>";
            });
        });
        list.innerHTML = html;
        list.querySelectorAll(".layer-item").forEach(function (item) {
            item.addEventListener("click", function (e) {
                var id = item.getAttribute("data-layer-id");
                var act = e.target.getAttribute("data-act");
                if (act === "vis") {
                    var layer = C.layers.filter(function (l) { return l.id === id; })[0];
                    if (layer) { layer.hidden = !layer.hidden; C.renderLayers(); C.redraw(); }
                    return;
                }
                if (act === "lock") {
                    var locked = C.layers.filter(function (l) { return l.id === id; })[0];
                    if (locked) { locked.locked = !locked.locked; C.renderLayers(); }
                    return;
                }
                C.activeLayerId = id;
                C.renderLayers();
            });
        });
        list.querySelectorAll(".layer-element").forEach(function (item) {
            item.addEventListener("click", function (e) {
                var index = parseInt(item.getAttribute("data-element-index"), 10);
                var el = C.elements[index];
                if (el) C.selectElement(el, e.shiftKey || e.ctrlKey || e.metaKey);
            });
        });
    };

    var baseUpdate = C.updateElementProperty;
    C.updateElementProperty = function updateElementProperty(prop, value) {
        var list = selectedList();
        if (!list.length) return baseUpdate(prop, value);
        var primary = C.selectedElement || list[0];
        if (prop === "x" || prop === "y") {
            var next = parseInt(value, 10) || 0;
            var current = prop === "x" ? primary.x : primary.y;
            var delta = next - current;
            list.forEach(function (el) {
                if (el.locked) return;
                el[prop] = (prop === "x" ? el.x : el.y) + delta;
            });
            C.saveHistory();
            C.redraw();
            C.showElementProperties(primary);
            C.renderLayers();
            return;
        }
        if (prop === "width" || prop === "height") {
            list.forEach(function (el) {
                if (!el.locked) el[prop] = parseInt(value, 10) || 0;
            });
            C.saveHistory();
            C.redraw();
            C.showElementProperties(primary);
            return;
        }
        baseUpdate(prop, value);
        if (list.length > 1 && (prop === "strokeColor" || prop === "fillColor" || prop === "opacity")) {
            list.forEach(function (el) {
                if (prop === "strokeColor") el.stroke = value;
                else if (prop === "fillColor") el.fill = value;
                else el.opacity = parseInt(value, 10) / 100;
            });
            C.saveHistory();
            C.redraw();
        }
    };

    function contextForChat() {
        var list = selectedList();
        if (!list.length) return t("canvas-context-none", "No element selected");
        var groups = {};
        list.forEach(function (el) { if (el.group) groups[el.group] = true; });
        var groupIds = Object.keys(groups);
        var types = list.map(function (el) { return el.type; });
        return t("canvas-context-line", "Canvas {target} · revision {rev} · {count} element(s): {types}", {
            target: groupIds.length ? (t("canvas-group", "Group") + " " + groupIds[0]) : (list[0].type + " " + list[0].id),
            rev: C.historyIndex,
            count: list.length,
            types: types.join(", ")
        });
    }

    function mountChat() {
        if (!window.GBEntityChat || !window.GBEntityChat.attach) return;
        var host = document.getElementById("canvas-chat-mount");
        if (!host || host.__gbChatBound) return;
        host.__gbChatBound = true;
        host.innerHTML = "";
        var wrap = document.createElement("div");
        wrap.className = "canvas-chat-inline";
        var actions = document.createElement("div");
        actions.className = "canvas-chat-actions";
        var explain = document.createElement("button");
        explain.type = "button";
        explain.textContent = t("canvas-explain-group", "Explain this group");
        actions.appendChild(explain);
        var target = document.createElement("div");
        wrap.appendChild(actions);
        wrap.appendChild(target);
        host.appendChild(wrap);
        var config = {
            id: "canvas",
            entity: { type: "app", id: "canvas", name: "Canvas" },
            question: t("canvas-chat-group-q", "Explain this group and how it was assembled."),
            recheck: function () {
                if (!selectedList().length) {
                    return { allowed: false, message: t("canvas-select-group", "Select a group or element first.") };
                }
                return { allowed: true };
            }
        };
        Object.defineProperty(config, "context", { get: contextForChat });
        C.chatHandle = window.GBEntityChat.attach(target, config);
        explain.addEventListener("click", function () {
            if (!C.chatHandle) return;
            C.chatHandle.update({
                entity: { name: selectedList().length ? t("canvas-group", "Group") : "Canvas" },
                context: "selection",
                question: t("canvas-chat-group-q", "Explain this group and how it was assembled.")
            });
            var input = target.querySelector(".gb-entity-question");
            if (input) input.focus();
        });
    }

    function updateChat() {
        if (!C.chatHandle) return;
        var list = selectedList();
        C.chatHandle.update({
            entity: { name: list.length ? (t("canvas-group", "Group") + " · " + list.length) : "Canvas" },
            context: "selection"
        });
    }

    function init() {
        if (!document.getElementById("canvas-app-root")) return;
        if (C._selectionInit) return;
        C._selectionInit = true;
        C.updateSelectionToolbar();
        C.renderLayers();
        mountChat();
        var toolbar = document.getElementById("canvas-selection-toolbar");
        if (toolbar) {
            toolbar.addEventListener("click", function (e) {
                var button = e.target.closest("[data-group-action]");
                if (!button) return;
                var action = button.getAttribute("data-group-action");
                if (action === "group") C.groupSelection();
                else if (action === "ungroup") C.ungroupSelection();
                else if (action === "duplicate") C.duplicateSelection();
                else if (action === "delete") C.deleteSelected();
                else if (action === "front") C.bringToFront();
                else if (action === "back") C.sendToBack();
                else if (action === "lock") C.toggleLockSelected();
                else if (action === "chat") {
                    var host = document.getElementById("canvas-chat-mount");
                    var input = host && host.querySelector(".gb-entity-question");
                    if (input) input.focus();
                }
            });
        }
    }

    C.selectionInit = init;
    C.duplicateSelected = C.duplicateSelection;
    C.updateChat = updateChat;
    if (document.readyState !== "loading") init();
    document.addEventListener("htmx:afterSwap", init);
})();
