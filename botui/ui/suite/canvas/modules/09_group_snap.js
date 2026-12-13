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
        if (C.selectedList) return C.selectedList();
        return C.selectedElements ? Array.from(C.selectedElements).filter(function (el) {
            return C.elements.indexOf(el) !== -1;
        }) : [];
    }

    function editableList() {
        return selectedList().filter(function (el) {
            return !(C.isElementLocked && C.isElementLocked(el));
        });
    }

    C.setSelectionNote = function setSelectionNote(text) {
        var note = document.getElementById("canvas-selection-note");
        if (!note) return;
        note.textContent = text || "";
        note.hidden = !text;
    };

    function lockedNote() {
        C.setSelectionNote(t(
            "canvas-selection-locked",
            "The layer or element is locked. Unlock it to move or delete."
        ));
    }

    C.selectElement = function selectElement(el, additive) {
        if (!C.selectedElements) C.selectedElements = new Set();
        C.setSelectionNote("");
        if (!el) {
            C.clearSelection();
            return;
        }
        var groupId = el.group;
        if (additive) {
            var candidates = groupId ? C.elements.filter(function (item) {
                return item.group === groupId;
            }) : [el];
            var allIn = candidates.every(function (item) {
                return C.selectedElements.has(item);
            });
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
        if (C.selectedElement && C.isElementLocked && C.isElementLocked(C.selectedElement)) lockedNote();
        C.redraw();
        C.updateSelectionToolbar();
        C.renderLayers();
        if (C.updateChat) C.updateChat();
    };

    C.clearSelection = function clearSelection() {
        if (C.selectedElements) C.selectedElements.clear();
        C.selectedElement = null;
        C.setSelectionNote("");
        C.hideElementProperties();
        C.redraw();
        C.updateSelectionToolbar();
        C.renderLayers();
        if (C.updateChat) C.updateChat();
    };

    C.snapshotSelection = function snapshotSelection() {
        return selectedList().map(function (el) {
            var box = C.elementBox ? C.elementBox(el) : { x: el.x, y: el.y, w: el.width || 0, h: el.height || 0 };
            return {
                el: el,
                x: el.x,
                y: el.y,
                w: el.width || 0,
                h: el.height || 0,
                bx: box.x,
                by: box.y,
                bw: box.w,
                bh: box.h,
                points: el.points ? el.points.map(function (p) { return { x: p.x, y: p.y }; }) : null
            };
        });
    };

    C.applySelectionMove = function applySelectionMove(dx, dy) {
        (C.dragSnapshot || []).forEach(function (snap) {
            var el = snap.el;
            if (C.isElementLocked ? C.isElementLocked(el) : el.locked) return;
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
            if (snap.points) {
                snap.el.points = snap.points.map(function (p) { return { x: p.x, y: p.y }; });
            }
        });
        C.dragSnapshot = null;
        C.dragMoved = false;
        C.dragCancelled = true;
        C.isDrawing = false;
        C.snapGuides = [];
        C.gapHints = [];
        C.setSelectionNote(t("canvas-drag-cancelled", "Move cancelled"));
        C.redraw();
        C.updateSelectionToolbar();
    };

    C.nudgeSelection = function nudgeSelection(dx, dy) {
        var list = editableList();
        if (!list.length) {
            lockedNote();
            return false;
        }
        list.forEach(function (el) {
            el.x = (el.x || 0) + dx;
            el.y = (el.y || 0) + dy;
            if (el.points) {
                el.points = el.points.map(function (p) { return { x: p.x + dx, y: p.y + dy }; });
            }
        });
        C.saveHistory();
        C.redraw();
        C.updateSelectionToolbar();
        if (C.selectedElement) C.showElementProperties(C.selectedElement);
        return true;
    };

    C.drawSelectionSet = function drawSelectionSet() {
        var list = selectedList();
        list.forEach(function (el) {
            C.drawSelection(el);
        });
        if (list.length > 1 && C.selectionBounds && C.drawSelectionFrame) {
            var bounds = C.selectionBounds(list);
            if (bounds) C.drawSelectionFrame(bounds);
        }
    };

    C.groupSelection = function groupSelection() {
        var list = editableList();
        if (list.length < 2) {
            C.setSelectionNote(t("canvas-group-needs-two", "Select at least two elements to group"));
            return;
        }
        var id = "group_" + Date.now();
        list.forEach(function (el) { el.group = id; });
        C.setSelectionNote("");
        C.saveHistory();
        C.redraw();
        C.updateSelectionToolbar();
        C.renderLayers();
        if (C.updateChat) C.updateChat();
    };

    C.ungroupSelection = function ungroupSelection() {
        var list = editableList();
        if (!list.length) {
            lockedNote();
            return;
        }
        list.forEach(function (el) { delete el.group; });
        C.setSelectionNote("");
        C.saveHistory();
        C.redraw();
        C.updateSelectionToolbar();
        C.renderLayers();
        if (C.updateChat) C.updateChat();
    };

    C.toggleLockSelected = function toggleLockSelected() {
        var list = selectedList().filter(function (el) {
            var layer = C.layerFor ? C.layerFor(el) : null;
            return !(layer && layer.locked);
        });
        if (!list.length) {
            lockedNote();
            return;
        }
        var lock = !list.every(function (el) { return el.locked; });
        list.forEach(function (el) { el.locked = lock; });
        C.saveHistory();
        C.updateSelectionToolbar();
        C.renderLayers();
        C.redraw();
    };

    C.deleteSelected = function deleteSelected() {
        var list = editableList();
        if (!list.length) {
            if (selectedList().length) lockedNote();
            return;
        }
        C.elements = C.elements.filter(function (el) { return list.indexOf(el) === -1; });
        if (C.selectedElements) C.selectedElements.clear();
        C.selectedElement = null;
        C.hideElementProperties();
        C.setSelectionNote("");
        C.saveHistory();
        C.redraw();
        C.updateSelectionToolbar();
        C.renderLayers();
        if (C.updateChat) C.updateChat();
    };

    C.duplicateSelection = function duplicateSelection() {
        var list = editableList();
        if (!list.length) {
            if (selectedList().length) lockedNote();
            return;
        }
        var groupMap = {};
        var copies = list.map(function (el) {
            var copy = JSON.parse(JSON.stringify(el));
            copy.x += 20;
            copy.y += 20;
            if (copy.group) {
                if (!groupMap[copy.group]) {
                    groupMap[copy.group] = "group_" + Date.now() + "_" + Object.keys(groupMap).length;
                }
                copy.group = groupMap[copy.group];
            }
            return copy;
        });
        copies.forEach(function (copy) { C.elements.push(copy); });
        C.selectedElements = new Set(copies);
        C.selectedElement = copies[0];
        C.setSelectionNote("");
        C.saveHistory();
        C.redraw();
        C.updateSelectionToolbar();
        C.renderLayers();
        if (C.updateChat) C.updateChat();
    };

    C.bringToFront = function bringToFront() {
        var list = editableList();
        if (!list.length) return;
        C.elements = C.elements.filter(function (el) { return list.indexOf(el) === -1; }).concat(list);
        C.saveHistory();
        C.redraw();
        C.renderLayers();
    };

    C.sendToBack = function sendToBack() {
        var list = editableList();
        if (!list.length) return;
        C.elements = list.concat(C.elements.filter(function (el) { return list.indexOf(el) === -1; }));
        C.saveHistory();
        C.redraw();
        C.renderLayers();
    };

    var baseUpdate = C.updateElementProperty;
    C.updateElementProperty = function updateElementProperty(prop, value) {
        var list = editableList();
        if (!list.length) {
            if (selectedList().length) lockedNote();
            else if (typeof baseUpdate === "function") baseUpdate(prop, value);
            return;
        }
        var primary = list.indexOf(C.selectedElement) !== -1 ? C.selectedElement : list[0];
        if (prop === "x" || prop === "y") {
            var next = parseInt(value, 10) || 0;
            var current = prop === "x" ? primary.x : primary.y;
            var delta = next - current;
            list.forEach(function (el) {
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
                el[prop] = parseInt(value, 10) || 0;
            });
            C.saveHistory();
            C.redraw();
            C.showElementProperties(primary);
            C.renderLayers();
            return;
        }
        if (typeof baseUpdate === "function" && primary === C.selectedElement) baseUpdate(prop, value);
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

    C.duplicateSelected = C.duplicateSelection;
})();
